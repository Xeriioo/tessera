//! Request links: asking people without an account to send files.
//!
//! The link lives here. What is sent through it does not: a deposit is an
//! ordinary share made by the ordinary routes, `POST /shares` and
//! `POST /uploads` with `?request={code}`, which come to `admitted` to learn
//! whose account it lands in and what it may be.
//!
//! # The owner answers for a deposit, the sender does not
//!
//! Whoever holds the link needs nothing: no account, no permission, and no
//! instance that accepts anonymous uploads. Making the link was the permission.
//! So every ceiling, the quota and the role are the owner's, and a visitor who
//! happens to be signed in is treated like one who is not.
//!
//! In return a deposit is private (see [`gate`]), so a link asking for files is
//! not a way to publish some.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use serde::{Deserialize, Serialize};
use tessera_core::{Permission, RequestId, RetrievalCode};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;

use crate::{
    api::{
        Patch, REQUESTS_TAG,
        extract::{ApiJson, ApiPath, ApiQuery},
        gate::{self, Answer, Visitor},
        patched, shares,
        shares::{PageMeta, SharePageParams},
        tokens::format_timestamp,
    },
    audit::{Actor, Event, Request, Target, action},
    auth::{extract::CurrentUser, password},
    db::repository::{
        request::{FileRequest, RequestChanges, Standing},
        share::Change,
        upload::DepositSession,
        user::User,
    },
    error::{Error, ErrorCode, Result},
    state::AppState,
};

/// Header carrying a request link's password.
///
/// Not the share's header: a sender makes a share with the request they send
/// it in, and one header could not say which of the two it was for.
pub(crate) const PASSWORD_HEADER: &str = "x-request-password";

/// How long a request takes files when its owner does not say.
const DEFAULT_HOURS: u64 = 24 * 7;
/// The longest one may. A link that lets strangers write to an account should
/// not be something its owner has to remember to take down.
const MAX_HOURS: u64 = 24 * 90;

/// The most deposits a request may allow: what the column can hold.
const MAX_DEPOSITS: u32 = i32::MAX.unsigned_abs();
/// The largest file limit a request may set, for the same reason.
const MAX_FILE_BYTES: u64 = i64::MAX.unsigned_abs();

/// The most items a request may expect, and the most extensions it may take.
const MAX_LISTED: usize = 30;
/// Longest name of an item, in characters.
const MAX_ITEM_NAME: usize = 80;
/// Longest extension, `tar.gz` counted whole.
const MAX_EXTENSION: usize = 16;

/// Longest `sender_name`, in characters. A name, not a second message.
pub(crate) const MAX_SENDER_NAME: usize = 80;

/// Body of `POST /requests`. The password, if any, travels in
/// `X-Share-Password`, as a share's does.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateRequestRequest {
    /// What is being asked for, up to 191 characters.
    #[schema(example = "Photos from Saturday")]
    pub title: String,
    /// A longer explanation, up to 500 characters. Line breaks are kept.
    #[schema(example = "The ones from the lake, please.")]
    pub message: Option<String>,
    /// How long from now it takes files, up to 2160 hours (90 days). Omit for
    /// 168, a week.
    #[schema(example = 168)]
    pub expires_in_hours: Option<u64>,
    /// How many times it may be answered. Omit for no limit.
    #[schema(example = 10)]
    pub max_deposits: Option<u32>,
    /// The largest file it takes. Omit for whatever the account allows.
    #[schema(example = 104_857_600_u64)]
    pub max_file_bytes: Option<u64>,
    /// What is expected, by name, up to 30 of them. Senders say which one each
    /// file is. Omit to ask for files in general.
    #[serde(default)]
    #[schema(example = json!(["Passport", "Proof of address"]))]
    pub items: Vec<String>,
    /// The file extensions it takes, up to 30. Omit for any.
    #[serde(default)]
    #[schema(example = json!(["pdf", "jpg"]))]
    pub accepts: Vec<String>,
}

