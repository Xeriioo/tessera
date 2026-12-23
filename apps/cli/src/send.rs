//! Sending files, or a note, and handing back the link.

use std::{
    io::Read as _,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use tessera_crypto::{CHUNK_LEN, HEADER_LEN, NONCE_LEN, Salt, Sealer, ShareKey};
use tokio::io::AsyncReadExt as _;

use crate::{
    Error, Result,
    client::{Changes, Client, Share, Upload},
    expiry::Expiry,
    link,
    names::{self, SealedDetails, SealedName},
    picture,
    resume::{Current, Fingerprint, Job, State, StoredSealing},
};

/// How many times one part is retried before the upload gives up.
const ATTEMPTS: u32 = 5;

/// What to send.
#[derive(Debug)]
pub enum Content {
    /// Files, each under its own name, in one share.
    Files(Vec<PathBuf>),
    /// A note.
    Note {
        /// What it says.
        body: Vec<u8>,
        /// A language for its highlighting on the share page, as the site
        /// names them: `rust`, `python`...
        language: Option<String>,
    },
    /// A link that the share sends its visitors on to. Never sealed: the
    /// instance has to read it to redirect.
    Link(String),
}

impl Content {
    /// A note in no particular language.
    #[must_use]
    pub fn note(body: impl Into<Vec<u8>>) -> Self {
        Self::Note {
            body: body.into(),
            language: None,
        }
    }
}

/// A request link to send to, instead of making a share of one's own.
#[derive(Debug, Clone, Default)]
pub struct Recipient {
    /// The request's code.
    pub code: String,
    /// Its password, when it has one.
    pub password: Option<String>,
    /// The name to send under, for whoever asked.
    pub sender: Option<String>,
    /// Which of the things it expects this is.
    pub item: Option<String>,
}

/// How the share should be made.
#[expect(
    clippy::struct_excessive_bools,
    reason = "one per flag of the command, and any of them goes with any other"
)]
#[derive(Debug, Default)]
pub struct Options {
    /// Seal the content before it leaves this machine.
    pub encrypt: bool,
    /// A password: the share's, or with `encrypt`, the one its key comes from.
    pub password: Option<String>,
    /// Its name on the share page. Sealed with the rest when it is sealed.
    pub title: Option<String>,
    /// A message shown with it.
    pub message: Option<String>,
    /// A readable name for its link, instead of its code. Needs a password.
    pub alias: Option<String>,
    /// How long it should last.
    pub expires: Option<Expiry>,
    /// How many times it may be retrieved.
    pub max_uses: Option<u32>,
    /// Keep it: no end date, and files added and replaced behind its link.
    pub space: bool,
    /// Let whoever has the link add files.
    pub album: bool,
    /// Who asked for it. What they receive is theirs, so none of the settings
    /// above go with it.
    pub to: Option<Recipient>,
    /// Where to record how far a send of files has got, so running it again
    /// after an interruption carries on. `None` keeps nothing.
    pub resume: Option<PathBuf>,
    /// Paths under a directory being sent to leave out of it.
    pub leave_out: Vec<PathBuf>,
    /// Skip decoding images and uploading thumbnails for the share page.
    pub skip_previews: bool,
    /// Send photos with their metadata (where they were taken, the camera, the
    /// time) instead of removing it first.
    pub keep_metadata: bool,
}

impl Options {
    /// What cannot go together, said before anything is sent.
    ///
    /// # Errors
    ///
    /// When the options contradict each other or `content`.
    pub fn check(&self, content: &Content) -> Result<()> {
        let refuse = |reason: &str| Err(Error::Usage(reason.to_owned()));
        if self.to.is_some() {
            if self.encrypt {
                return refuse(
                    "a request link takes files the instance can read; send without encryption",
                );
            }
            if self.password.is_some()
                || self.title.is_some()
                || self.message.is_some()
                || self.alias.is_some()
                || self.expires.is_some()
                || self.max_uses.is_some()
            {
                return refuse(
                    "what you send to a request belongs to whoever asked, so its title, \
                     message, name, password and limits are theirs to set",
                );
            }
            if matches!(content, Content::Link(_)) {
                return refuse("a request link takes files or a note, not a link");
            }
        }
        if self.encrypt && matches!(content, Content::Link(_)) {
            return refuse(
                "a link cannot be encrypted: the instance has to read it to send visitors on",
            );
        }
        if self.encrypt && self.message.is_some() {
            return refuse(
                "a message is kept where the instance can read it, so it cannot go with an \
                 encrypted share",
            );
        }
        if (self.space || self.album) && !matches!(content, Content::Files(_)) {
            return refuse("only a share of files can be kept as a space or opened to others");
        }
        if self.space && (self.expires.is_some() || self.max_uses.is_some()) {
            return refuse("a space has no end date and no limit; leave them out");
        }
        if self.album && self.encrypt {
            return refuse(
                "others cannot add files to an encrypted share: they would need to seal them",
            );
        }
        if self.alias.is_some() && self.password.is_none() {
            return refuse(
                "a readable link is easy to guess, so it needs a password in front of it",
            );
        }
        Ok(())
    }
}

