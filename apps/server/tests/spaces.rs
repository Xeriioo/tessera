//! Shares their owner keeps, and shares their visitors add to.
//!
//! The helpers below sit outside a `#[test]` body, where `clippy.toml`'s test
//! exemptions do not reach.
#![expect(clippy::expect_used, reason = "test fixtures; see module docs")]

mod common;

use axum::{
    body::Bytes,
    http::{Method, StatusCode},
};
use common::{
    TestApp, body_string, expect_status,
    sharing::{JPEG, WEBP, answer, answer_json, call, refused, register, text},
};
use serde_json::{Value, json};

const EMPTY: &str = "";

/// A file share of `owner`, holding `one.txt`.
async fn share_of(app: &TestApp, owner: &str) -> String {
    let made = answer(
        app,
        Method::POST,
        "/api/v1/shares?filename=one.txt",
        &[("cookie", owner)],
        "one",
        StatusCode::CREATED,
    )
    .await;
    text(&made, "code")
}

async fn patched(app: &TestApp, code: &str, owner: &str, body: &Value) -> Value {
    answer_json(
        app,
        Method::PATCH,
        &format!("/api/v1/shares/{code}"),
        &[("cookie", owner)],
        body,
        StatusCode::OK,
    )
    .await
}

async fn refuses(app: &TestApp, code: &str, headers: &[(&str, &str)], body: &Value, why: &str) {
    let mut headers = headers.to_vec();
    headers.push(("content-type", "application/json"));
    let uri = format!("/api/v1/shares/{code}");
    let response = call(app, Method::PATCH, &uri, &headers, body.to_string()).await;
    refused(response, StatusCode::BAD_REQUEST, why).await;
}

async fn add(
    app: &TestApp,
    code: &str,
    query: &str,
    headers: &[(&str, &str)],
    body: &'static str,
) -> Value {
    let uri = format!("/api/v1/shares/{code}/files?{query}");
    answer(app, Method::POST, &uri, headers, body, StatusCode::CREATED).await
}