/// Body of `PATCH /requests/{code}`. Omitting a field leaves it alone, and
/// `null` clears it where it can be cleared.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchRequestRequest {
    /// What is being asked for, up to 191 characters. Cannot be removed.
    #[serde(default, deserialize_with = "patched")]
    #[schema(value_type = Option<String>, example = "Photos from Saturday")]
    pub title: Patch<String>,
    /// A longer explanation, up to 500 characters. Line breaks are kept. `null`
    /// removes it.
    #[serde(default, deserialize_with = "patched")]
    #[schema(value_type = Option<String>, example = "The ones from the lake, please.")]
    pub message: Patch<String>,
    /// How long from now it takes files, up to 2160 hours (90 days). A request
    /// always ends, so `null` is refused.
    #[serde(default, deserialize_with = "patched")]
    #[schema(value_type = Option<u64>, example = 168)]
    pub expires_in_hours: Patch<u64>,
    /// How many times it may be answered, those already received included.
    /// `null` removes the limit.
    #[serde(default, deserialize_with = "patched")]
    #[schema(value_type = Option<u32>, example = 10)]
    pub max_deposits: Patch<u32>,
    /// The largest file it takes. `null` leaves it to the account's own limit.
    #[serde(default, deserialize_with = "patched")]
    #[schema(value_type = Option<u64>, example = 104_857_600_u64)]
    pub max_file_bytes: Patch<u64>,
    /// What is expected, by name. Replaces the list; empty to ask for files in
    /// general.
    #[serde(default)]
    pub items: Option<Vec<String>>,
    /// The file extensions it takes. Replaces the list; empty for any.
    #[serde(default)]
    pub accepts: Option<Vec<String>>,
    /// Closes it, or opens it again.
    #[serde(default)]
    pub closed: Option<bool>,
    /// Removes its password. Setting one is `X-Share-Password`; sending both is
    /// refused.
    #[serde(default)]
    pub remove_password: bool,
}

/// Something a request expects, as the account that made it sees it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RequestItem {
    /// What it is.
    #[schema(example = "Passport")]
    pub name: String,
    /// Whether a file was sent as this.
    pub received: bool,
}

/// A request link, as the account that made it sees it.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RequestResponse {
    /// The code in its address.
    #[schema(example = "7RT2W9HD")]
    pub code: String,
    /// Where it lives, relative to this instance's origin.
    #[schema(example = "/r/7RT2W9HD")]
    pub path: String,
    /// What is being asked for.
    #[schema(example = "Photos from Saturday")]
    pub title: String,
    /// A longer explanation, shown under the title. May hold line breaks.
    pub message: Option<String>,
    /// Whether a sender must present a password.
    pub has_password: bool,
    /// When it stops taking files, RFC 3339.
    pub expires_at: String,
    /// How many times it may be answered, or `null` for no limit.
    #[schema(example = 10)]
    pub max_deposits: Option<u32>,
    /// How many times it has been answered, uploads still arriving included.
    pub deposit_count: u32,
    /// How many of those have not been opened yet, expired ones aside.
    pub unopened_count: u64,
    /// The largest file it takes, or `null` for whatever the account allows.
    #[schema(example = 104_857_600_u64)]
    pub max_file_bytes: Option<u64>,
    /// What it expects. Empty when it asks for files in general.
    pub items: Vec<RequestItem>,
    /// The file extensions it takes. Empty for any.
    #[schema(example = json!(["pdf", "jpg"]))]
    pub accepts: Vec<String>,
    /// Whether it was closed by hand. It can be opened again.
    pub closed: bool,
    /// When it was created, RFC 3339.
    pub created_at: String,
}

impl RequestResponse {
    fn new(request: &FileRequest, unopened_count: u64, received: &HashSet<String>) -> Self {
        Self {
            code: request.code.as_str().to_owned(),
            path: format!("/r/{}", request.code),
            title: request.title.clone(),
            message: request.message.clone(),
            has_password: request.password_hash.is_some(),
            expires_at: format_timestamp(request.expires_at),
            max_deposits: request.max_deposits,
            deposit_count: request.deposit_count,
            unopened_count,
            max_file_bytes: request.max_file_bytes,
            items: request
                .items
                .iter()
                .map(|name| RequestItem {
                    name: name.clone(),
                    received: received.contains(name),
                })
                .collect(),
            accepts: request.accepts.clone(),
            closed: request.closed_at.is_some(),
            created_at: format_timestamp(request.created_at),
        }
    }
}

/// A page of the caller's request links.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RequestPage {
    /// The requests on this page.
    pub data: Vec<RequestResponse>,
    /// The collection they came from.
    pub meta: PageMeta,
}