/// What a finished send gives back.
#[derive(Debug)]
pub struct Sent {
    /// The link to hand out: with its key after `#` when the key lives there.
    /// `None` for what went to a request, which only whoever asked can open.
    pub link: Option<String>,
    /// The retrieval code alone.
    pub code: String,
    /// Empty files found inside a directory and left out, since a share cannot
    /// hold an empty file unless it is sealed.
    pub skipped_empty: usize,
}

/// One file to send, and the name it goes under.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Where it is on this machine.
    pub path: PathBuf,
    /// Its name in the share: the file's own name, or for a file found inside
    /// a directory, the directory's name and the path below it, `/`-separated,
    /// the way the web page names a folder's files.
    pub name: String,
}

/// The files `paths` names: each file as it is, and each directory as every
/// file under it but those in `leave_out` or under them, in name order.
///
/// Symbolic links to directories are not followed, so a link back up the tree
/// cannot make the walk endless. With `skip_empty`, empty files found inside a
/// directory are left out and counted; an empty file named on its own is still
/// an error later, since that one was asked for.
///
/// # Errors
///
/// When a path cannot be read, or a directory holds nothing to send.
pub fn expand(
    paths: &[PathBuf],
    leave_out: &[PathBuf],
    skip_empty: bool,
) -> Result<(Vec<Entry>, usize)> {
    let mut entries = Vec::new();
    let mut skipped = 0;
    for path in paths {
        if !std::fs::metadata(path)?.is_dir() {
            entries.push(Entry {
                path: path.clone(),
                name: file_name(path),
            });
            continue;
        }
        let root = file_name(&std::fs::canonicalize(path)?);
        let mut found = Vec::new();
        walk(path, &root, leave_out, &mut found)?;
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let before = found.len();
        if skip_empty {
            found.retain(|entry| std::fs::metadata(&entry.path).is_ok_and(|meta| meta.len() > 0));
        }
        skipped += before - found.len();
        if found.is_empty() {
            return Err(Error::Usage(format!(
                "`{}` has no files to send",
                path.display()
            )));
        }
        entries.extend(found);
    }
    Ok((entries, skipped))
}

fn walk(dir: &Path, prefix: &str, leave_out: &[PathBuf], into: &mut Vec<Entry>) -> Result<()> {
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if leave_out.contains(&path) {
            continue;
        }
        let name = format!("{prefix}/{}", item.file_name().to_string_lossy());
        let kind = item.file_type()?;
        if kind.is_dir() {
            walk(&path, &name, leave_out, into)?;
        } else if kind.is_file() || (kind.is_symlink() && std::fs::metadata(&path)?.is_file()) {
            into.push(Entry { path, name });
        }
    }
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || "file".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// How far a transfer has got: a name, bytes done, bytes in all.
pub type Progress<'a> = &'a mut dyn FnMut(&str, u64, u64);

/// How a share is sealed, with what the sealing needs.
enum Sealing {
    Plain,
    Link(ShareKey),
    Password { key: ShareKey, salt: String },
}

impl Sealing {
    fn stored(&self) -> StoredSealing {
        match self {
            Self::Plain => StoredSealing::Plain,
            Self::Link(key) => StoredSealing::link(key),
            Self::Password { key, salt } => StoredSealing::password(key, salt),
        }
    }

    fn restore(stored: &StoredSealing) -> Result<Self> {
        Ok(match stored {
            StoredSealing::Plain => Self::Plain,
            StoredSealing::Link { key } => Self::Link(ShareKey::parse(key)?),
            StoredSealing::Password { key, salt } => Self::Password {
                key: ShareKey::parse(key)?,
                salt: salt.clone(),
            },
        })
    }

