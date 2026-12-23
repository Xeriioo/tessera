//! The one place that decides whether a share may be handed out.
//!
//! Four routes read a share: the page, its metadata, `/raw` and `/download`.
//! They must not be able to disagree, since a `/raw` that skipped the password
//! check would make the password decorative. The checks live here, and the
//! routes differ only in what they may do with the result.
//!
//! # Authorising and spending are separate steps
//!
//! [`open`] answers "does this exist and is it live". [`spend`] is what costs
//! the share one of its permitted retrievals, and it hands back a ticket that
//! can be presented as many times as the transfer needs.
//!
//! That split is why the counting works. A download is not one request:
//! `Range` makes it several, a dropped connection several more, and a browser
//! may prefetch before anyone clicks. Counting requests would let a resumed
//! download burn all three uses of a share that allows three, and an
//! interrupted one destroy a burn-after-reading share before its reader saw it.
//!
//! # A ticket outlives the count, and only the count
//!
//! Spending the last retrieval leaves the share [`Availability::Exhausted`]
//! *before* the bytes have moved. Refusing on that would make a one-use share
//! impossible to collect, since the download that paid for it would be turned
//! away by the payment. So [`admit`] lets a held ticket through that one state,
//! the same rule that lets a resumed transfer continue.
//!
//! It does not extend to [`Availability::Expired`] or
//! [`Availability::Disabled`], and the difference is who decided. Exhaustion is
//! this reader's own retrieval coming back around; an expiry is the uploader
//! saying "not after this" and a disable is an operator saying "not any more".
//! A ticket must not outrank either, so a transfer still running when the share
//! expires stops there.
//!
//! # A deposit does not exist, except to its owner
//!
//! A share sent through a request link belongs to whoever made the link and is
//! private until they publish it. Otherwise the link would be free public
//! hosting: a stranger could upload anything through it and hand out the
//! address of a page on this server.
//!
//! [`find`] is where that is decided, and it is the only way for a public route
//! to turn a code into a share, so a route written later cannot forget it. It
//! takes a [`Visitor`], the whole request, because "the owner" and "somebody
//! the owner's session issued a ticket to" are both answers only the request
//! can give. To everybody else a deposit is a code that names nothing, down to
//! being counted as a wrong guess.

use std::convert::Infallible;

use axum::{
    extract::{FromRequestParts, Query},
    http::{HeaderMap, request::Parts},
};
use serde::Deserialize;
use tessera_core::{Password, PasswordPolicy, Permission, RetrievalCode};
use time::OffsetDateTime;

use crate::{
    audit::{Actor, Event, Request, Target, action},
    auth::{
        extract::{ClientAddress, MaybeUser},
        password,
        secret::Secret,
        throttle::Decision,
    },
    db::repository::share::{Availability, Share},
    error::{Error, ErrorCode, Result},
    state::AppState,
};

/// Header carrying a share's password.
///
/// A header, not a query parameter. Query strings reach access logs,
/// shell history, and the `Referer` a page sends to whatever it links to next.
pub const PASSWORD_HEADER: &str = "x-share-password";

/// Reads [`PASSWORD_HEADER`] as text, `None` only when it was not sent.
///
/// Not `HeaderValue::to_str`, which refuses anything outside ASCII: dropping
/// what it refuses published a share chosen to be locked with no password at
/// all. Clients send UTF-8; a browser handed the raw text sends Latin-1, and
/// both have to give the same password.
#[must_use]
pub fn presented_password(headers: &HeaderMap) -> Option<String> {
    password_in(headers, PASSWORD_HEADER)
}

/// The same, from the header a request link's password travels in.
pub(crate) fn password_in(headers: &HeaderMap, name: &str) -> Option<String> {
    let bytes = headers.get(name)?.as_bytes();
    Some(std::str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().copied().map(char::from).collect(),
        str::to_owned,
    ))
}

/// Header carrying a download authorisation.
pub const TICKET_HEADER: &str = "x-share-ticket";

/// What a share's password must satisfy to be *chosen*.
///
/// Lower than an account's minimum by design. A share password is a second
/// factor on a link that is already unguessable and often read out over the
/// phone, so a four-digit code is reasonable. An account password is the only
/// thing between a stranger and the account: a different job.
pub const CHOOSING: PasswordPolicy = PasswordPolicy {
    min_length: 4,
    max_length: PasswordPolicy::CEILING,
    require_mixed_case: false,
    require_digit: false,
    require_symbol: false,
};