/// A request link, as the person asked to answer it sees it.
///
/// What is asked, and by whom, is withheld until the password is presented, for
/// the reason a locked share describes nothing.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PublicRequestResponse {
    /// The code in its address.
    #[schema(example = "7RT2W9HD")]
    pub code: String,
    /// What is being asked for. `null` while locked.
    #[schema(example = "Photos from Saturday")]
    pub title: Option<String>,
    /// A longer explanation. May hold line breaks. `null` while locked.
    pub message: Option<String>,
    /// The username of whoever is asking. `null` while locked.
    #[schema(example = "camille")]
    pub requester: Option<String>,
    /// Whether a password must be presented to answer it.
    pub needs_password: bool,
    /// Whether the fields above are filled in, and files would be accepted.
    pub unlocked: bool,
    /// When it stops taking files, RFC 3339.
    pub expires_at: String,
    /// The largest file it takes, once the request's own limit, its owner's and
    /// the instance's are all counted.
    #[schema(example = 104_857_600_u64)]
    pub max_file_bytes: u64,
    /// How many more times it can be answered, or `null` for no limit.
    #[schema(example = 9)]
    pub deposits_remaining: Option<u32>,
    /// What is expected, by name. Empty when files in general are, and while
    /// locked.
    #[schema(example = json!(["Passport", "Proof of address"]))]
    pub items: Vec<String>,
    /// The file extensions it takes. Empty for any.
    #[schema(example = json!(["pdf", "jpg"]))]
    pub accepts: Vec<String>,
}

/// Makes a link other people can send files to.
///
/// Whoever has it uploads without an account, through `POST /shares` or
/// `POST /uploads` with `?request={code}`. What arrives is the caller's: their
/// quota, their limits, and only they can open it.
///
/// # Errors
///
/// `400` for a value that is unusable, `401` when nothing was signed in, `403`
/// when the account may not upload.
#[utoipa::path(
    post,
    path = "/requests",
    operation_id = "create_request",
    tag = REQUESTS_TAG,
    params(("X-Share-Password" = Option<String>, Header, description = "A password senders must present")),
    request_body = CreateRequestRequest,
    responses(
        (status = 201, description = "Created", body = RequestResponse),
        (status = 400, description = "A value is unusable", body = crate::error::ErrorBody),
        (status = 401, description = "Not signed in", body = crate::error::ErrorBody),
        (status = 403, description = "The credential does not carry `shares:create`", body = crate::error::ErrorBody),
        (status = 409, description = "No unused code could be found", body = crate::error::ErrorBody),
    ),
    security(("session" = []), ("bearer" = [])),
)]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentUser,
    origin: Request,
    headers: HeaderMap,
    ApiJson(body): ApiJson<CreateRequestRequest>,
) -> Result<(StatusCode, Json<RequestResponse>)> {
    current.require(Permission::SharesCreate)?;

    let now = OffsetDateTime::now_utc();
    let mut request = FileRequest {
        id: RequestId::generate(),
        // Replaced on each attempt below.
        code: RetrievalCode::parse("0000").unwrap_or_else(|_| unreachable!("four zeroes parse")),
        user_id: current.user.id,
        title: titled(Some(body.title))?,
        message: shares::checked_message(body.message)?,
        password_hash: None,
        max_deposits: body.max_deposits.map(deposits_within).transpose()?,
        deposit_count: 0,
        max_file_bytes: body.max_file_bytes.map(bytes_within).transpose()?,
        items: expected(body.items)?,
        accepts: extensions(body.accepts)?,
        closed_at: None,
        expires_at: lasting(body.expires_in_hours.unwrap_or(DEFAULT_HOURS), now)?,
        created_at: now,
        updated_at: now,
    };
    // Last of the checks: hashing is the expensive one.
    if let Some(chosen) = shares::share_password(&headers)? {
        request.password_hash = Some(password::hash(chosen, state.config().auth.hashing).await?);
    }
    insert_with_fresh_code(&state, &mut request).await?;

    Event::success(action::REQUEST_CREATE, Actor::of(&current))
        .on(Target::Request(request.id))
        .with(serde_json::json!({
            "expires_at": format_timestamp(request.expires_at),
            "max_deposits": request.max_deposits,
            "has_password": request.password_hash.is_some(),
        }))
        .record(&state, &origin)
        .await;
    Ok((
        StatusCode::CREATED,
        Json(RequestResponse::new(&request, 0, &HashSet::new())),
    ))
}

/// Inserts the request, trying another code each time one is already taken.
///
/// Codes of requests and of shares are two sets: `/r/` and `/s/` say which one
/// is meant, so the same code in both is no collision.
async fn insert_with_fresh_code(state: &AppState, request: &mut FileRequest) -> Result<()> {
    for _ in 0..shares::CODE_ATTEMPTS {
        request.code = shares::generate_code(state.config().share.code_length)?;
        let Err(error) = state.requests.insert(request).await else {
            return Ok(());
        };
        // Look, do not assume every failure is a collision. As for shares.
        if state.requests.find_by_code(&request.code).await?.is_none() {
            return Err(error.into());
        }
    }
    Err(Error::new(ErrorCode::CodeSpaceExhausted))
}