    const fn key(&self) -> Option<&ShareKey> {
        match self {
            Self::Plain => None,
            Self::Link(key) | Self::Password { key, .. } => Some(key),
        }
    }

    /// What a request making the share says about sealing.
    fn query(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Plain => Vec::new(),
            Self::Link(_) => vec![("encryption", "link".to_owned())],
            Self::Password { salt, .. } => vec![
                ("encryption", "password".to_owned()),
                ("key_salt", salt.clone()),
            ],
        }
    }
}

/// Makes a share of `content` and returns its link.
///
/// # Errors
///
/// When a file cannot be read, the server refuses, or the network fails more
/// often than a retry covers.
pub async fn send(
    client: &Client,
    content: Content,
    mut options: Options,
    progress: Progress<'_>,
) -> Result<Sent> {
    // As the server keeps it, so the link printed is the one it hands out.
    options.alias = options.alias.map(|alias| alias.trim().to_lowercase());
    options.check(&content)?;
    if let Some(alias) = &options.alias {
        // Asked first: the name is set once everything has been sent, which is
        // late to hear that it is taken. Losing a race for it is still said then.
        match client.describe(alias, None).await {
            Ok(_) => {
                return Err(Error::Usage(format!(
                    "`{alias}` is already the name of another share"
                )));
            }
            Err(Error::Server { status: 404, .. }) => {}
            Err(error) => return Err(error),
        }
    }
    let mut skipped_empty = 0;
    let mut language = None;
    let (share, sealing, job) = match content {
        Content::Note {
            body,
            language: written_in,
        } => {
            let sealing = sealing(&options).await?;
            let share = if let Some(to) = &options.to {
                send_to_request(client, to, body).await?
            } else {
                language = written_in;
                send_note(client, &sealing, body, language.as_ref()).await?
            };
            (share, sealing, None)
        }
        Content::Link(target) => {
            let query = [("kind", "link".to_owned())];
            let share = client
                .create_note(&query, None, target.into_bytes())
                .await?;
            (share, Sealing::Plain, None)
        }
        Content::Files(paths) => {
            let (entries, skipped) = expand(&paths, &options.leave_out, !options.encrypt)?;
            skipped_empty = skipped;
            send_files(client, &options, &entries, progress).await?
        }
    };

    let settings = settings(&sealing, &options, language)?;
    if !settings.is_empty() {
        client
            .update_share(&share.code, share.management_token.as_deref(), &settings)
            .await?;
    }

    if let Some(job) = job {
        job.remove();
    }
    let key = match &sealing {
        Sealing::Link(key) => Some(key),
        Sealing::Password { .. } | Sealing::Plain => None,
    };
    let address = options.alias.as_deref().unwrap_or(&share.code);
    let link = options
        .to
        .is_none()
        .then(|| link::to_share(client.server(), address, key));
    Ok(Sent {
        link,
        code: share.code,
        skipped_empty,
    })
}

/// What is left to say about a share once its content is in.
fn settings(sealing: &Sealing, options: &Options, language: Option<String>) -> Result<Changes> {
    // The password a server checks: the one typed, or for a key that came from
    // it, the token derived from the key.
    let password = match sealing {
        Sealing::Password { key, .. } => Some(key.access_token()),
        Sealing::Link(_) | Sealing::Plain => options.password.clone(),
    };
    let mut changes = Changes::default().password(password);
    if let Some(key) = sealing.key() {
        let details = SealedDetails {
            title: options.title.clone(),
            language,
        };
        if details != SealedDetails::default() {
            changes = changes.set("sealed_details", Some(names::seal(key, &details)?));
        }
    } else if let Some(title) = &options.title {
        changes = changes.set("title", Some(title.clone()));
    }
    if let Some(message) = &options.message {
        changes = changes.set("message", Some(message.clone()));
    }
    if let Some(alias) = &options.alias {
        changes = changes.set("alias", Some(alias.clone()));
    }
    if let Some(expiry) = options.expires {
        changes = changes.expiry(expiry);
    }
    if let Some(uses) = options.max_uses {
        changes = changes.set("max_uses", Some(uses));
    }
    if options.space {
        changes = changes.set("space", Some(true));
    }
    if options.album {
        changes = changes.set("contributions", Some(true));
    }
    Ok(changes)
}