/// What a share's password must satisfy to be *presented*.
///
/// Anything non-empty, up to the ceiling. Not `PasswordPolicy::widest()`: that
/// one describes account passwords and has a floor of eight, so verifying a
/// four-character share password against it rejects the right password before
/// it ever reaches the hash.
///
/// Wider than [`CHOOSING`] for the same reason accounts have the distinction: a
/// share's password was chosen under whatever rule was in force then, and
/// tightening the rule must not make existing shares unopenable.
const PRESENTING: PasswordPolicy = PasswordPolicy {
    min_length: 1,
    max_length: PasswordPolicy::CEILING,
    require_mixed_case: false,
    require_digit: false,
    require_symbol: false,
};

/// Whether the request arrived holding a live authorisation for this share.
///
/// A named pair, not a `bool`, because the call it feeds reads
/// `admit(&share, Ticket::Held)` at every site, and `admit(&share, true)` would
/// not say what the `true` was about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ticket {
    /// A ticket for this share, issued by [`spend`] and not yet past its TTL.
    Held,
    /// No ticket, one belonging to a different share, or one that has expired.
    Absent,
}

/// Whoever is asking for a share, with everything they could prove.
///
/// The request itself and not an account, because reading who is signed in
/// costs three queries and only a deposit needs to know. A public download
/// must not pay for it.
#[derive(Debug, Clone)]
pub struct Visitor {
    parts: Parts,
    source: String,
    query_ticket: Option<String>,
}

/// The one query parameter the gate reads, on whatever route it arrives.
#[derive(Debug, Default, Deserialize)]
struct TicketParam {
    t: Option<String>,
}

impl FromRequestParts<AppState> for Visitor {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> std::result::Result<Self, Self::Rejection> {
        let ClientAddress(origin) = ClientAddress::from_request_parts(parts, state).await?;
        // A query that does not read as one has no ticket in it. The route's
        // own extractor is what complains about it.
        let query_ticket = Query::<TicketParam>::try_from_uri(&parts.uri)
            .map(|Query(params)| params.t)
            .unwrap_or_default();
        Ok(Self {
            parts: parts.clone(),
            source: origin.source,
            query_ticket,
        })
    }
}

impl Visitor {
    /// What the request carried.
    #[must_use]
    pub const fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// Where it came from, for the throttles and the records.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Whether this is the account the share belongs to, signed in, or a token
    /// of theirs that may read shares.
    pub(crate) async fn owns(&self, state: &AppState, share: &Share) -> Result<bool> {
        let Some(owner) = share.user_id else {
            return Ok(false);
        };
        let mut parts = self.parts.clone();
        let MaybeUser(current) = MaybeUser::from_request_parts(&mut parts, state).await?;
        Ok(current.is_some_and(|current| {
            current.user.id == owner
                && !current.user.must_change_password
                && current.permissions.allows(Permission::SharesRead)
        }))
    }
}

/// Finds a live share, or says why it is not one.
///
/// Does **not** check the password, which costs an Argon2 verification not
/// worth paying for a share that has already expired.
///
/// # Errors
///
/// `404` when nothing has that code, `410` when it existed and is finished with,
/// `429` when this source has tried too many codes that do not exist.
pub async fn open(state: &AppState, code: &str, visitor: &Visitor) -> Result<Share> {
    let share = find(state, code, visitor).await?;
    admit(&share, Ticket::Absent)?;
    Ok(share)
}

/// Finds a share by code or alias without judging whether it may be handed out.
///
/// Split from [`open`] for the routes that transfer content: they have to know
/// whether the caller holds a ticket before the judgement can be made, and
/// looking the ticket up needs the share. Everything else wants [`open`].
///
/// A deposit is found only for its owner and for a ticket their session was
/// issued. See the module docs.
///
/// # Errors
///
/// `404` when nothing has that code, `429` when this source has tried too many
/// codes that do not exist.
pub async fn find(state: &AppState, code: &str, visitor: &Visitor) -> Result<Share> {
    let source = visitor.source();
    // Checked before the lookup, so a refused source costs a comparison rather
    // than a query.
    within_lookups(state, source)?;

    if let Some(share) = named(state, code).await?
        && (!share.private
            || visitor.owns(state, &share).await?
            || holds_ticket(state, &share, visitor).await? == Ticket::Held)
    {
        return Ok(share);
    }

    // Only a miss counts. A share that exists but has expired is a return visit
    // to a link that was given out, not a guess.
    //
    // A hit does *not* reset the count either: an enumerator holding one code
    // they know is real could otherwise clear the counter between batches. The
    // window forgives it instead, which cannot be gamed.
    //
    // Somebody else's deposit is a miss like any other. Counting it
    // differently would answer the question this refuses to.
    state.throttles.lookup.record_failure(source);
    // No target, and not the code: a wrong guess names nothing, and the log is
    // no place to collect what people guessed.
    Event::failure(action::SHARE_RETRIEVE, Actor::anonymous())
        .with(serde_json::json!({ "reason": "unknown_code" }))
        .record_detached(state, &Request::new(source, &HeaderMap::new()));
    Err(Error::NotFound)
}