/// Lists the caller's request links, newest first.
///
/// # Errors
///
/// `401` when nothing was signed in.
#[utoipa::path(
    get,
    path = "/requests",
    operation_id = "list_requests",
    tag = REQUESTS_TAG,
    params(SharePageParams),
    responses(
        (status = 200, description = "A page of the caller's requests", body = RequestPage),
        (status = 400, description = "`limit` or `offset` is not a number", body = crate::error::ErrorBody),
        (status = 401, description = "Not signed in", body = crate::error::ErrorBody),
        (status = 403, description = "The credential does not carry `shares:read`", body = crate::error::ErrorBody),
    ),
    security(("session" = []), ("bearer" = [])),
)]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    ApiQuery(params): ApiQuery<SharePageParams>,
) -> Result<Json<RequestPage>> {
    current.require(Permission::SharesRead)?;

    let (limit, offset) = shares::page_bounds(&params)?;
    let requests = state
        .requests
        .list_for_user(current.user.id, limit, offset)
        .await?;
    let unopened = unopened_of(&state, &requests).await?;
    let received = received_of(&state, &requests).await?;
    let nothing = HashSet::new();
    Ok(Json(RequestPage {
        data: requests
            .iter()
            .map(|request| {
                let id = request.id.to_string();
                RequestResponse::new(
                    request,
                    unopened.get(&id).copied().unwrap_or(0),
                    received.get(&id).unwrap_or(&nothing),
                )
            })
            .collect(),
        meta: PageMeta {
            total: state.requests.count_for_user(current.user.id).await?,
            limit,
            offset,
        },
    }))
}

/// How many deposits of each request wait to be opened, by its identifier.
async fn unopened_of(state: &AppState, requests: &[FileRequest]) -> Result<HashMap<String, u64>> {
    let ids: Vec<_> = requests.iter().map(|request| request.id).collect();
    Ok(state
        .shares
        .unopened_deposits(&ids, OffsetDateTime::now_utc())
        .await?)
}

/// Which of its items each request has received, by its identifier. Only those
/// that expect some are looked up.
async fn received_of(
    state: &AppState,
    requests: &[FileRequest],
) -> Result<HashMap<String, HashSet<String>>> {
    let ids: Vec<_> = requests
        .iter()
        .filter(|request| !request.items.is_empty())
        .map(|request| request.id)
        .collect();
    Ok(state.shares.received_items(&ids).await?)
}

/// Describes a request link to somebody about to answer it.
///
/// # Errors
///
/// `401` when the password given was wrong, `404` when nothing has that code,
/// `410` when it has expired, was closed, or has all it asked for.
#[utoipa::path(
    get,
    path = "/requests/{code}",
    operation_id = "describe_request",
    tag = REQUESTS_TAG,
    params(
        ("code" = String, Path, description = "The request's code, normalised as a share's is"),
        ("X-Request-Password" = Option<String>, Header, description = "The request's password, if it has one"),
    ),
    responses(
        (status = 200, description = "What is being asked for", body = PublicRequestResponse),
        (status = 401, description = "Wrong password", body = crate::error::ErrorBody),
        (status = 404, description = "No such code", body = crate::error::ErrorBody),
        (status = 410, description = "Expired, closed, or full", body = crate::error::ErrorBody),
        (status = 429, description = "Too many lookups or password attempts", body = crate::error::ErrorBody),
    ),
)]
pub async fn describe(
    State(state): State<AppState>,
    ApiPath(code): ApiPath<String>,
    visitor: Visitor,
) -> Result<Json<PublicRequestResponse>> {
    let (request, owner) = open(&state, &code, &visitor).await?;
    // Without the header a locked request still answers, so the page can ask
    // for the password. It says only that there is one.
    let needs_password = request.password_hash.is_some();
    let unlocked = !needs_password || visitor.headers().contains_key(PASSWORD_HEADER);
    if unlocked {
        unlock(&state, &request, &visitor).await?;
    }
    let max_file_bytes = largest_file(&state, &request, &owner).await?;

    Ok(Json(PublicRequestResponse {
        code: request.code.as_str().to_owned(),
        needs_password,
        unlocked,
        expires_at: format_timestamp(request.expires_at),
        max_file_bytes,
        deposits_remaining: request.remaining(),
        title: unlocked.then_some(request.title),
        message: request.message.filter(|_| unlocked),
        requester: unlocked.then(|| owner.username.to_string()),
        items: if unlocked { request.items } else { Vec::new() },
        accepts: request.accepts,
    }))
}