/// A note for a request, which only takes files: it goes as one.
async fn send_to_request(client: &Client, to: &Recipient, body: Vec<u8>) -> Result<Share> {
    let mut query = to.query();
    query.push(("filename", "note.txt".to_owned()));
    if let Some(item) = &to.item {
        query.push(("item", item.clone()));
    }
    client
        .create_note(&query, to.password.as_deref(), body)
        .await
}

impl Recipient {
    /// What a request making a deposit says about where it goes.
    fn query(&self) -> Vec<(&'static str, String)> {
        let mut query = vec![("request", self.code.clone())];
        if let Some(sender) = &self.sender {
            query.push(("sender_name", sender.clone()));
        }
        query
    }
}

async fn sealing(options: &Options) -> Result<Sealing> {
    if !options.encrypt {
        return Ok(Sealing::Plain);
    }
    let Some(password) = options.password.clone() else {
        return Ok(Sealing::Link(ShareKey::from_random(names::random()?)));
    };
    if password.chars().count() < tessera_crypto::MIN_PASSWORD_CHARS {
        return Err(Error::Usage(format!(
            "a password the key comes from must be at least {} characters: anyone holding the \
             stored share can guess at it offline",
            tessera_crypto::MIN_PASSWORD_CHARS
        )));
    }
    let salt = Salt::from_random(names::random()?);
    // Slow by design (Argon2id), so off the thread that drives the network.
    let key = tokio::task::spawn_blocking(move || ShareKey::from_password(&password, &salt))
        .await
        .map_err(|error| Error::Io(std::io::Error::other(error)))??;
    Ok(Sealing::Password {
        key,
        salt: salt.encode(),
    })
}

async fn send_note(
    client: &Client,
    sealing: &Sealing,
    body: Vec<u8>,
    language: Option<&String>,
) -> Result<Share> {
    let mut query = sealing.query();
    let body = if let Some(key) = sealing.key() {
        tessera_crypto::seal(key, names::random()?, &body)
    } else {
        // Sealed, it goes with the title instead.
        query.extend(language.map(|language| ("language", language.clone())));
        body
    };
    client.create_note(&query, None, body).await
}

/// Whether sending `paths` now would carry on an earlier, interrupted send
/// rather than start a new one.
#[must_use]
pub fn will_resume(client: &Client, paths: &[PathBuf], options: &Options) -> bool {
    let Some(dir) = options.resume.as_deref() else {
        return false;
    };
    let Ok((entries, _)) = expand(paths, &options.leave_out, !options.encrypt) else {
        return false;
    };
    let paths: Vec<PathBuf> = entries.into_iter().map(|entry| entry.path).collect();
    let paths = paths.as_slice();
    let Ok(fingerprints) = fingerprints(paths) else {
        return false;
    };
    Job::for_send(
        dir,
        client.server(),
        paths,
        options.encrypt,
        options.password.is_some(),
        options.to.as_ref().map(|to| to.code.as_str()),
    )
    .ok()
    .and_then(|job| job.load())
    .is_some_and(|state| state.fingerprints == fingerprints)
}

/// Each file as it is now, refusing anything that cannot be sent.
fn fingerprints(paths: &[PathBuf]) -> Result<Vec<Fingerprint>> {
    paths
        .iter()
        .map(|path| {
            let metadata = std::fs::metadata(path)?;
            if !metadata.is_file() {
                return Err(Error::Usage(format!(
                    "`{}` is not a file; send the files inside it, or an archive of it",
                    path.display()
                )));
            }
            Ok(Fingerprint::of(&metadata))
        })
        .collect()
}

/// Refuses to carry on an encrypted send under a different password than the
/// one it started with: the part already sent is sealed with the first, and
/// the link would open with neither.
async fn same_password(sealing: &Sealing, options: &Options) -> Result<()> {
    let (Sealing::Password { key, salt }, Some(password)) = (sealing, options.password.clone())
    else {
        return Ok(());
    };
    let salt = Salt::parse(salt)?;
    let again = tokio::task::spawn_blocking(move || ShareKey::from_password(&password, &salt))
        .await
        .map_err(|error| Error::Io(std::io::Error::other(error)))??;
    if again.encode() == key.encode() {
        Ok(())
    } else {
        Err(Error::Usage(
            "that is not the password the interrupted send of these files started with".to_owned(),
        ))
    }
}