/// Refuses a source that has looked up too many codes that do not exist.
///
/// # Errors
///
/// `429`, saying when to try again.
pub(crate) fn within_lookups(state: &AppState, source: &str) -> Result<()> {
    match state.throttles.lookup.check(source) {
        Decision::Allow => Ok(()),
        Decision::Deny { retry_after } => Err(Error::TooManyRequests {
            retry_after_secs: retry_after.as_secs(),
        }),
    }
}

/// The share for the picture and the meta tags a link preview is made of.
///
/// Those describe a share to a crawler, which has no session and no ticket, so
/// a deposit has none: `None`, as for a code nobody has. Not throttled and not
/// recorded, since a chat unfurling a link is not somebody opening it.
pub(crate) async fn glance(state: &AppState, code: &str) -> Option<Share> {
    named(state, code)
        .await
        .ok()
        .flatten()
        .filter(|share| !share.private)
}

/// The share with this code or, failing that, this alias.
///
/// Private to the gate: it says nothing about who may see what it finds.
///
/// The code first, always. A code is the share's own name and an alias one
/// somebody chose, so a chosen name must not be able to stand in front of
/// another share's. Setting one that reads as a code in use is refused for the
/// same reason. The other order of events, a new random code that happens to
/// spell a standing alias, is one chance in 32 to the power of its length and
/// ends with the alias answering for the wrong share only until it is changed.
async fn named(state: &AppState, name: &str) -> Result<Option<Share>> {
    // An unparsable code and an unused one are the same answer. Distinguishing
    // them would tell someone walking the code space which shapes are worth
    // trying.
    if let Ok(code) = RetrievalCode::parse(name)
        && let Some(share) = state.shares.find_by_code(&code).await?
    {
        return Ok(Some(share));
    }
    match normalised_alias(name) {
        Some(alias) => Ok(state.shares.find_by_alias(&alias).await?),
        None => Ok(None),
    }
}

/// Shortest alias accepted, in characters.
pub(crate) const MIN_ALIAS: usize = 3;
/// Longest alias accepted, in characters.
pub(crate) const MAX_ALIAS: usize = 48;

/// An alias as it is stored, or `None` for something that cannot be one:
/// `a` to `z`, `0` to `9`, and single hyphens between them.
///
/// Case is folded and the ends trimmed, so a link read out loud and typed on a
/// phone still finds its share.
pub(crate) fn normalised_alias(raw: &str) -> Option<String> {
    let alias = raw.trim().to_ascii_lowercase();
    let usable = (MIN_ALIAS..=MAX_ALIAS).contains(&alias.len())
        && alias.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        });
    usable.then_some(alias)
}

/// Whether an alias somebody wants reads as the code of an existing share.
///
/// Answering that is answering "is this a code", which [`find`] charges for, so
/// this charges the same: every name that could be a code costs a lookup,
/// found or not. Otherwise setting aliases would be an unthrottled way to walk
/// the code space.
///
/// # Errors
///
/// `429` when this source has looked up too many.
pub(crate) async fn reads_as_a_code(state: &AppState, alias: &str, source: &str) -> Result<bool> {
    let Ok(code) = RetrievalCode::parse(alias) else {
        return Ok(false);
    };
    within_lookups(state, source)?;
    state.throttles.lookup.record_failure(source);
    Ok(state.shares.find_by_code(&code).await?.is_some())
}

/// Decides whether this caller may have this share, now.
///
/// See the module docs for why a ticket clears exhaustion and nothing else.
///
/// # Errors
///
/// `404` when it is disabled, `410` when it is expired, or exhausted and the
/// caller holds no ticket for it.
pub fn admit(share: &Share, ticket: Ticket) -> Result<()> {
    match share.availability_at(OffsetDateTime::now_utc()) {
        Availability::Available => Ok(()),
        // Disabled reads as "never existed": an operator switching a share off
        // has decided it should stop being a thing, and confirming it was real
        // serves no one.
        Availability::Disabled => Err(Error::NotFound),
        Availability::Expired => Err(Error::new(ErrorCode::ShareExpired)),
        // The retrieval this ticket paid for is the one that emptied the share,
        // so this is that reader collecting what they already bought.
        Availability::Exhausted if ticket == Ticket::Held => Ok(()),
        Availability::Exhausted => Err(Error::new(ErrorCode::ShareExhausted)),
    }
}

