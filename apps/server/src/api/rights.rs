//! Who may change a share, and in what way.
//!
//! Two proofs are accepted: being signed in as the account that owns it, or
//! holding the management token its sender was handed at creation. Every route
//! that manages a share asks `claimed` with the `Deed` it is about to do,
//! so what a token is worth is written down once.
//!
//! # What a token is worth on a deposit
//!
//! On a share somebody made without an account, everything: they are the only
//! one who could ever manage it. A deposit is different, since it belongs to
//! the account whose request it answered. Its sender has just enough to finish
//! sending or to take it all back: `Deed::Append` and `Deed::Delete`, for
//! `DEPOSIT_TOKEN_LIFE`. Not reading it, not changing it, and nothing at all
//! after a day, when the owner has long started relying on what they received.

use axum::http::HeaderMap;
use tessera_core::{Permission, RetrievalCode};
use time::{Duration, OffsetDateTime};

use crate::{
    api::gate::{self, Ticket, Visitor},
    auth::{extract::CurrentUser, secret::Secret},
    db::repository::share::Share,
    error::{Error, ErrorCode, Result},
    state::AppState,
};

/// How long the sender of a deposit may still add to it or take it back.
pub(crate) const DEPOSIT_TOKEN_LIFE: Duration = Duration::hours(24);

/// Header a share's management token travels in.
const MANAGEMENT_TOKEN: &str = "x-share-management-token";

/// What somebody wants to do to a share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deed {
    /// See it as its owner does.
    Read,
    /// Add a file, or a thumbnail of one.
    Append,
    /// Change its settings.
    Edit,
    /// Remove it.
    Delete,
}

impl Deed {
    /// What an account's credential must carry. Owning a share is not enough: a
    /// token minted to upload from a script must not delete what its owner has.
    const fn permission(self) -> Permission {
        match self {
            Self::Read => Permission::SharesRead,
            Self::Append => Permission::SharesCreate,
            // There is no `shares:update`, and requiring the right to delete
            // outright is the conservative choice.
            Self::Edit | Self::Delete => Permission::SharesDelete,
        }
    }

    const fn open_to_a_sender(self) -> bool {
        matches!(self, Self::Append | Self::Delete)
    }
}

/// How the caller showed that a share is theirs to manage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Claim {
    /// The account that owns it.
    Owner,
    /// Its management token, which identifies a share and not a person.
    Token,
}

/// The share `code` names, if this caller may do that to it.
///
/// By its code only. An alias is for the people a share is given to; whoever
/// manages it was told the code.
///
/// # Errors
///
/// `404` when nothing has that code, and the same when the caller may not:
/// telling the two apart would say which codes exist.
pub(crate) async fn claimed(
    state: &AppState,
    code: &str,
    deed: Deed,
    current: Option<&CurrentUser>,
    headers: &HeaderMap,
) -> Result<(Share, Claim)> {
    let code = RetrievalCode::parse(code).map_err(|_| Error::NotFound)?;
    let share = state
        .shares
        .find_by_code(&code)
        .await?
        .ok_or(Error::NotFound)?;

    if current.is_some_and(|user| {
        share.user_id == Some(user.user.id) && user.permissions.allows(deed.permission())
    }) {
        return Ok((share, Claim::Owner));
    }
    let presented = headers
        .get(MANAGEMENT_TOKEN)
        .and_then(|value| value.to_str().ok())
        .map(Secret::from_client);
    if presented.is_some_and(|token| {
        share.management_token_hash.as_deref() == Some(token.digest().as_str())
    }) && token_allows(&share, deed, OffsetDateTime::now_utc())
    {
        return Ok((share, Claim::Token));
    }
    Err(Error::NotFound)
}

/// The most files a share its visitors add to may hold.
///
/// The owner's quota bounds the bytes, and an empty file has none.
const MAX_CONTRIBUTED_TO: u64 = 2000;

/// Who is adding a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Adding {
    /// Somebody who manages the share.
    Manager(Claim),
    /// Anybody who can open it, on a share that lets them.
    Visitor,
}

/// The share `code` names, if this caller may add a file to it: because they
/// manage it, or because it takes files from whoever can open it.
///
/// A visitor proves what they would to download it: the password, or the ticket
/// it was exchanged for.
///
/// # Errors
///
/// `404` when nothing has that code, and when it takes no files from this
/// caller. `401` without the password, `409` when it is full.
pub(crate) async fn adding(
    state: &AppState,
    code: &str,
    current: Option<&CurrentUser>,
    visitor: &Visitor,
) -> Result<(Share, Adding)> {
    match claimed(state, code, Deed::Append, current, visitor.headers()).await {
        Ok((share, claim)) => return Ok((share, Adding::Manager(claim))),
        Err(error) if error.code() == ErrorCode::NotFound => {}
        Err(error) => return Err(error),
    }
    let share = gate::find(state, code, visitor).await?;
    if !share.contributions || share.private {
        return Err(Error::NotFound);
    }
    let ticket = gate::holds_ticket(state, &share, visitor).await?;
    gate::admit(&share, ticket)?;
    if ticket == Ticket::Absent {
        gate::unlock(state, &share, visitor).await?;
    }
    if state.shares.count_files(share.id).await? >= MAX_CONTRIBUTED_TO {
        return Err(Error::new(ErrorCode::ShareFull).with_detail("max", MAX_CONTRIBUTED_TO));
    }
    Ok((share, Adding::Visitor))
}

/// Whether the management token of `share` is good for `deed` at `now`.
fn token_allows(share: &Share, deed: Deed, now: OffsetDateTime) -> bool {
    !share.private
        || (deed.open_to_a_sender() && now < share.created_at.saturating_add(DEPOSIT_TOKEN_LIFE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::preview::testing, db::repository::share::ShareKind};

    #[test]
    fn a_sender_may_add_and_take_back_for_a_day() {
        let mut share = testing::share(ShareKind::File);
        share.private = true;
        let sent = share.created_at;
        let soon = sent + Duration::hours(23);
        for (deed, allowed) in [
            (Deed::Read, false),
            (Deed::Append, true),
            (Deed::Edit, false),
            (Deed::Delete, true),
        ] {
            assert_eq!(token_allows(&share, deed, soon), allowed, "{deed:?}");
            assert!(
                !token_allows(&share, deed, sent + DEPOSIT_TOKEN_LIFE),
                "{deed:?} a day later"
            );
        }
    }

    /// Nobody else could ever manage it.
    #[test]
    fn a_share_made_without_an_account_is_its_token_holders_for_good() {
        let share = testing::share(ShareKind::File);
        let later = share.created_at + Duration::days(300);
        for deed in [Deed::Read, Deed::Append, Deed::Edit, Deed::Delete] {
            assert!(token_allows(&share, deed, later), "{deed:?}");
        }
    }
}