async fn send_files(
    client: &Client,
    options: &Options,
    entries: &[Entry],
    progress: Progress<'_>,
) -> Result<(Share, Sealing, Option<Job>)> {
    if entries.is_empty() {
        return Err(Error::Usage("nothing to send".to_owned()));
    }
    let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
    let paths = paths.as_slice();
    let fingerprints = fingerprints(paths)?;
    let job = options
        .resume
        .as_deref()
        .map(|dir| {
            Job::for_send(
                dir,
                client.server(),
                paths,
                options.encrypt,
                options.password.is_some(),
                options.to.as_ref().map(|to| to.code.as_str()),
            )
        })
        .transpose()?;
    let earlier = job
        .as_ref()
        .and_then(Job::load)
        .filter(|state| state.fingerprints == fingerprints);
    let (sealing, mut state) = if let Some(state) = earlier {
        let sealing = Sealing::restore(&state.sealing)?;
        same_password(&sealing, options).await?;
        (sealing, state)
    } else {
        let sealing = sealing(options).await?;
        let state = State::new(fingerprints.clone(), sealing.stored());
        (sealing, state)
    };

    for (index, (entry, fingerprint)) in entries.iter().zip(&fingerprints).enumerate() {
        if index < state.done {
            continue;
        }
        // One file at a time, so a folder of photos is never all in memory.
        let source = if options.keep_metadata {
            Source::File
        } else {
            cleaned(entry, fingerprint)?
        };
        let share = upload_file(
            client,
            &sealing,
            options.to.as_ref(),
            entry,
            &source,
            fingerprint,
            &mut state,
            job.as_ref(),
            progress,
        )
        .await?;
        let share = state.share.get_or_insert(share);
        // One file alone is shown whole on its page; it is a list of them that
        // needs small pictures.
        if !options.skip_previews && sealing.key().is_none() && entries.len() > 1 {
            let management = management(client, share, options.to.is_some());
            let position = index.to_string();
            send_thumbnail(client, &share.code, &position, management, &entry.path).await;
        }
        state.done = index + 1;
        state.current = None;
        if let Some(job) = &job {
            job.save(&state)?;
        }
    }
    let share = state
        .share
        .ok_or_else(|| Error::Protocol("every file was sent and no share came of it".to_owned()))?;
    Ok((share, sealing, job))
}

/// What [`add`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// How many files are new.
    pub added: usize,
    /// How many took the place of one with the same name.
    pub replaced: usize,
    /// Empty files found inside a directory and left out.
    pub skipped_empty: usize,
}

/// Adds the files `paths` names to one of the account's shares, behind the link
/// it already has. With `replace`, a file takes the place of the one in the
/// share with the same name.
///
/// # Errors
///
/// When the share is not one that takes them, a file cannot be read, or the
/// server refuses.
pub async fn add(
    client: &Client,
    code: &str,
    paths: &[PathBuf],
    replace: bool,
    keep_metadata: bool,
    progress: Progress<'_>,
) -> Result<Added> {
    let share = client.own_share(code).await?;
    if share.encryption.is_some() {
        return Err(Error::Usage(
            "this share is encrypted, and its files were sealed together; send a new one"
                .to_owned(),
        ));
    }
    let (entries, skipped_empty) = expand(paths, &[], true)?;
    let mut done = Added {
        skipped_empty,
        ..Added::default()
    };
    for entry in &entries {
        let fingerprint = fingerprints(std::slice::from_ref(&entry.path))?.remove(0);
        if fingerprint.len == 0 {
            return Err(Error::Usage(format!(
                "`{}` is empty; there is nothing to send",
                entry.name
            )));
        }
        let source = if keep_metadata {
            Source::File
        } else {
            cleaned(entry, &fingerprint)?
        };
        let length = source.len().unwrap_or(fingerprint.len);
        let old = share
            .files
            .iter()
            .find(|file| replace && file.filename.as_ref() == Some(&entry.name))
            .and_then(|file| file.id.clone());
        let mut query = vec![("code", code.to_owned()), ("filename", entry.name.clone())];
        if let Some(old) = &old {
            query.push(("replaces", old.clone()));
        }
        let current = Current {
            upload: client.open_upload(&query, length, None, None).await?,
            nonce: names::random()?,
        };
        let sent = send_parts(
            client,
            &Sealing::Plain,
            &entry.path,
            &source,
            &fingerprint,
            &entry.name,
            length,
            &current,
            0,
            progress,
        )
        .await?;
        if let Some(file) = &sent.added {
            send_thumbnail(client, code, file, None, &entry.path).await;
        }
        if old.is_some() {
            done.replaced += 1;
        } else {
            done.added += 1;
        }
    }
    Ok(done)
}