/// Changes one of the caller's request links.
///
/// Works on one that has ended too, so it can be extended or opened again.
///
/// # Errors
///
/// `400` for a value that is unusable, `404` when no request of the caller's has
/// that code.
#[utoipa::path(
    patch,
    path = "/requests/{code}",
    operation_id = "update_request",
    tag = REQUESTS_TAG,
    params(
        ("code" = String, Path, description = "The request's code, normalised as a share's is"),
        ("X-Share-Password" = Option<String>, Header, description = "A new password for the request"),
    ),
    request_body = PatchRequestRequest,
    responses(
        (status = 200, description = "The request as it now stands", body = RequestResponse),
        (status = 400, description = "A value is unusable", body = crate::error::ErrorBody),
        (status = 401, description = "Not signed in", body = crate::error::ErrorBody),
        (status = 403, description = "The credential does not carry `shares:create`", body = crate::error::ErrorBody),
        (status = 404, description = "No request of yours has that code", body = crate::error::ErrorBody),
    ),
    security(("session" = []), ("bearer" = [])),
)]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentUser,
    origin: Request,
    ApiPath(code): ApiPath<String>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<PatchRequestRequest>,
) -> Result<Json<RequestResponse>> {
    current.require(Permission::SharesCreate)?;
    let request = own(&state, &current, &code).await?;

    let now = OffsetDateTime::now_utc();
    let changes = changes_of(&state, body, &headers, now).await?;
    let closed = changes.closed;
    if !state.requests.update(request.id, changes, now).await? {
        return Err(Error::NotFound);
    }
    let request = state
        .requests
        .find_by_id(request.id)
        .await?
        .ok_or(Error::NotFound)?;

    Event::success(action::REQUEST_UPDATE, Actor::of(&current))
        .on(Target::Request(request.id))
        .with(serde_json::json!({
            "closed": closed,
            "expires_at": format_timestamp(request.expires_at),
            "max_deposits": request.max_deposits,
            "has_password": request.password_hash.is_some(),
        }))
        .record(&state, &origin)
        .await;
    let one = std::slice::from_ref(&request);
    let unopened = unopened_of(&state, one).await?;
    let received = received_of(&state, one).await?;
    Ok(Json(RequestResponse::new(
        &request,
        unopened.values().sum(),
        &received.into_values().flatten().collect(),
    )))
}

/// What a `PATCH` asks for, each value checked.
async fn changes_of(
    state: &AppState,
    body: PatchRequestRequest,
    headers: &HeaderMap,
    now: OffsetDateTime,
) -> Result<RequestChanges> {
    let supplied = shares::share_password(headers)?;
    if supplied.is_some() && body.remove_password {
        return Err(shares::password_both_ways());
    }
    Ok(RequestChanges {
        title: body.title.map(titled).transpose()?,
        message: match body.message {
            None => Change::Keep,
            Some(message) => Change::Set(shares::checked_message(message)?),
        },
        max_deposits: match body.max_deposits {
            None => Change::Keep,
            Some(most) => Change::Set(most.map(deposits_within).transpose()?),
        },
        max_file_bytes: match body.max_file_bytes {
            None => Change::Keep,
            Some(bytes) => Change::Set(bytes.map(bytes_within).transpose()?),
        },
        items: body.items.map(expected).transpose()?,
        accepts: body.accepts.map(extensions).transpose()?,
        closed: body.closed,
        expires_at: body
            .expires_in_hours
            // `null` would mean "never", and zero is refused with the same
            // bounds: a request always ends.
            .map(|hours| lasting(hours.unwrap_or(0), now))
            .transpose()?,
        // Last, for the reason `create` gives.
        password_hash: match supplied {
            Some(chosen) => Change::Set(Some(
                password::hash(chosen, state.config().auth.hashing).await?,
            )),
            None if body.remove_password => Change::Set(None),
            None => Change::Keep,
        },
    })
}

