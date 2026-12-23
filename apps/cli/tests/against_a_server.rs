//! The commands, against a real server listening on a real port.
//!
//! Nothing is mocked: the server is the same router the binary serves, on an
//! in-memory database and a temporary directory. What these prove is that what
//! the command line seals, the server stores without reading, and the command
//! line opens again.

#![expect(
    clippy::expect_used,
    reason = "test fixture; a panic is how it reports"
)]

use std::{net::SocketAddr, path::Path, sync::Arc};

use tempfile::TempDir;
use tessera_cli::{
    Error,
    client::{Changes, Client},
    expiry::Expiry,
    get, link, login, requests,
    send::{self, Content, Options, Recipient, Sent},
    shares,
};
use tessera_server::{
    api,
    config::{Config, DatabaseConfig},
    db,
    db::repository::storage_backend::StorageBackendRepository,
    security::secret::Sealer,
    state::{AppState, ServiceStatus, Storage},
    storage::{self, Pool},
};
use url::Url;

/// A server on a port, and its data directory: the key, and `blobs` where its
/// files land.
struct Server {
    url: Url,
    blobs: TempDir,
}

async fn server() -> Server {
    let blobs = tempfile::tempdir().expect("temp dir");
    let mut config = Config {
        database: DatabaseConfig {
            url: "sqlite::memory:".to_owned(),
            ..Default::default()
        },
        ..Config::default()
    };
    config.server.data_dir = blobs.path().display().to_string();
    config.features.encryption = true;

    let database = db::connect(&config.database).await.expect("database");
    db::migrate(&database).await.expect("migrations");
    let assets =
        tessera_server::assets::Source::resolve(&config.server.assets_dir).expect("assets");
    // The way the server starts: a key in the data directory, and the first
    // backend written into the empty table.
    let sealer = Sealer::for_config(&config).expect("a usable key");
    let backends = StorageBackendRepository::new(database.clone(), sealer.clone());
    storage::seed(
        &backends,
        &config.server.data_dir,
        time::OffsetDateTime::now_utc(),
    )
    .await
    .expect("seed");
    let configured = backends.all().await.expect("backends");
    let health = storage::health::Health::default();
    let state = AppState::new(
        Arc::new(config),
        database,
        Storage {
            pool: Pool {
                open: storage::build_all(&configured, &health),
                configured,
                health,
            },
            sealer,
        },
        assets,
    );
    state.set_status(ServiceStatus::Ready);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let address = listener.local_addr().expect("an address");
    let app = api::build(state).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await });
    Server {
        url: Url::parse(&format!("http://{address}")).expect("a url"),
        blobs,
    }
}

/// Deterministic bytes that no stretch of could be mistaken for another.
fn content(len: usize, seed: u8) -> Vec<u8> {
    let mut state = u32::from(seed) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        })
        .collect()
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write a file to send");
    path
}