/// Verifies the share's password, when it has one.
///
/// # Why this is throttled
///
/// A share password may be four characters, which suits something read out over
/// the phone and is worthless without a limit on guesses. Measured: an
/// unthrottled endpoint answered 246 attempts a second, so ten thousand
/// combinations fell in under a minute. Each attempt also costs a full Argon2
/// verification, so the same requests make the server allocate.
///
/// # Errors
///
/// `401` when the share needs a password and the request did not carry the
/// right one, `429` when too many attempts have failed.
pub async fn unlock(state: &AppState, share: &Share, visitor: &Visitor) -> Result<()> {
    let Some(stored) = share.password_hash.clone() else {
        return Ok(());
    };
    let source = visitor.source();
    // The code and never the name that was asked for: a share with an alias has
    // two, and a counter each would double the guesses at its password.
    let key = format!("{}|{source}", share.code);
    let presented = presented_password(visitor.headers());
    match check_password(state, stored, presented, &key, source).await? {
        Answer::Right => Ok(()),
        Answer::Missing => Err(Error::new(ErrorCode::SharePasswordRequired)),
        Answer::Wrong => {
            Event::failure(action::SHARE_RETRIEVE, Actor::anonymous())
                .on(Target::Share(share.id))
                .with(serde_json::json!({ "reason": "wrong_password" }))
                .record_detached(state, &Request::new(source, visitor.headers()));
            Err(Error::new(ErrorCode::SharePasswordIncorrect))
        }
    }
}

/// What came of checking a password somebody presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// It is the one.
    Right,
    /// There was none, or nothing that could be one.
    Missing,
    /// It is not the one.
    Wrong,
}

/// Checks a link's password, counting failures under `key`.
///
/// One function for shares and for request links, so the two cannot come to
/// allow different numbers of guesses.
///
/// # Errors
///
/// `429` when too many attempts have failed under this key.
pub(crate) async fn check_password(
    state: &AppState,
    stored: String,
    presented: Option<String>,
    key: &str,
    source: &str,
) -> Result<Answer> {
    let throttles = &state.throttles;
    if let Decision::Deny { retry_after } = throttles.check(&throttles.share, key, source) {
        return Err(Error::TooManyRequests {
            retry_after_secs: retry_after.as_secs(),
        });
    }

    // See `PRESENTING`: the bounds here are wider than the ones a password is
    // chosen under, because it was chosen under whatever rule applied then.
    let Some(presented) = presented.and_then(|raw| Password::parse(raw, PRESENTING).ok()) else {
        throttles.record_failure(&throttles.share, key, source);
        return Ok(Answer::Missing);
    };
    if password::verify(presented, stored).await? {
        throttles.share.reset(key);
        Ok(Answer::Right)
    } else {
        throttles.record_failure(&throttles.share, key, source);
        Ok(Answer::Wrong)
    }
}

/// Spends one of the share's permitted retrievals and issues a ticket.
///
/// This is where a download is counted, so it is where webhooks hear of one.
/// `visitor` says who it was, for the instance's webhooks.
///
/// # Errors
///
/// `410` when the limit was reached between [`open`] and here. The count is
/// decided by the database, so two callers racing for the last retrieval get
/// one winner. `404` for a deposit asked for by anybody but its owner: a ticket
/// lets its holder read one, and issuing another from it would keep that going
/// for as long as they liked.
pub async fn spend(state: &AppState, share: &Share, visitor: &Visitor) -> Result<Secret> {
    if share.private && !visitor.owns(state, share).await? {
        return Err(Error::NotFound);
    }
    let headers = visitor.headers();
    let source = visitor.source();
    let now = OffsetDateTime::now_utc();
    if !state.shares.consume(share.id, now).await? {
        return Err(Error::new(ErrorCode::ShareExhausted));
    }
    let counted = Share {
        use_count: share.use_count.saturating_add(1),
        ..share.clone()
    };
    Event::success(action::SHARE_RETRIEVE, Actor::anonymous())
        .on(Target::Share(share.id))
        .with(serde_json::json!({
            "use_count": counted.use_count,
            "use_limit": counted.use_limit,
        }))
        .record_detached(state, &Request::new(source, headers));
    let retriever = crate::webhook::Retriever {
        // The throttle's stand-in for "there was no address" is not one.
        address: (source != crate::auth::proxy::UNPLACEABLE).then_some(source),
        user_agent: headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|value| value.to_str().ok()),
    };
    crate::webhook::announce(
        state,
        crate::db::repository::webhook::Event::Downloaded,
        &counted,
        Some(retriever),
    )
    .await;

    // Issued with the idle window, not the ceiling. The ticket is renewed by
    // being used, so starting it at its maximum leaves the renewal nothing to
    // do and the whole life becomes the fixed one this replaced.
    //
    // Still capped by the ceiling, since an instance may configure an idle
    // window longer than the total life, and the ticket must not be born past
    // the limit its renewals are checked against.
    let config = state.config();
    let first = Ord::min(
        duration_of(config.share.ticket_idle()),
        duration_of(config.share.ticket_ttl()),
    );
    let (_, secret) = state
        .tickets
        .issue(share.id, now, now.saturating_add(first))
        .await?;
    Ok(secret)
}