/// Deletes one of the caller's request links.
///
/// What was already received stays, and stays private to the caller.
///
/// # Errors
///
/// `404` when no request of the caller's has that code.
#[utoipa::path(
    delete,
    path = "/requests/{code}",
    operation_id = "delete_request",
    tag = REQUESTS_TAG,
    params(("code" = String, Path, description = "The request's code, normalised as a share's is")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "Not signed in", body = crate::error::ErrorBody),
        (status = 403, description = "The credential does not carry `shares:delete`", body = crate::error::ErrorBody),
        (status = 404, description = "No request of yours has that code", body = crate::error::ErrorBody),
    ),
    security(("session" = []), ("bearer" = [])),
)]
pub async fn delete(
    State(state): State<AppState>,
    current: CurrentUser,
    origin: Request,
    ApiPath(code): ApiPath<String>,
) -> Result<StatusCode> {
    current.require(Permission::SharesDelete)?;
    let request = own(&state, &current, &code).await?;
    state.requests.delete(request.id).await?;
    Event::success(action::REQUEST_DELETE, Actor::of(&current))
        .on(Target::Request(request.id))
        .with(serde_json::json!({ "deposits": request.deposit_count }))
        .record(&state, &origin)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

/// The caller's request with this code. Another account's answers like none.
pub(crate) async fn own(
    state: &AppState,
    current: &CurrentUser,
    code: &str,
) -> Result<FileRequest> {
    let code = RetrievalCode::parse(code).map_err(|_| Error::NotFound)?;
    state
        .requests
        .find_by_code(&code)
        .await?
        .filter(|request| request.user_id == current.user.id)
        .ok_or(Error::NotFound)
}

/// The request with this code and the account it belongs to, if it still takes
/// files.
///
/// Counted against the same allowance as a share's code: both are guesses at
/// eight random characters, and one source has one allowance for guessing.
async fn open(state: &AppState, code: &str, visitor: &Visitor) -> Result<(FileRequest, User)> {
    let source = visitor.source();
    gate::within_lookups(state, source)?;
    let found = match RetrievalCode::parse(code) {
        Ok(code) => state.requests.find_by_code(&code).await?,
        Err(_) => None,
    };
    let Some(request) = found else {
        state.throttles.lookup.record_failure(source);
        return Err(Error::NotFound);
    };
    still_open(&request)?;

    // Somebody who can no longer sign in or upload can no longer receive
    // either. The link was made under a permission since taken back, and what
    // came through it would be nobody's to open. Closed is what it is.
    let closed = || Error::new(ErrorCode::RequestClosed);
    let owner = state
        .users
        .find_by_id(request.user_id)
        .await?
        .filter(|owner| owner.state.may_sign_in())
        .ok_or_else(closed)?;
    if !state
        .roles
        .permissions_of(owner.id)
        .await?
        .allows(Permission::SharesCreate)
    {
        return Err(closed());
    }
    Ok((request, owner))
}

pub(crate) fn still_open(request: &FileRequest) -> Result<()> {
    match request.standing_at(OffsetDateTime::now_utc()) {
        Standing::Open => Ok(()),
        Standing::Expired => Err(Error::new(ErrorCode::RequestExpired)),
        Standing::Closed => Err(Error::new(ErrorCode::RequestClosed)),
        Standing::Full => Err(Error::new(ErrorCode::RequestFull)),
    }
}

/// Verifies the request's password, when it has one, under the same limits as
/// a share's.
async fn unlock(state: &AppState, request: &FileRequest, visitor: &Visitor) -> Result<()> {
    let Some(stored) = request.password_hash.clone() else {
        return Ok(());
    };
    let source = visitor.source();
    // Named apart from a share's, whose code may be the same.
    let key = format!("request:{}|{source}", request.code);
    let presented = gate::password_in(visitor.headers(), PASSWORD_HEADER);
    match gate::check_password(state, stored, presented, &key, source).await? {
        Answer::Right => Ok(()),
        Answer::Missing => Err(Error::new(ErrorCode::RequestPasswordRequired)),
        Answer::Wrong => Err(Error::new(ErrorCode::RequestPasswordIncorrect)),
    }
}

/// The largest file a request takes: its own figure, within what its owner may
/// store.
async fn largest_file(state: &AppState, request: &FileRequest, owner: &User) -> Result<u64> {
    let allowed = shares::max_file_bytes(state, Some(owner)).await?;
    Ok(request
        .max_file_bytes
        .map_or(allowed, |asked| asked.min(allowed)))
}

/// What somebody at a request link says they are sending.
pub(crate) struct Offer<'a> {
    pub sender_name: Option<String>,
    pub filename: Option<&'a str>,
    /// Which of the request's items it is.
    pub item: Option<String>,
}

/// A sender let through a request link, and on whose behalf.
pub(crate) struct Admission {
    /// Whose account the deposit lands in, and whose ceilings it answers to.
    pub owner: User,
    /// The request, and what the sender calls themselves.
    pub deposit: DepositSession,
    /// The largest file it may be. See [`PublicRequestResponse::max_file_bytes`].
    pub max_file_bytes: u64,
    /// The place it takes among `max_deposits`. Given back when dropped.
    pub place: Place,
}