/// Every stored byte, concatenated, to search for plaintext in.
fn stored(server: &Server) -> Vec<u8> {
    fn walk(dir: &Path, into: &mut Vec<u8>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, into);
            } else {
                into.extend(std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut all = Vec::new();
    walk(&server.blobs.path().join("blobs"), &mut all);
    all
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The link a send handed back.
fn address(sent: &Sent) -> &str {
    sent.link.as_deref().expect("a link to hand out")
}

/// An account on `server`, signed in the way `tess login --password` does.
async fn alice(server: &Server) -> Client {
    let registered = reqwest::Client::new()
        .post(server.url.join("/api/v1/auth/register").expect("a url"))
        .json(&serde_json::json!({
            "username": "alice",
            "email": "alice@example.com",
            "password": "a perfectly adequate passphrase",
        }))
        .send()
        .await
        .expect("registered");
    assert!(registered.status().is_success());
    let anonymous = Client::new(server.url.clone(), None).expect("a client");
    let token = login::with_password(
        &anonymous,
        "alice",
        "a perfectly adequate passphrase",
        || Err(Error::Usage("no code was asked for".to_owned())),
    )
    .await
    .expect("a token");
    Client::new(server.url.clone(), Some(token)).expect("a client")
}

/// A photo to send, small but real.
fn picture(dir: &Path, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    image::RgbImage::from_fn(900, 600, |x, y| {
        let shade = |value: u32| u8::try_from(value % 256).unwrap_or(0);
        image::Rgb([shade(x), shade(y), 90])
    })
    .save(&path)
    .expect("a photo");
    path
}

async fn fetch(
    link: &str,
    password: Option<&str>,
    output: &Path,
) -> tessera_cli::Result<get::Fetched> {
    let target = link::parse(link, None)?;
    let client = Client::new(target.server.clone(), None)?;
    get::get(
        &client,
        &target.code,
        target.key,
        password,
        output,
        &mut |_, _, _| {},
    )
    .await
}

/// Larger than one upload part, so it goes up in several requests, and not a
/// multiple of a chunk, so the last chunk is short.
const LARGE: usize = 9 * 1024 * 1024 + 12_345;

#[tokio::test]
async fn files_sealed_with_a_key_in_the_link_come_back_whole() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let large = content(LARGE, 1);
    let small = b"a marker the server must never hold in the clear".to_vec();
    let paths = vec![
        write(local.path(), "large.bin", &large),
        write(local.path(), "notes 報告.txt", &small),
    ];

    let client = Client::new(server.url.clone(), None).unwrap();
    let sent = send::send(
        &client,
        Content::Files(paths),
        Options {
            encrypt: true,
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("send");
    assert!(
        address(&sent).contains('#'),
        "the key rides in the link: {}",
        address(&sent)
    );

    let everything = stored(&server);
    assert!(
        !contains(&everything, &small),
        "plaintext reached the store"
    );
    assert!(
        !contains(&everything, "報告".as_bytes()),
        "a name reached the store"
    );

    let into = tempfile::tempdir().unwrap();
    let fetched = fetch(address(&sent), None, into.path()).await.expect("get");
    assert_eq!(fetched.files.len(), 2);
    assert_eq!(std::fs::read(into.path().join("large.bin")).unwrap(), large);
    assert_eq!(
        std::fs::read(into.path().join("notes 報告.txt")).unwrap(),
        small
    );
}

#[tokio::test]
async fn a_titled_note_and_a_link_are_the_kinds_the_site_makes() {
    let server = server().await;
    let client = Client::new(server.url.clone(), None).unwrap();

    let text = send::send(
        &client,
        Content::Note {
            body: b"fn main() {}".to_vec(),
            language: Some("rust".to_owned()),
        },
        Options {
            title: Some("main.rs".to_owned()),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("a note");
    let described = client.describe(&text.code, None).await.expect("described");
    assert_eq!(described.kind, "text");
    assert_eq!(described.title.as_deref(), Some("main.rs"));
    let into = tempfile::tempdir().unwrap();
    let fetched = fetch(address(&text), None, into.path()).await.expect("get");
    assert_eq!(fetched.note.as_deref(), Some(&b"fn main() {}"[..]));
    assert_eq!(fetched.language.as_deref(), Some("rust"));

    let link = send::send(
        &client,
        Content::Link("https://example.com/long/way".to_owned()),
        Options::default(),
        &mut |_, _, _| {},
    )
    .await
    .expect("a link");
    let described = client.describe(&link.code, None).await.expect("described");
    assert_eq!(described.kind, "link");
    let fetched = fetch(address(&link), None, into.path()).await.expect("get");
    assert_eq!(
        fetched.note.as_deref(),
        Some(&b"https://example.com/long/way"[..])
    );

    let sealed = send::send(
        &client,
        Content::Link("https://example.com".to_owned()),
        Options {
            encrypt: true,
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await;
    assert!(matches!(sealed, Err(Error::Usage(_))));
}

#[tokio::test]
async fn without_the_key_an_encrypted_share_is_refused_with_a_reason() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let client = Client::new(server.url.clone(), None).unwrap();
    let sent = send::send(
        &client,
        Content::Files(vec![write(local.path(), "a.txt", b"sealed")]),
        Options {
            encrypt: true,
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("send");

    let bare = link::to_share(&server.url, &sent.code, None);
    let refusal = fetch(&bare, None, local.path()).await.unwrap_err();
    assert!(refusal.to_string().contains("after `#`"), "{refusal}");
}

#[tokio::test]
async fn a_key_from_a_password_opens_only_with_that_password() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let bytes = content(200_000, 7);
    let client = Client::new(server.url.clone(), None).unwrap();
    let sent = send::send(
        &client,
        Content::Files(vec![write(local.path(), "secret.bin", &bytes)]),
        Options {
            encrypt: true,
            password: Some("correct horse battery staple".to_owned()),
            max_uses: Some(2),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("send");
    assert!(
        !address(&sent).contains('#'),
        "no key in the link: {}",
        address(&sent)
    );

    let into = tempfile::tempdir().unwrap();
    assert!(matches!(
        fetch(address(&sent), None, into.path()).await,
        Err(Error::PasswordRequired)
    ));
    assert!(matches!(
        fetch(
            address(&sent),
            Some("wrong horse battery staple"),
            into.path()
        )
        .await,
        Err(Error::Server { status: 401, .. })
    ));
    fetch(
        address(&sent),
        Some("correct horse battery staple"),
        into.path(),
    )
    .await
    .expect("get with the password");
    assert_eq!(
        std::fs::read(into.path().join("secret.bin")).unwrap(),
        bytes
    );
}

#[tokio::test]
async fn a_short_password_is_refused_before_anything_is_sent() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let client = Client::new(server.url.clone(), None).unwrap();
    let refusal = send::send(
        &client,
        Content::Files(vec![write(local.path(), "a.txt", b"x")]),
        Options {
            encrypt: true,
            password: Some("hunter2".to_owned()),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .unwrap_err();
    assert!(matches!(refusal, Error::Usage(_)), "{refusal}");
    assert!(
        stored(&server).is_empty(),
        "nothing should have been uploaded"
    );
}

#[tokio::test]
async fn a_sealed_note_comes_back_as_text() {
    let server = server().await;
    let client = Client::new(server.url.clone(), None).unwrap();
    let note = "SELECT the_usual_place;\n".as_bytes().to_vec();
    let sent = send::send(
        &client,
        Content::Note {
            body: note.clone(),
            language: Some("sql".to_owned()),
        },
        Options {
            encrypt: true,
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("send");

    let into = tempfile::tempdir().unwrap();
    let fetched = fetch(address(&sent), None, into.path()).await.expect("get");
    assert_eq!(fetched.note, Some(note));
    assert_eq!(fetched.language.as_deref(), Some("sql"));
    assert!(fetched.files.is_empty());
}

/// The same commands without `--encrypt`: an ordinary share with a password.
#[tokio::test]
async fn a_plain_share_with_a_password_still_works() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let client = Client::new(server.url.clone(), None).unwrap();
    let sent = send::send(
        &client,
        Content::Files(vec![write(local.path(), "plain.txt", b"in the clear")]),
        Options {
            password: Some("1234".to_owned()),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("send");

    let into = tempfile::tempdir().unwrap();
    assert!(matches!(
        fetch(address(&sent), None, into.path()).await,
        Err(Error::PasswordRequired)
    ));
    fetch(address(&sent), Some("1234"), into.path())
        .await
        .expect("get");
    assert_eq!(
        std::fs::read(into.path().join("plain.txt")).unwrap(),
        b"in the clear"
    );
}

#[tokio::test]
async fn login_gets_a_token_once_the_browser_approves() {
    let server = server().await;
    let http = reqwest::Client::new();
    let registered = http
        .post(server.url.join("/api/v1/auth/register").expect("a url"))
        .json(&serde_json::json!({
            "username": "alice",
            "email": "alice@example.com",
            "password": "a perfectly adequate passphrase",
        }))
        .send()
        .await
        .expect("registered");
    let cookie = registered
        .headers()
        .get("set-cookie")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .expect("a session cookie")
        .to_owned();

    let client = Client::new(server.url.clone(), None).expect("a client");
    let started = client
        .start_device_sign_in(&login::client_name())
        .await
        .expect("started");
    let url = login::approval_url(&client, &started).expect("a link");
    assert_eq!(url.path(), "/device");

    let waiting = tokio::spawn({
        let client = client.clone();
        let started = started.clone();
        async move { login::wait_for_approval(&client, &started).await }
    });
    let approved = http
        .post(
            server
                .url
                .join(&format!(
                    "/api/v1/auth/device/{}/approve",
                    started.user_code
                ))
                .expect("a url"),
        )
        .header("cookie", cookie)
        .send()
        .await
        .expect("approved");
    assert_eq!(approved.status(), reqwest::StatusCode::NO_CONTENT);

    let token = waiting.await.expect("joined").expect("a token");
    let session: serde_json::Value = http
        .get(server.url.join("/api/v1/auth/session").expect("a url"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("a session")
        .json()
        .await
        .expect("json");
    assert_eq!(session["username"], "alice");
}

#[tokio::test]
async fn login_with_a_password_gets_a_token_and_ends_the_session() {
    let server = server().await;
    let registered = reqwest::Client::new()
        .post(server.url.join("/api/v1/auth/register").expect("a url"))
        .json(&serde_json::json!({
            "username": "alice",
            "email": "alice@example.com",
            "password": "a perfectly adequate passphrase",
        }))
        .send()
        .await
        .expect("registered");
    assert!(registered.status().is_success());

    let client = Client::new(server.url.clone(), None).expect("a client");
    let token = login::with_password(&client, "alice", "a perfectly adequate passphrase", || {
        Err(Error::Usage("no code was asked for".to_owned()))
    })
    .await
    .expect("a token");
    let account = Client::new(server.url.clone(), Some(token))
        .expect("a client")
        .account()
        .await
        .expect("the account");
    assert_eq!(account.username, "alice");

    let refused = login::with_password(&client, "alice", "not the password", || {
        Err(Error::Usage("no code was asked for".to_owned()))
    })
    .await;
    assert!(matches!(refused, Err(Error::Server { status: 401, .. })));
}

#[tokio::test]
async fn ls_lists_your_shares_and_rm_removes_one() {
    let server = server().await;
    let client = alice(&server).await;

    let dir = tempfile::tempdir().expect("temp dir");
    let mut codes = Vec::new();
    for name in ["one.txt", "two.txt"] {
        let path = write(dir.path(), name, b"hello");
        let sent = send::send(
            &client,
            Content::Files(vec![path]),
            Options::default(),
            &mut |_, _, _| {},
        )
        .await
        .expect("send");
        codes.push(link::parse(address(&sent), None).expect("a link").code);
    }

    let mine = shares::all_mine(&client).await.expect("listed");
    let mut listed: Vec<_> = mine.iter().map(|share| share.code.clone()).collect();
    listed.sort();
    let mut sent = codes.clone();
    sent.sort();
    assert_eq!(listed, sent);
    let table = shares::table(&mine, time::OffsetDateTime::now_utc());
    assert!(table.contains("one.txt"), "{table}");

    let gone = codes.first().expect("a code");
    client.delete_share(gone).await.expect("deleted");
    let left = shares::all_mine(&client).await.expect("listed");
    assert_eq!(left.len(), 1);
    assert!(left.iter().all(|share| &share.code != gone));
}

#[tokio::test]
async fn a_share_carries_its_title_message_name_and_thumbnails() {
    let server = server().await;
    let client = alice(&server).await;
    let dir = tempfile::tempdir().expect("temp dir");
    let photos = vec![
        picture(dir.path(), "one.png"),
        picture(dir.path(), "two.jpg"),
    ];
    let options = || Options {
        password: Some("une passphrase é".to_owned()),
        title: Some("Lake".to_owned()),
        message: Some("The ones from Saturday".to_owned()),
        alias: Some("Lake-Photos".to_owned()),
        expires: Some(Expiry::Minutes(90)),
        max_uses: Some(3),
        ..Options::default()
    };
    let sent = send::send(
        &client,
        Content::Files(photos.clone()),
        options(),
        &mut |_, _, _| {},
    )
    .await
    .expect("sent");
    assert!(address(&sent).ends_with("/s/lake-photos"), "{sent:?}");

    let mine = shares::all_mine(&client).await.expect("listed");
    let share = mine.first().expect("the share");
    assert_eq!(share.alias.as_deref(), Some("lake-photos"));
    assert_eq!(share.title.as_deref(), Some("Lake"));
    assert_eq!(share.uses_remaining, Some(3));

    let into = tempfile::tempdir().expect("temp dir");
    let fetched = fetch(address(&sent), Some("une passphrase é"), into.path())
        .await
        .expect("get");
    assert_eq!(fetched.title.as_deref(), Some("Lake"));
    assert_eq!(fetched.message.as_deref(), Some("The ones from Saturday"));
    assert_eq!(fetched.files.len(), 2);

    let path = format!("/api/v1/shares/{}", sent.code);
    let page: serde_json::Value = reqwest::Client::new()
        .get(server.url.join(&path).expect("a url"))
        .header("x-share-password", "une passphrase é".as_bytes())
        .send()
        .await
        .expect("an answer")
        .json()
        .await
        .expect("json");
    let files = page.get("files").and_then(serde_json::Value::as_array);
    let pictured = files
        .into_iter()
        .flatten()
        .filter(|file| file.get("has_preview") == Some(&serde_json::Value::Bool(true)))
        .count();
    assert_eq!(pictured, 2, "{page}");

    // The name is taken: said before anything more is sent.
    let again = send::send(
        &client,
        Content::Files(photos),
        options(),
        &mut |_, _, _| {},
    )
    .await;
    assert!(matches!(again, Err(Error::Usage(_))), "{again:?}");
    assert_eq!(shares::all_mine(&client).await.expect("listed").len(), 1);
}

#[tokio::test]
async fn an_encrypted_title_is_sealed_and_can_be_changed_with_the_key() {
    let server = server().await;
    let client = alice(&server).await;
    let sent = send::send(
        &client,
        Content::Note {
            body: b"SELECT 1".to_vec(),
            language: Some("sql".to_owned()),
        },
        Options {
            encrypt: true,
            title: Some("Payroll".to_owned()),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("sent");
    let described = client.describe(&sent.code, None).await.expect("described");
    assert_eq!(described.title, None);
    assert!(described.sealed_details.is_some());

    let target = link::parse(address(&sent), None).expect("a link");
    let refused = shares::edit(&client, &sent.code, None, Some("Wages"), Changes::default()).await;
    assert!(matches!(refused, Err(Error::Usage(_))), "{refused:?}");
    shares::edit(
        &client,
        &sent.code,
        target.key.as_ref(),
        Some("Wages"),
        Changes::default(),
    )
    .await
    .expect("changed");
    let seen = get::look(&client, &sent.code, target.key, None)
        .await
        .expect("seen");
    assert_eq!(seen.title.as_deref(), Some("Wages"));
}

async fn publish(owner: &Client, code: &str) {
    let open = Changes::default().set("publish", Some(true));
    owner
        .update_share(code, None, &open)
        .await
        .expect("published");
}

#[tokio::test]
async fn a_request_link_receives_files_only_its_owner_can_open() {
    let server = server().await;
    let owner = alice(&server).await;
    let asked = Changes::default()
        .set("title", Some("Photos from Saturday"))
        .set("expires_in_hours", Some(24))
        .password(Some("lac d'été".to_owned()));
    let request = owner.create_request(&asked).await.expect("a request");

    let sender = Client::new(server.url.clone(), None).expect("a client");
    let seen = sender
        .describe_request(&request.code, Some("lac d'été"))
        .await
        .expect("described");
    assert_eq!(seen.title.as_deref(), Some("Photos from Saturday"));
    let dir = tempfile::tempdir().expect("temp dir");
    let photos = vec![
        picture(dir.path(), "one.png"),
        picture(dir.path(), "two.jpg"),
    ];
    let to = |password: Option<&str>| Options {
        to: Some(Recipient {
            code: request.code.clone(),
            password: password.map(str::to_owned),
            sender: Some("Zoé".to_owned()),
            item: None,
        }),
        ..Options::default()
    };
    let refused = send::send(
        &sender,
        Content::Files(photos.clone()),
        to(None),
        &mut |_, _, _| {},
    )
    .await;
    assert!(
        matches!(refused, Err(Error::Server { status: 401, .. })),
        "{refused:?}"
    );
    let sent = send::send(
        &sender,
        Content::Files(photos),
        to(Some("lac d'été")),
        &mut |_, _, _| {},
    )
    .await
    .expect("sent");
    assert_eq!(sent.link, None);

    // Both photos are in the one share, which only its owner opens.
    let mine = shares::all_mine(&owner).await.expect("listed");
    let received = mine.first().expect("a deposit");
    assert_eq!(received.files.len(), 2);
    assert_eq!(received.sender_name.as_deref(), Some("Zoé"));
    assert!(received.private);
    let stranger = sender.describe(&sent.code, None).await;
    assert!(matches!(stranger, Err(Error::Server { status: 404, .. })));
    let into = tempfile::tempdir().expect("temp dir");
    let fetched = get::get(
        &owner,
        &sent.code,
        None,
        None,
        into.path(),
        &mut |_, _, _| {},
    )
    .await
    .expect("fetched");
    assert_eq!(fetched.files.len(), 2);

    publish(&owner, &sent.code).await;
    sender
        .describe(&sent.code, None)
        .await
        .expect("open to anyone");

    owner
        .update_request(&request.code, &Changes::default().set("closed", Some(true)))
        .await
        .expect("closed");
    let listed = requests::all_mine(&owner).await.expect("listed");
    let link = listed.first().expect("the request");
    assert_eq!(link.deposit_count, 1);
    assert_eq!(
        link.state(time::OffsetDateTime::now_utc()),
        requests::State::Closed
    );
    let late = send::send(
        &sender,
        Content::note("too late"),
        to(Some("lac d'été")),
        &mut |_, _, _| {},
    )
    .await;
    assert!(
        matches!(late, Err(Error::Server { status: 410, .. })),
        "{late:?}"
    );
    owner.delete_request(&request.code).await.expect("deleted");
}

#[tokio::test]
async fn a_request_takes_what_it_lists_and_says_what_arrived() {
    let server = server().await;
    let owner = alice(&server).await;
    let asked = Changes::default()
        .set("title", Some("Papers"))
        .set("items", Some(vec!["Passport", "Photo"]))
        .set("accepts", Some(vec!["png"]));
    let request = owner.create_request(&asked).await.expect("a request");

    let sender = Client::new(server.url.clone(), None).expect("a client");
    let seen = sender
        .describe_request(&request.code, None)
        .await
        .expect("described");
    assert_eq!(seen.items, ["Passport", "Photo"]);

    let dir = tempfile::tempdir().expect("temp dir");
    let page = picture(dir.path(), "page.png");
    let note = write(dir.path(), "note.txt", b"not a picture");
    assert!(requests::check_files(&seen, std::slice::from_ref(&page)).is_ok());
    assert!(requests::check_files(&seen, &[note]).is_err());

    send::send(
        &sender,
        Content::Files(vec![page]),
        Options {
            to: Some(Recipient {
                code: request.code.clone(),
                item: Some("Passport".to_owned()),
                ..Recipient::default()
            }),
            ..Options::default()
        },
        &mut |_, _, _| {},
    )
    .await
    .expect("sent");
    let received = shares::all_mine(&owner).await.expect("their shares");
    assert_eq!(received.len(), 1);
}

#[tokio::test]
async fn an_interrupted_encrypted_send_picks_up_where_it_stopped() {
    use std::sync::atomic::{AtomicU64, Ordering};

    let server = server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let state = tempfile::tempdir().expect("state dir");
    // Three parts at the server's default part size, so there is a middle to
    // stop in.
    let bytes = content(20 * 1024 * 1024, 9);
    let path = write(dir.path(), "big.bin", &bytes);
    let client = Client::new(server.url.clone(), None).expect("a client");
    let options = || Options {
        encrypt: true,
        resume: Some(state.path().to_owned()),
        ..Options::default()
    };

    // The first run, dropped once some of the file is on the server: what a
    // Ctrl-C or a dead connection leaves.
    let reached = AtomicU64::new(0);
    let mut report = |_: &str, done: u64, _: u64| reached.store(done, Ordering::SeqCst);
    let first = send::send(
        &client,
        Content::Files(vec![path.clone()]),
        options(),
        &mut report,
    );
    let watch = async {
        while reached.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        finished = first => panic!("the first run should have been cut off: {finished:?}"),
        () = watch => {}
    }
    assert!(send::will_resume(
        &client,
        std::slice::from_ref(&path),
        &options()
    ));

    // The second run starts past the beginning, and finishes.
    let mut started_at = None;
    let sent = send::send(
        &client,
        Content::Files(vec![path.clone()]),
        options(),
        &mut |_, done, _| {
            started_at.get_or_insert(done);
        },
    )
    .await
    .expect("the second run finishes");
    assert!(
        started_at.is_some_and(|offset| offset > 0),
        "it should have carried on, not started over: {started_at:?}"
    );
    assert_eq!(
        std::fs::read_dir(state.path()).expect("state dir").count(),
        0,
        "a finished send leaves no state behind"
    );

    // Sealed with the same key and nonce both times, so it opens whole.
    let out = tempfile::tempdir().expect("output dir");
    let fetched = fetch(address(&sent), None, out.path())
        .await
        .expect("fetched");
    let file = fetched.files.first().expect("a file");
    assert_eq!(std::fs::read(file).expect("read back"), bytes);
}

#[tokio::test]
async fn a_directory_goes_into_one_share_and_comes_back_as_it_was() {
    let server = server().await;
    let client = Client::new(server.url.clone(), None).expect("a client");
    for encrypt in [false, true] {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().join("photos");
        std::fs::create_dir_all(root.join("2024/summer")).expect("dirs");
        write(&root, "cover.jpg", &content(3000, 1));
        write(&root.join("2024"), "a.jpg", &content(5000, 2));
        write(&root.join("2024/summer"), "b.jpg", &content(7000, 3));
        write(&root, ".keep", b"");

        let sent = send::send(
            &client,
            Content::Files(vec![root.clone()]),
            Options {
                encrypt,
                ..Options::default()
            },
            &mut |_, _, _| {},
        )
        .await
        .expect("sent");
        // Only a sealed empty file has bytes to store.
        assert_eq!(sent.skipped_empty, usize::from(!encrypt));

        let out = tempfile::tempdir().expect("output dir");
        let fetched = fetch(address(&sent), None, out.path())
            .await
            .expect("fetched");
        let mut got: Vec<String> = fetched
            .files
            .iter()
            .map(|path| {
                path.strip_prefix(out.path())
                    .expect("inside the output")
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        got.sort();
        let mut want = vec![
            "photos/2024/a.jpg",
            "photos/2024/summer/b.jpg",
            "photos/cover.jpg",
        ];
        if encrypt {
            want.push("photos/.keep");
        }
        want.sort_unstable();
        assert_eq!(got, want, "encrypt: {encrypt}");
        assert_eq!(
            std::fs::read(out.path().join("photos/2024/summer/b.jpg")).expect("read"),
            content(7000, 3)
        );
    }
}

/// A JPEG with a location in its Exif: enough structure for the cleaner to
/// walk, and a marker to search for.
fn photo() -> Vec<u8> {
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\0\0\0\0\0".to_vec();
    exif.extend(b"GPS 25.03N 121.56E");
    let length = u16::try_from(exif.len() + 2).expect("a short segment");
    let mut image = vec![0xFF, 0xD8, 0xFF, 0xE1];
    image.extend(length.to_be_bytes());
    image.extend(exif);
    image.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
    image
}

#[tokio::test]
async fn a_photo_goes_without_its_location_unless_kept() {
    let server = server().await;
    let local = tempfile::tempdir().unwrap();
    let client = Client::new(server.url.clone(), None).unwrap();
    let original = photo();

    for (encrypt, keep_metadata) in [(false, false), (true, false), (false, true)] {
        let path = write(local.path(), "trip.jpg", &original);
        let sent = send::send(
            &client,
            Content::Files(vec![path]),
            Options {
                encrypt,
                keep_metadata,
                ..Options::default()
            },
            &mut |_, _, _| {},
        )
        .await
        .expect("send");

        let into = tempfile::tempdir().unwrap();
        fetch(address(&sent), None, into.path()).await.expect("get");
        let back = std::fs::read(into.path().join("trip.jpg")).unwrap();
        assert_eq!(back.len(), original.len(), "cleaned in place");
        assert_eq!(
            contains(&back, b"GPS"),
            keep_metadata,
            "encrypt {encrypt}, keep {keep_metadata}"
        );
    }
}

#[tokio::test]
async fn files_are_added_and_replaced_behind_the_same_link() {
    let server = server().await;
    let client = alice(&server).await;
    let local = tempfile::tempdir().unwrap();
    let plan = write(local.path(), "plan.txt", b"first");
    let options = Options {
        space: true,
        album: true,
        ..Options::default()
    };
    let sent = send::send(
        &client,
        Content::Files(vec![plan.clone()]),
        options,
        &mut |_, _, _| {},
    )
    .await
    .expect("send");
    let kept = client.own_share(&sent.code).await.expect("the share");
    assert_eq!(kept.expires_at, None);

    write(local.path(), "plan.txt", b"second");
    let photo = picture(local.path(), "lake.png");
    let done = send::add(
        &client,
        &sent.code,
        &[plan.clone(), photo],
        true,
        false,
        &mut |_, _, _| {},
    )
    .await
    .expect("add");
    assert_eq!((done.added, done.replaced), (1, 1));
    // Without asking for it, the same name is another file.
    let done = send::add(
        &client,
        &sent.code,
        std::slice::from_ref(&plan),
        false,
        false,
        &mut |_, _, _| {},
    )
    .await
    .expect("add");
    assert_eq!((done.added, done.replaced), (1, 0));

    let names: Vec<_> = client
        .own_share(&sent.code)
        .await
        .expect("the share")
        .files
        .into_iter()
        .filter_map(|file| file.filename)
        .collect();
    assert_eq!(names, ["plan.txt", "lake.png", "plan.txt"]);
    let first = reqwest::get(
        server
            .url
            .join(&format!("/s/{}/download?file=0", sent.code))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(first.bytes().await.unwrap().as_ref(), b"second");
}