/// What to show for the right to add to `share`. Signed in, the account already
/// says whose it is, unless it went to a request and is someone else's.
fn management<'a>(client: &Client, share: &'a Share, deposit: bool) -> Option<&'a str> {
    share
        .management_token
        .as_deref()
        .filter(|_| deposit || !client.signed_in())
}

/// Gives `file`, an id or a position, a small picture to show, when it is one. The
/// share is whole without it, so nothing here stops the send.
async fn send_thumbnail(
    client: &Client,
    code: &str,
    file: &str,
    management: Option<&str>,
    path: &Path,
) {
    if !path.to_str().is_some_and(picture::is_picture) {
        return;
    }
    let path = path.to_owned();
    // Decoding a photo takes a while, so off the thread that drives the network.
    let made = tokio::task::spawn_blocking(move || picture::thumbnail(&path)).await;
    if let Ok(Some(thumbnail)) = made {
        client
            .put_preview(code, file, management, thumbnail)
            .await
            .ok();
    }
}

/// Sends one file: into a new share, or into the one `state` already has.
/// Carries on the upload `state` records as in flight, when there is one.
#[expect(
    clippy::too_many_arguments,
    reason = "one file's worth of context, each piece used once"
)]
async fn upload_file(
    client: &Client,
    sealing: &Sealing,
    to: Option<&Recipient>,
    entry: &Entry,
    source: &Source,
    fingerprint: &Fingerprint,
    state: &mut State,
    job: Option<&Job>,
    progress: Progress<'_>,
) -> Result<Share> {
    let path = entry.path.as_path();
    let name = entry.name.clone();
    let length = source.len().unwrap_or(fingerprint.len);
    let declared = match sealing.key() {
        Some(_) => tessera_crypto::sealed_len(length)
            .ok_or_else(|| Error::Usage(format!("`{name}` is too large to seal")))?,
        None if length == 0 => {
            return Err(Error::Usage(format!(
                "`{name}` is empty; there is nothing to send"
            )));
        }
        None => length,
    };

    // An upload the server still has picks up at what it holds. One it has
    // dropped, past its time to live, is started again.
    if let Some(current) = state.current.clone() {
        match client.upload_offset(&current.upload).await {
            Ok(offset) => {
                return send_parts(
                    client,
                    sealing,
                    path,
                    source,
                    fingerprint,
                    &name,
                    declared,
                    &current,
                    offset,
                    progress,
                )
                .await;
            }
            Err(Error::Server {
                status: 404 | 410, ..
            }) => state.current = None,
            Err(error) => return Err(error),
        }
    }

    let mut query = match sealing.key() {
        Some(key) => vec![(
            "sealed_name",
            names::seal(
                key,
                &SealedName {
                    name: name.clone(),
                    media_type: None,
                },
            )?,
        )],
        None => vec![("filename", name.clone())],
    };
    let into = state.share.as_ref();
    if let Some(item) = to.and_then(|to| to.item.clone()) {
        query.push(("item", item));
    }
    match (into, to) {
        (Some(share), _) => query.push(("code", share.code.clone())),
        (None, Some(to)) => query.extend(to.query()),
        (None, None) => query.extend(sealing.query()),
    }
    let management = into.and_then(|share| management(client, share, to.is_some()));
    // Only the first file goes through the request; the rest join its share.
    let password = to
        .filter(|_| into.is_none())
        .and_then(|to| to.password.as_deref());
    let upload = client
        .open_upload(&query, declared, management, password)
        .await?;
    let current = Current {
        upload,
        nonce: names::random()?,
    };
    state.current = Some(current.clone());
    if let Some(job) = job {
        job.save(state)?;
    }
    send_parts(
        client,
        sealing,
        path,
        source,
        fingerprint,
        &name,
        declared,
        &current,
        0,
        progress,
    )
    .await
}

/// How often a part under way says how far it has got.
const BETWEEN_REPORTS: Duration = Duration::from_millis(50);