/// Lets a sender through a request link: it is open, they know its password if
/// it has one, and there is a place left, which this takes.
///
/// # Errors
///
/// As [`describe`], and `401` without the password too: this is where files
/// would start arriving.
pub(crate) async fn admitted(
    state: &AppState,
    code: &str,
    offer: Offer<'_>,
    visitor: &Visitor,
) -> Result<Admission> {
    let sender_name = shares::checked_label(offer.sender_name, "sender_name", MAX_SENDER_NAME)?;
    let (request, owner) = open(state, code, visitor).await?;
    unlock(state, &request, visitor).await?;
    let item = Terms::of(&request).admit(offer.filename, offer.item)?;
    let max_file_bytes = largest_file(state, &request, &owner).await?;

    // The database decides, so of two senders after the last place one gets it.
    if !state
        .requests
        .claim(request.id, OffsetDateTime::now_utc())
        .await?
    {
        // It was open a moment ago. Read again to say what changed.
        let now = state.requests.find_by_id(request.id).await?;
        still_open(&now.ok_or(Error::NotFound)?)?;
        return Err(Error::new(ErrorCode::RequestFull));
    }
    Ok(Admission {
        owner,
        deposit: DepositSession {
            request_id: Some(request.id),
            sender_name,
            item,
        },
        max_file_bytes,
        place: Place {
            state: state.clone(),
            request: Some(request.id),
        },
    })
}

/// One of a request's places, held while an upload is under way.
///
/// Dropping it gives the place back, which is what covers a sender who closes
/// the page: their connection goes, the handler is dropped where it stood, and
/// no line after that runs. [`kept`](Self::kept) is for the upload that became
/// a deposit, or a session that now carries the place itself.
///
/// The one thing that loses a place is the process dying mid-upload. The owner
/// can raise the figure; counting deposits instead of places would tell a
/// sender "somebody was faster" after they had sent everything.
pub(crate) struct Place {
    state: AppState,
    request: Option<RequestId>,
}

impl Place {
    /// The place is used, and no longer this value's to give back.
    pub(crate) fn kept(mut self) {
        self.request = None;
    }

    /// Gives it back now, for a refusal the caller is still here to read: the
    /// next attempt must find the place free.
    pub(crate) async fn give_back(mut self) {
        if let Some(request) = self.request.take() {
            release(&self.state, request).await;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let Some(request) = self.request.take() else {
            return;
        };
        let state = self.state.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { release(&state, request).await });
        }
    }
}

/// Gives one of a request's places back.
///
/// Logged and not returned when it fails: whatever freed the place has already
/// happened, and undoing that over a counter would be worse.
pub(crate) async fn release(state: &AppState, request: RequestId) {
    if let Err(error) = state.requests.release(request).await {
        tracing::warn!(%error, %request, "could not give a request's place back");
    }
}

/// What a request asks of each file sent to it.
#[derive(Debug, Default)]
pub(crate) struct Terms {
    /// The largest file, or `None` when only the owner's ceilings apply.
    pub max_file_bytes: Option<u64>,
    /// The extensions taken. Empty for any.
    accepts: Vec<String>,
    /// What is expected, by name.
    items: Vec<String>,
}

impl Terms {
    fn of(request: &FileRequest) -> Self {
        Self {
            max_file_bytes: request.max_file_bytes,
            accepts: request.accepts.clone(),
            items: request.items.clone(),
        }
    }

    /// The item a file is recorded as, if it is one the request takes at all.
    ///
    /// # Errors
    ///
    /// `415` for a file of another type, `400` for an item that is not on the
    /// list.
    pub(crate) fn admit(
        &self,
        filename: Option<&str>,
        item: Option<String>,
    ) -> Result<Option<String>> {
        takes(&self.accepts, filename)?;
        let item = shares::checked_label(item, "item", MAX_ITEM_NAME)?;
        if item.as_ref().is_some_and(|item| !self.items.contains(item)) {
            return Err(Error::invalid("item", "not_expected")
                .with_message("the request does not list this `item`"));
        }
        Ok(item)
    }
}

/// The [`Terms`] of a request as it is now, so what its owner changed since the
/// first file holds for the next. One deleted meanwhile asks for nothing.
pub(crate) async fn terms(state: &AppState, request: Option<RequestId>) -> Result<Terms> {
    let Some(request) = request else {
        return Ok(Terms::default());
    };
    let request = state.requests.find_by_id(request).await?;
    Ok(request.as_ref().map(Terms::of).unwrap_or_default())
}