/// Whether the request already holds an authorisation for this share.
///
/// A ticket is bound to one share, so presenting another share's is the same as
/// presenting none.
///
/// # Errors
///
/// Returns [`Error`] if the lookup fails.
pub async fn holds_ticket(state: &AppState, share: &Share, visitor: &Visitor) -> Result<Ticket> {
    let Some(secret) = ticket_secret(visitor.headers(), visitor.query_ticket.as_deref()) else {
        return Ok(Ticket::Absent);
    };
    let Some(ticket) = state.tickets.find_by_secret(&secret).await? else {
        return Ok(Ticket::Absent);
    };
    let now = OffsetDateTime::now_utc();
    if ticket.share_id != share.id || !ticket.is_valid_at(now) {
        return Ok(Ticket::Absent);
    }

    // Presenting it keeps it alive. A transfer still going, whether a resumed
    // download, a run of `Range` requests or a client retrying with backoff,
    // holds its authorisation as long as it needs, and one that finished is
    // gone within `share.ticket_idle_hours`.
    //
    // That is what makes a ticket not worth passing on: its value decays while
    // it sits in a message, instead of lasting the whole day a fixed lifetime
    // would have to allow for.
    //
    // A failure here is logged, not returned. The caller has a valid ticket and
    // is owed the content; refusing over a failed bookkeeping write would turn
    // a slipped expiry into an outage.
    let config = state.config();
    if let Err(error) = state
        .tickets
        .touch(
            &ticket,
            now,
            duration_of(config.share.ticket_idle()),
            duration_of(config.share.ticket_ttl()),
        )
        .await
    {
        tracing::warn!(?error, "could not extend a download authorisation");
    }
    Ok(Ticket::Held)
}

/// A `std::time::Duration` as `time`'s, saturating instead of panicking.
fn duration_of(value: std::time::Duration) -> time::Duration {
    time::Duration::try_from(value).unwrap_or(time::Duration::MAX)
}

/// Reads a ticket from the header or, failing that, the `t` query parameter.
///
/// The query form exists because a download is an `<a href>`, and a browser
/// navigation cannot carry a custom header. It is the weaker of the two, so it
/// is only consulted when the header is absent.
fn ticket_secret(headers: &HeaderMap, from_query: Option<&str>) -> Option<Secret> {
    headers
        .get(TICKET_HEADER)
        .and_then(|value| value.to_str().ok())
        .or(from_query)
        .map(Secret::from_client)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alias_is_folded_and_kept_to_words_and_single_hyphens() {
        assert_eq!(
            normalised_alias(" Vacances-2026 ").as_deref(),
            Some("vacances-2026")
        );
        let too_long = "a".repeat(MAX_ALIAS + 1);
        for refused in [
            "ab", "-abc", "abc-", "a--b", "a b c", "été", "a_b_c", "a/b/c", "", &too_long,
        ] {
            assert_eq!(normalised_alias(refused), None, "`{refused}`");
        }
    }

    /// A share password is a second factor on an already-unguessable link, so it
    /// is allowed to be the sort of thing people read out over the phone.
    #[test]
    fn a_four_character_share_password_may_be_chosen() {
        assert!(Password::parse("1234", CHOOSING).is_ok());
        assert!(Password::parse("123", CHOOSING).is_err());
    }

    /// The regression this pair exists for: verifying against the *account*
    /// bounds rejects a four-character share password before it reaches the
    /// hash, so the right password answers `401`.
    #[test]
    fn a_password_that_may_be_chosen_may_also_be_presented() {
        for candidate in ["1234", "a longer passphrase", &"x".repeat(200)] {
            if Password::parse(candidate, CHOOSING).is_ok() {
                assert!(
                    Password::parse(candidate, PRESENTING).is_ok(),
                    "`{candidate}` can be set but not used"
                );
            }
        }
        assert!(
            Password::parse("1234", PasswordPolicy::widest()).is_err(),
            "the account bounds are the wrong ones here, which is the point"
        );
    }
}