fn names(share: &Value) -> Vec<String> {
    share["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|file| text(file, "filename"))
        .collect()
}

#[tokio::test]
async fn a_space_has_no_end_whatever_the_ceiling() {
    let app = TestApp::ready().await;
    let owner = register(&app, "owner").await;
    let code = share_of(&app, &owner).await;
    let cookie = [("cookie", owner.as_str())];

    let kept = patched(&app, &code, &owner, &json!({ "space": true })).await;
    assert_eq!(kept["space"], true);
    assert_eq!(kept["expires_at"], Value::Null);

    refuses(
        &app,
        &code,
        &cookie,
        &json!({ "expires_in_hours": 2 }),
        "conflicting_fields",
    )
    .await;
    refuses(
        &app,
        &code,
        &cookie,
        &json!({ "max_uses": 2 }),
        "conflicting_fields",
    )
    .await;

    let other = share_of(&app, &owner).await;
    let listed = answer(
        &app,
        Method::GET,
        "/api/v1/shares?space=true",
        &cookie,
        EMPTY,
        StatusCode::OK,
    )
    .await;
    assert_eq!(listed["meta"]["total"], 1, "not `{other}`");
    assert_eq!(listed["data"][0]["code"], code);

    let ended = patched(&app, &code, &owner, &json!({ "space": false })).await;
    assert_eq!(ended["space"], false);
    assert!(
        ended["expires_at"].is_string(),
        "back under the instance's rules: {ended}"
    );
}

#[tokio::test]
async fn a_space_needs_an_account_and_an_instance_that_allows_it() {
    let app = TestApp::with_config(|config| config.share.spaces = false).await;
    let owner = register(&app, "owner").await;
    let code = share_of(&app, &owner).await;
    refuses(
        &app,
        &code,
        &[("cookie", &owner)],
        &json!({ "space": true }),
        "spaces_disabled",
    )
    .await;

    let app = TestApp::ready().await;
    let made = answer(
        &app,
        Method::POST,
        "/api/v1/shares?filename=a.txt",
        &[],
        "a",
        StatusCode::CREATED,
    )
    .await;
    let token = text(&made, "management_token");
    for field in ["space", "contributions"] {
        let response = call(
            &app,
            Method::PATCH,
            &format!("/api/v1/shares/{}", text(&made, "code")),
            &[
                ("x-share-management-token", &token),
                ("content-type", "application/json"),
            ],
            json!({ field: true }).to_string(),
        )
        .await;
        expect_status(response, StatusCode::BAD_REQUEST).await;
    }
}

/// The new file takes the old one's place and nobody can fetch the old bytes,
/// under its name or by a page that was open meanwhile.
#[tokio::test]
async fn a_file_is_replaced_in_its_place() {
    let app = TestApp::ready().await;
    let owner = register(&app, "owner").await;
    let cookie = [("cookie", owner.as_str())];
    let code = share_of(&app, &owner).await;
    let before = add(&app, &code, "filename=two.txt", &cookie, "two").await;
    let (first, second) = (
        text(&before["files"][0], "id"),
        text(&before["files"][1], "id"),
    );
    assert_eq!(before["added"], second);

    let after = add(
        &app,
        &code,
        &format!("filename=uno.txt&replaces={first}"),
        &cookie,
        "uno",
    )
    .await;
    assert_eq!(names(&after), ["uno.txt", "two.txt"]);
    let new = text(&after, "added");

    let fetch = async |file: &str| app.get(&format!("/s/{code}/download?file={file}")).await;
    expect_status(fetch(&first).await, StatusCode::NOT_FOUND).await;
    let fresh = fetch(&new).await;
    let tag = fresh.headers()["etag"].clone();
    assert_eq!(body_string(fresh).await, "uno");
    let by_position = fetch("1").await;
    assert_ne!(
        by_position.headers()["etag"],
        tag,
        "same size, another file"
    );
    assert_eq!(body_string(by_position).await, "two");

    // The same through a resumable session.
    let opened = answer(
        &app,
        Method::POST,
        &format!("/api/v1/uploads?code={code}&filename=dos.txt&replaces={second}"),
        &[cookie[0], ("upload-length", "3")],
        EMPTY,
        StatusCode::CREATED,
    )
    .await;
    let finished = send_chunk(&app, &opened, &cookie, b"dos").await;
    let finished = expect_status(finished, StatusCode::CREATED).await;
    assert_eq!(
        names(&common::body_json(finished).await),
        ["uno.txt", "dos.txt"]
    );

    let uri = format!("/api/v1/shares/{code}/files?filename=x&replaces={first}");
    expect_status(
        call(&app, Method::POST, &uri, &cookie, "x").await,
        StatusCode::NOT_FOUND,
    )
    .await;
}

async fn send_chunk(
    app: &TestApp,
    opened: &Value,
    who: &[(&str, &str)],
    bytes: &'static [u8],
) -> axum::response::Response {
    let mut headers = who.to_vec();
    headers.extend([
        ("upload-offset", "0"),
        ("content-type", "application/offset+octet-stream"),
    ]);
    let uri = format!("/api/v1/uploads/{}", text(opened, "id"));
    call(
        app,
        Method::PATCH,
        &uri,
        &headers,
        Bytes::from_static(bytes),
    )
    .await
}

#[tokio::test]
async fn files_are_removed_one_at_a_time_but_never_the_last() {
    let app = TestApp::ready().await;
    let owner = register(&app, "owner").await;
    let stranger = register(&app, "stranger").await;
    let cookie = [("cookie", owner.as_str())];
    let code = share_of(&app, &owner).await;
    add(&app, &code, "filename=two.txt", &cookie, "two").await;
    let full = add(&app, &code, "filename=three.txt", &cookie, "three").await;
    let id = |at: usize| text(&full["files"][at], "id");
    let uri = |id: &str| format!("/api/v1/shares/{code}/files/{id}");

    for who in [&[][..], &[("cookie", stranger.as_str())][..]] {
        expect_status(
            call(&app, Method::DELETE, &uri(&id(1)), who, EMPTY).await,
            StatusCode::NOT_FOUND,
        )
        .await;
    }
    let left = answer(
        &app,
        Method::DELETE,
        &uri(&id(1)),
        &cookie,
        EMPTY,
        StatusCode::OK,
    )
    .await;
    assert_eq!(names(&left), ["one.txt", "three.txt"]);
    // A position nobody has: after the highest, not the count.
    let more = add(&app, &code, "filename=four.txt", &cookie, "four").await;
    assert_eq!(names(&more), ["one.txt", "three.txt", "four.txt"]);

    for at in [0, 2] {
        answer(
            &app,
            Method::DELETE,
            &uri(&id(at)),
            &cookie,
            EMPTY,
            StatusCode::OK,
        )
        .await;
    }
    let last = text(&more, "added");
    let response = call(&app, Method::DELETE, &uri(&last), &cookie, EMPTY).await;
    refused(response, StatusCode::CONFLICT, "share_last_file").await;
}

#[tokio::test]
async fn visitors_add_to_an_album_and_nothing_more() {
    // Closed to anonymous uploads, which is not what this is.
    let app = TestApp::with_config(|config| config.features.anonymous_upload = false).await;
    let owner = register(&app, "owner").await;
    let code = share_of(&app, &owner).await;
    let files = format!("/api/v1/shares/{code}/files");
    let photo = format!("{files}?filename=lake.jpg&sender_name=Camille");

    let closed = call(&app, Method::POST, &photo, &[], JPEG).await;
    expect_status(closed, StatusCode::NOT_FOUND).await;

    let open = patched(&app, &code, &owner, &json!({ "contributions": true })).await;
    let own = text(&open["files"][0], "id");
    let added = answer(&app, Method::POST, &photo, &[], JPEG, StatusCode::CREATED).await;
    let theirs = text(&added, "added");
    assert_eq!(added["files"][1]["added_by"], "Camille");
    assert_eq!(added["files"][1]["contributed"], true);
    assert_eq!(added["files"][0]["contributed"], false);

    let picture = async |file: &str, status: StatusCode| {
        let uri = format!("{files}/{file}/preview");
        expect_status(call(&app, Method::PUT, &uri, &[], WEBP).await, status).await;
    };
    picture(&theirs, StatusCode::NO_CONTENT).await;
    picture(&theirs, StatusCode::NOT_FOUND).await;
    picture(&own, StatusCode::NOT_FOUND).await;

    let swap = call(
        &app,
        Method::POST,
        &format!("{files}?filename=x&replaces={own}"),
        &[],
        "x",
    )
    .await;
    expect_status(swap, StatusCode::BAD_REQUEST).await;
    let removal = call(
        &app,
        Method::DELETE,
        &format!("{files}/{theirs}"),
        &[],
        EMPTY,
    )
    .await;
    expect_status(removal, StatusCode::NOT_FOUND).await;
    let manage = call(
        &app,
        Method::GET,
        &format!("/api/v1/shares/{code}/manage"),
        &[],
        EMPTY,
    )
    .await;
    expect_status(manage, StatusCode::NOT_FOUND).await;

    let described = answer(
        &app,
        Method::GET,
        &format!("/api/v1/shares/{code}"),
        &[],
        EMPTY,
        StatusCode::OK,
    )
    .await;
    assert_eq!(described["contributions"], true);
    assert_eq!(described["yours"], false);
    assert_eq!(names(&described), ["one.txt", "lake.jpg"]);
}

/// A large file outlives the page it was sent from, and the owner may close the
/// album before it is through.
#[tokio::test]
async fn a_large_file_reaches_an_album_only_while_it_is_open() {
    let app = TestApp::with_config(|config| config.features.anonymous_upload = false).await;
    let owner = register(&app, "owner").await;
    let code = share_of(&app, &owner).await;
    patched(&app, &code, &owner, &json!({ "contributions": true })).await;
    let uri = format!("/api/v1/uploads?code={code}&filename=film.mp4&sender_name=Camille");
    let open = async || {
        answer(
            &app,
            Method::POST,
            &uri,
            &[("upload-length", "4")],
            EMPTY,
            StatusCode::CREATED,
        )
        .await
    };

    let opened = open().await;
    let token = text(&opened, "token");
    let sent = send_chunk(&app, &opened, &[("x-upload-token", &token)], b"film").await;
    let sent = common::body_json(expect_status(sent, StatusCode::CREATED).await).await;
    assert_eq!(sent["files"][1]["added_by"], "Camille");

    let opened = open().await;
    let token = text(&opened, "token");
    patched(&app, &code, &owner, &json!({ "contributions": false })).await;
    let late = send_chunk(&app, &opened, &[("x-upload-token", &token)], b"film").await;
    expect_status(late, StatusCode::NOT_FOUND).await;
}

#[tokio::test]
async fn an_album_with_a_password_wants_it_first() {
    let app = TestApp::ready().await;
    let owner = register(&app, "owner").await;
    let code = share_of(&app, &owner).await;
    answer_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/shares/{code}"),
        &[("cookie", &owner), ("x-share-password", "lake2026")],
        &json!({ "contributions": true }),
        StatusCode::OK,
    )
    .await;
    let uri = format!("/api/v1/shares/{code}/files?filename=a.txt");
    let bare = call(&app, Method::POST, &uri, &[], "a").await;
    refused(bare, StatusCode::UNAUTHORIZED, "share_password_required").await;
    add(
        &app,
        &code,
        "filename=a.txt",
        &[("x-share-password", "lake2026")],
        "a",
    )
    .await;

    let unlocked = answer(
        &app,
        Method::POST,
        &format!("/api/v1/shares/{code}/unlock"),
        &[("x-share-password", "lake2026")],
        EMPTY,
        StatusCode::OK,
    )
    .await;
    let ticket = text(&unlocked, "ticket");
    add(
        &app,
        &code,
        "filename=b.txt",
        &[("x-share-ticket", &ticket)],
        "b",
    )
    .await;
}