/// Refuses everything a deposit cannot be, before anything arrives.
///
/// It is a plain, named file. Encryption would leave the owner with bytes only
/// the sender can read, and how long it lasts, how often it may be fetched and
/// under which password are for whoever keeps it to say.
///
/// # Errors
///
/// `400`, naming the parameter.
pub(crate) fn plain_file_only(
    refused: &[(&'static str, bool)],
    filename: Option<&str>,
    headers: &HeaderMap,
) -> Result<()> {
    let password = (
        "X-Share-Password",
        headers.contains_key(gate::PASSWORD_HEADER),
    );
    if let Some((field, _)) = refused.iter().chain([&password]).find(|(_, given)| *given) {
        return Err(
            Error::invalid(field, "not_for_request").with_message(format!(
                "`{field}` does not apply to a file sent to a request"
            )),
        );
    }
    if filename.is_none_or(|name| name.trim().is_empty()) {
        return Err(Error::new(ErrorCode::ValueEmpty)
            .with_detail("field", "filename")
            .with_message("a file sent to a request must have a `filename`"));
    }
    Ok(())
}

/// Refuses a parameter that only means something along with `request`.
///
/// # Errors
///
/// `400`, naming the parameter.
pub(crate) fn only_through_one(field: &'static str, given: bool) -> Result<()> {
    if given {
        return Err(Error::invalid(field, "only_with_request")
            .with_message(format!("`{field}` is only for a file sent to a `request`")));
    }
    Ok(())
}

/// A request's title: a share's rules, and there must be one.
fn titled(value: Option<String>) -> Result<String> {
    shares::checked_label(value, "title", shares::MAX_TEXT_FIELD)?
        .ok_or_else(|| Error::new(ErrorCode::ValueEmpty).with_detail("field", "title"))
}

/// The names of what a request expects, tidied. Two the same would be one box to
/// tick twice, so the second goes.
fn expected(items: Vec<String>) -> Result<Vec<String>> {
    within_list("items", items.len())?;
    let mut names: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        let name = shares::checked_label(Some(item), "items", MAX_ITEM_NAME)?;
        names.extend(name.filter(|name| !names.contains(name)));
    }
    Ok(names)
}

/// The extensions a request takes, lowercase and without their dot.
fn extensions(accepts: Vec<String>) -> Result<Vec<String>> {
    within_list("accepts", accepts.len())?;
    let mut extensions: Vec<String> = Vec::with_capacity(accepts.len());
    for given in accepts {
        let extension = given.trim().trim_start_matches('.').to_lowercase();
        if extension.is_empty() {
            continue;
        }
        // `tar.gz` is one, `../x` and `*` are not.
        let plain = extension.len() <= MAX_EXTENSION
            && extension
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()));
        if !plain {
            return Err(Error::invalid("accepts", "extension")
                .with_message("`accepts` lists file extensions, such as `pdf` or `tar.gz`"));
        }
        if !extensions.contains(&extension) {
            extensions.push(extension);
        }
    }
    Ok(extensions)
}

fn within_list(field: &'static str, length: usize) -> Result<()> {
    if length > MAX_LISTED {
        return Err(
            Error::out_of_range(field, None, u64::try_from(MAX_LISTED).ok())
                .with_message(format!("`{field}` holds at most {MAX_LISTED} entries")),
        );
    }
    Ok(())
}

/// Refuses a file whose name does not end in one of the extensions a request
/// takes.
///
/// By its name only. This keeps an honest sender from sending the wrong thing,
/// and is no guard against one who renames a file: `share.blocked_extensions`
/// is, and applies here as everywhere.
fn takes(accepts: &[String], filename: Option<&str>) -> Result<()> {
    if accepts.is_empty() {
        return Ok(());
    }
    let name = filename.unwrap_or_default().to_lowercase();
    let taken = accepts.iter().any(|extension| {
        name.strip_suffix(extension.as_str())
            .is_some_and(|rest| rest.ends_with('.'))
    });
    if taken {
        return Ok(());
    }
    Err(Error::new(ErrorCode::RequestFileType).with_detail("accepts", accepts))
}

/// When a request of this many hours ends.
fn lasting(hours: u64, now: OffsetDateTime) -> Result<OffsetDateTime> {
    if !(1..=MAX_HOURS).contains(&hours) {
        return Err(
            Error::out_of_range("expires_in_hours", Some(1), Some(MAX_HOURS)).with_message(
                format!("a request lasts between 1 and {MAX_HOURS} hours, and always ends"),
            ),
        );
    }
    Ok(now.saturating_add(Duration::hours(i64::try_from(hours).unwrap_or(i64::MAX))))
}

fn deposits_within(most: u32) -> Result<u32> {
    if (1..=MAX_DEPOSITS).contains(&most) {
        return Ok(most);
    }
    Err(
        Error::out_of_range("max_deposits", Some(1), Some(u64::from(MAX_DEPOSITS))).with_message(
            format!("`max_deposits` must be between 1 and {MAX_DEPOSITS}"),
        ),
    )
}

fn bytes_within(bytes: u64) -> Result<u64> {
    if (1..=MAX_FILE_BYTES).contains(&bytes) {
        return Ok(bytes);
    }
    Err(
        Error::out_of_range("max_file_bytes", Some(1), Some(MAX_FILE_BYTES)).with_message(format!(
            "`max_file_bytes` must be between 1 and {MAX_FILE_BYTES}"
        )),
    )
}