/// Sends the parts of an upload from `offset` on, retrying what the network
/// drops, until the server says the file is whole.
#[expect(
    clippy::too_many_arguments,
    reason = "one upload's worth of context, each piece used once"
)]
async fn send_parts(
    client: &Client,
    sealing: &Sealing,
    path: &Path,
    source: &Source,
    fingerprint: &Fingerprint,
    name: &str,
    declared: u64,
    current: &Current,
    mut offset: u64,
    progress: Progress<'_>,
) -> Result<Share> {
    let Current { upload, nonce } = current;
    let nonce = *nonce;
    let part = usize::try_from(upload.part_size).unwrap_or(usize::MAX);
    let mut outgoing = Outgoing::open(path, source, sealing.key(), nonce, fingerprint).await?;
    outgoing.skip(offset).await?;
    progress(name, offset, declared);
    let mut attempt = 0;
    loop {
        let bytes = outgoing.take(part).await?;
        let sent = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let passed = Arc::new(AtomicU64::new(0));
        let sending = client.send_part(upload, offset, bytes, &passed);
        tokio::pin!(sending);
        // A part takes a while on a slow line, so how far it has got is told
        // as it goes and not only once it has arrived.
        let answer = loop {
            tokio::select! {
                answer = &mut sending => break answer,
                () = tokio::time::sleep(BETWEEN_REPORTS) => {
                    progress(name, offset + passed.load(Ordering::Relaxed), declared);
                }
            }
        };
        match answer {
            Ok(Some(share)) => {
                progress(name, declared, declared);
                return Ok(share);
            }
            Ok(None) => {
                offset += sent;
                attempt = 0;
                progress(name, offset, declared);
            }
            Err(error) if attempt + 1 < ATTEMPTS && worth_retrying(&error) => {
                attempt += 1;
                tokio::time::sleep(Duration::from_secs(u64::from(attempt))).await;
                offset = resume_at(client, upload).await?;
                // Sealed again from the start: the same key, nonce and content
                // give the same bytes, so what the server already has lines up.
                outgoing = Outgoing::open(path, source, sealing.key(), nonce, fingerprint).await?;
                outgoing.skip(offset).await?;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn resume_at(client: &Client, upload: &Upload) -> Result<u64> {
    client.upload_offset(upload).await
}

const fn worth_retrying(error: &Error) -> bool {
    match error {
        Error::Http(_) => true,
        // 409 is an offset that no longer matches, which asking again settles.
        Error::Server { status, .. } => *status >= 500 || *status == 409,
        _ => false,
    }
}

/// Where a file's bytes come from.
#[derive(Debug)]
enum Source {
    /// The file itself, read as it is sent.
    File,
    /// The file without its metadata, read once and held in memory.
    Cleaned(Arc<[u8]>),
}

impl Source {
    /// How many bytes it holds, when that is not the file's own length.
    fn len(&self) -> Option<u64> {
        match self {
            Self::File => None,
            Self::Cleaned(bytes) => u64::try_from(bytes.len()).ok(),
        }
    }
}

/// What to send of a file: the file, or a photo without its metadata.
///
/// Only photos are read whole, and only when they have something to remove.
///
/// # Errors
///
/// When the file cannot be read, has changed since it was listed, or looks
/// like a photo whose metadata cannot be found reliably. That one is refused
/// instead of sent as it is: the person sending it was told it would be
/// cleaned.
fn cleaned(entry: &Entry, expected: &Fingerprint) -> Result<Source> {
    let mut file = std::fs::File::open(&entry.path)?;
    let mut head = [0; 12];
    let read = file.read(&mut head)?;
    if !tessera_metadata::handles(head.get(..read).unwrap_or_default()) {
        return Ok(Source::File);
    }
    let image = std::fs::read(&entry.path)?;
    if Fingerprint::of(&std::fs::metadata(&entry.path)?) != *expected {
        return Err(Error::Usage(format!(
            "`{}` changed while it was being sent",
            entry.path.display()
        )));
    }
    match tessera_metadata::strip(&image) {
        Ok(Some(clean)) => Ok(Source::Cleaned(clean.into())),
        Ok(None) => Ok(Source::File),
        Err(error) => Err(Error::Usage(format!(
            "`{}`: {error}, so its metadata could not be removed. Send it with --keep-metadata \
             to send it as it is",
            entry.name
        ))),
    }
}

/// Bytes as they are read: from the file, or from memory.
enum Reader {
    File(tokio::fs::File),
    Memory(std::io::Cursor<Arc<[u8]>>),
}

impl Reader {
    async fn read_exact(&mut self, into: &mut [u8]) -> Result<()> {
        match self {
            Self::File(file) => {
                file.read_exact(into).await?;
            }
            Self::Memory(cursor) => std::io::Read::read_exact(cursor, into)?,
        }
        Ok(())
    }
}

/// A file as the bytes an upload sends: sealed, or as it is.
struct Outgoing {
    file: Reader,
    remaining: u64,
    sealer: Option<Sealer>,
    header: Option<[u8; HEADER_LEN]>,
    finished: bool,
    ready: Vec<u8>,
    cursor: usize,
}

impl Outgoing {
    async fn open(
        path: &Path,
        source: &Source,
        key: Option<&ShareKey>,
        nonce: [u8; NONCE_LEN],
        expected: &Fingerprint,
    ) -> Result<Self> {
        let (file, remaining) = match source {
            // Checked against the file when it was read.
            Source::Cleaned(bytes) => (
                Reader::Memory(std::io::Cursor::new(Arc::clone(bytes))),
                source.len().unwrap_or_default(),
            ),
            Source::File => {
                let file = tokio::fs::File::open(path).await?;
                if Fingerprint::of(&file.metadata().await?) != *expected {
                    return Err(Error::Usage(format!(
                        "`{}` changed while it was being sent",
                        path.display()
                    )));
                }
                (Reader::File(file), expected.len)
            }
        };
        let (sealer, header) = match key {
            Some(key) => {
                let (sealer, header) = Sealer::new(key, nonce);
                (Some(sealer), Some(header))
            }
            None => (None, None),
        };
        Ok(Self {
            file,
            remaining,
            sealer,
            header,
            finished: false,
            ready: Vec::new(),
            cursor: 0,
        })
    }

    /// Up to `want` bytes; fewer only at the end.
    async fn take(&mut self, want: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(want.min(64 * CHUNK_LEN));
        while out.len() < want {
            if let Some(ready) = self
                .ready
                .get(self.cursor..)
                .filter(|rest| !rest.is_empty())
            {
                let used = ready.len().min(want - out.len());
                out.extend_from_slice(ready.get(..used).unwrap_or_default());
                self.cursor += used;
                continue;
            }
            if !self.refill().await? {
                break;
            }
        }
        Ok(out)
    }

    async fn skip(&mut self, mut count: u64) -> Result<()> {
        while count > 0 {
            let step = usize::try_from(count.min(1 << 20)).unwrap_or(1 << 20);
            let taken = self.take(step).await?;
            if taken.is_empty() {
                return Err(Error::Protocol(
                    "the server has more of this file than there is".to_owned(),
                ));
            }
            count -= u64::try_from(taken.len()).unwrap_or(count);
        }
        Ok(())
    }

    /// Reads and, when sealing, seals the next piece. `false` at the end.
    async fn refill(&mut self) -> Result<bool> {
        self.cursor = 0;
        if let Some(header) = self.header.take() {
            self.ready = header.to_vec();
            return Ok(true);
        }
        if self.finished {
            return Ok(false);
        }
        let len = usize::try_from(self.remaining.min(u64::try_from(CHUNK_LEN).unwrap_or(0)))
            .unwrap_or(CHUNK_LEN);
        let mut plain = vec![0; len];
        self.file.read_exact(&mut plain).await?;
        self.remaining -= u64::try_from(len).unwrap_or(0);
        let last = self.remaining == 0;
        self.ready = match &mut self.sealer {
            Some(sealer) => sealer.seal(&plain, last)?,
            None => plain,
        };
        self.finished = last;
        Ok(!self.ready.is_empty() || self.sealer.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_name_without_what_is_left_out() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let photos = dir.path().join("photos");
        std::fs::create_dir_all(photos.join("raw")).expect("folders");
        for name in ["a.jpg", "b.jpg", "raw/c.dng"] {
            std::fs::write(photos.join(name), "x").expect("a file");
        }
        let leave_out = [photos.join("b.jpg"), photos.join("raw")];
        let (entries, _) = expand(std::slice::from_ref(&photos), &leave_out, true).expect("files");
        let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["photos/a.jpg"]);
    }
}
