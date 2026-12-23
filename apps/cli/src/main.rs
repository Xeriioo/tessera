//! The `tess` command.

use std::{
    io::{IsTerminal as _, Read as _, Write as _},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand};
use tessera_cli::{
    Error, Result,
    client::{Asked, Changes, Client},
    config,
    expiry::{self, Expiry},
    get, highlight, language, link, login, output, requests,
    send::{self, Content, Options, Recipient},
    shares,
    style::{self, DIM, ERROR, LINK, OK, SPINNER, STRONG},
    ui,
};
use url::Url;

/// Send and fetch Tessera shares.
#[derive(Debug, Parser)]
#[command(
    name = "tess",
    version = tessera_cli::VERSION,
    about,
    after_help = "Run tess on its own, on a terminal, to pick files in a full-screen view."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

/// The instance to act on, and as whom.
#[derive(Debug, Args)]
struct Instance {
    /// The instance. Defaults to the one `tess login` saved.
    #[arg(long, env = "TESSERA_SERVER", value_parser = link::instance)]
    server: Option<Url>,
    /// An API token. Defaults to the one `tess login` saved, for that
    /// instance.
    #[arg(long, env = "TESSERA_TOKEN", hide_env_values = true)]
    token: Option<String>,
}

/// What to do with a link once it is made.
#[derive(Debug, Args)]
struct HandOn {
    /// Also draw the link as a QR code, for a phone to scan.
    #[arg(long)]
    qr: bool,
    /// Also put the link on the clipboard. Over SSH, the clipboard of the
    /// machine the terminal runs on, if the terminal allows it.
    #[arg(long)]
    copy: bool,
    /// Also mail the link to this address, once per person. You see on the
    /// site who opened it.
    #[arg(long, value_name = "ADDRESS")]
    mail: Vec<String>,
}

#[expect(clippy::struct_excessive_bools, reason = "one per flag of the command")]
#[derive(Debug, Args)]
struct SendArgs {
    /// The files to put in one share; a directory sends every file under
    /// it, keeping their paths. `-` reads a note from standard input.
    paths: Vec<PathBuf>,
    #[command(flatten)]
    instance: Instance,
    /// Share an address instead of files: the link sends its visitors there.
    #[arg(long, value_name = "URL", conflicts_with_all = ["paths", "to", "encrypt", "keep_metadata"])]
    link: Option<Url>,
    /// Send to a request link, for whoever asked, instead of making a share.
    #[arg(
        long,
        value_name = "LINK",
        conflicts_with_all = [
            "encrypt", "password", "title", "message", "name", "expires", "max_uses", "qr", "copy",
            "mail",
        ]
    )]
    to: Option<String>,
    /// The name to send under, for whoever asked.
    #[arg(long, value_name = "NAME", requires = "to")]
    from: Option<String>,
    /// Which of the things a request expects this is, by name: `Passport`.
    #[arg(long = "as", value_name = "ITEM", requires = "to")]
    item: Option<String>,
    /// What to call the share on its page.
    #[arg(long)]
    title: Option<String>,
    /// A message to show with it.
    #[arg(long, conflicts_with = "encrypt")]
    message: Option<String>,
    /// A readable name for the link, like `lake-photos`, instead of a code.
    /// Easy to guess, so it needs --password.
    #[arg(long, requires = "password")]
    name: Option<String>,
    /// The language of a note, when it is not recognised by itself: `rust`,
    /// `py`... With one text file, sends it as a note in that language.
    #[arg(long, value_parser = known_language)]
    language: Option<String>,
    /// Seal the content on this machine. The server never sees the key:
    /// it is the part of the link after `#`, or with --password, the
    /// password itself.
    #[arg(long)]
    encrypt: bool,
    // Help text as an attribute, not a doc comment: the variable's name is
    // what a person needs to read, and doc lints want it in backticks.
    #[arg(long, help = "Ask for a password, or read it from TESSERA_PASSWORD")]
    password: bool,
    /// How long the share lasts: `30m`, `24h`, `7d`, or `never`.
    #[arg(long, value_name = "TIME", value_parser = expiry::parse)]
    expires: Option<Expiry>,
    /// How many times it may be retrieved.
    #[arg(long, value_name = "N")]
    max_uses: Option<u32>,
    /// Keep it as a space: no end date, and one link behind which `tess add`
    /// adds and replaces files. Needs an account.
    #[arg(long, conflicts_with_all = ["to", "expires", "max_uses"])]
    space: bool,
    /// Let whoever has the link add files too. Needs an account.
    #[arg(long, conflicts_with_all = ["to", "encrypt"])]
    album: bool,
    #[command(flatten)]
    hand_on: HandOn,
    /// Send photos with their metadata, where they were taken among it.
    /// Unless the instance says otherwise, JPEG, PNG and WebP photos are
    /// sent without it.
    #[arg(long)]
    keep_metadata: bool,
}

#[expect(clippy::struct_excessive_bools, reason = "one per flag of the command")]
#[derive(Debug, Args)]
struct EditArgs {
    /// The code, or the whole link.
    share: String,
    #[command(flatten)]
    instance: Instance,
    /// A new title; empty for none. An encrypted share needs its whole link.
    #[arg(long)]
    title: Option<String>,
    /// A new message; empty for none.
    #[arg(long)]
    message: Option<String>,
    /// A readable name for its link; empty to go back to the code. Needs a
    /// password.
    #[arg(long)]
    name: Option<String>,
    /// How long it lasts from now: `30m`, `24h`, `7d`, or `never`.
    #[arg(long, value_name = "TIME", value_parser = expiry::parse)]
    expires: Option<Expiry>,
    /// How many more times it may be retrieved; 0 for no limit.
    #[arg(long, value_name = "N")]
    max_uses: Option<u32>,
    #[arg(
        long,
        help = "Ask for a new password, or read it from TESSERA_PASSWORD"
    )]
    password: bool,
    /// Remove its password.
    #[arg(long, conflicts_with = "password")]
    no_password: bool,
    /// Let anyone with the link open what a request link received.
    #[arg(long)]
    publish: bool,
    /// Keep it as a space: no end date, and files changed behind its link.
    #[arg(long, conflicts_with_all = ["expires", "max_uses"])]
    space: bool,
    /// Give a space an end date again, the instance's own unless --expires
    /// says another.
    #[arg(long, conflicts_with = "space")]
    no_space: bool,
    /// Let whoever has the link add files.
    #[arg(long)]
    album: bool,
    /// Stop taking files from others. Theirs stay.
    #[arg(long, conflicts_with = "album")]
    no_album: bool,
}

#[derive(Debug, Args)]
struct AddArgs {
    /// The share, by its code or its link.
    share: String,
    /// The files to add; a directory adds every file under it.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    #[command(flatten)]
    instance: Instance,
    /// Put a file in the place of the one with the same name.
    #[arg(long)]
    replace: bool,
    /// Send photos with their metadata, as in `tess send`.
    #[arg(long)]
    keep_metadata: bool,
}

#[derive(Debug, Subcommand)]
enum RequestCommand {
    /// Make a link that others send files to, and print it.
    New {
        /// What you are asking for: `Photos from Saturday`.
        title: String,
        #[command(flatten)]
        instance: Instance,
        /// A longer explanation, shown under the title.
        #[arg(long)]
        message: Option<String>,
        /// How long it takes files: `24h`, `7d`, up to `90d`.
        #[arg(long, value_name = "TIME", value_parser = expiry::parse, default_value = "7d")]
        expires: Expiry,
        /// How many times it may be answered.
        #[arg(long, value_name = "N")]
        max_answers: Option<u32>,
        /// The largest file it takes: `500MB`, `2GB`.
        #[arg(long, value_name = "SIZE", value_parser = requests::size)]
        max_size: Option<u64>,
        /// Something you expect, by name; repeat it for each.
        #[arg(long = "item", value_name = "NAME")]
        items: Vec<String>,
        /// The file types it takes: `pdf,jpg`.
        #[arg(long, value_name = "TYPES", value_delimiter = ',')]
        accept: Vec<String>,
        #[arg(long, help = "Ask for a password, or read it from TESSERA_PASSWORD")]
        password: bool,
        #[command(flatten)]
        hand_on: HandOn,
    },
    /// List your request links: code, end, answers received, title.
    Ls {
        #[command(flatten)]
        instance: Instance,
    },
    /// Stop taking files through a link, until it is opened again.
    Close(RequestTarget),
    /// Take files through a closed link again.
    Open(RequestTarget),
    /// Delete a link. What it received stays in your shares.
    Rm(RequestTarget),
}

#[derive(Debug, Args)]
struct RequestTarget {
    /// The code, or the whole link.
    request: String,
    #[command(flatten)]
    instance: Instance,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Upload files, a note from standard input, or a link, and print where
    /// it can be opened.
    Send(Box<SendArgs>),
    /// Download a share, from its link or from its code with --server.
    Get {
        /// The whole link, or the retrieval code.
        link: String,
        /// The instance, when only a code is given. Defaults to the one
        /// `tess login` saved.
        #[arg(long, env = "TESSERA_SERVER", value_parser = link::instance)]
        server: Option<Url>,
        /// The directory to write files into. A note goes to standard output.
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
    },
    /// List your own shares: code, expiry, retrievals left, name.
    Ls {
        #[command(flatten)]
        instance: Instance,
    },
    /// Add files to one of your own shares, behind the link it already has.
    Add(AddArgs),
    /// Change one of your own shares, by its code or its link.
    Edit(Box<EditArgs>),
    /// Delete one of your own shares, by its code or its link.
    Rm {
        /// The code, or the whole link.
        share: String,
        #[command(flatten)]
        instance: Instance,
    },
    /// Links that ask others for files.
    #[command(subcommand)]
    Request(RequestCommand),
    /// Print a completion script for a shell, to source from its startup file.
    Completions {
        /// The shell to write it for.
        shell: clap_complete::Shell,
    },
    /// Sign in to an instance by approving this machine in a browser, and
    /// save it as the default for `send` and `get`.
    Login {
        /// The instance to sign in to: `share.example.com` is enough.
        #[arg(value_parser = link::instance)]
        server: Url,
        /// Only print the link, without trying to open a browser.
        #[arg(long)]
        no_browser: bool,
        /// Sign in with a password here instead, when there is no browser
        /// anywhere to approve from.
        #[arg(long, conflicts_with_all = ["no_browser", "with_token"])]
        password: bool,
        /// Read an API token from standard input instead, for scripts and CI.
        #[arg(long, conflicts_with = "no_browser")]
        with_token: bool,
    },
}

/// This machine's offset from UTC, for showing times as its clock does.
static LOCAL_OFFSET: std::sync::OnceLock<time::UtcOffset> = std::sync::OnceLock::new();

fn main() -> ExitCode {
    // Read before the runtime starts any thread: on Unix the offset can only
    // be read safely, and is only read at all, while there is one thread.
    LOCAL_OFFSET
        .get_or_init(|| time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC));
    let cli = Cli::parse();
    let done = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(Error::from)
        .and_then(|runtime| {
            runtime.block_on(async {
                match cli.command {
                    Some(command) => run(command).await,
                    None => by_itself().await,
                }
            })
        });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nowhere left to report a failure to write the failure.
            anstream::eprintln!("{ERROR}error:{ERROR:#} {error}");
            ExitCode::FAILURE
        }
    }
}

/// Whether the instance sends photos with their metadata unless told
/// otherwise. One that cannot be asked, or predates the setting, does not.
async fn keeps_metadata(client: &Client, content: &Content) -> bool {
    matches!(content, Content::Files(_))
        && client
            .capabilities()
            .await
            .is_ok_and(|can| !can.strip_metadata)
}

async fn run(command: Command) -> Result<()> {
    match command {
        Command::Send(args) => send_content(*args).await,
        Command::Get {
            link,
            server,
            output,
        } => fetch(&link, server, &output).await,
        Command::Ls { instance } => list(instance).await,
        Command::Add(args) => add(args).await,
        Command::Edit(args) => edit(*args).await,
        Command::Rm { share, instance } => remove(&share, instance).await,
        Command::Request(command) => request(command).await,
        Command::Completions { shell } => {
            clap_complete::generate(
                shell,
                &mut <Cli as clap::CommandFactory>::command(),
                "tess",
                &mut std::io::stdout(),
            );
            Ok(())
        }
        Command::Login {
            server,
            no_browser,
            password,
            with_token,
        } => log_in(server, no_browser, password, with_token).await,
    }
}

/// What `send` was given: files, a note from standard input, or an address.
fn content(args: &mut SendArgs) -> Result<Content> {
    if let Some(target) = args.link.take() {
        return Ok(Content::Link(target.into()));
    }
    let paths = std::mem::take(&mut args.paths);
    if paths.is_empty() {
        return Err(Error::Usage(
            "nothing to send; give files, or `-` for standard input. Run tess on its own to \
             pick them"
                .to_owned(),
        ));
    }
    if !paths.iter().any(|path| path.as_os_str() == "-") {
        return match args.language.take() {
            Some(language) => file_as_note(args, &paths, language),
            None => Ok(Content::Files(paths)),
        };
    }
    if paths.len() > 1 {
        return Err(Error::Usage(
            "a note from standard input is a share of its own; send files separately".to_owned(),
        ));
    }
    let mut body = Vec::new();
    std::io::stdin().read_to_end(&mut body)?;
    let language = args.language.take().or_else(|| {
        let title = args.title.as_deref().unwrap_or_default();
        let found = language::recognize(title, &String::from_utf8_lossy(&body))?;
        Some(found.id.clone())
    });
    Ok(Content::Note { body, language })
}

/// A file keeps its name, which says its language wherever it is opened. Only
/// a note can be told to be in another.
fn file_as_note(args: &mut SendArgs, paths: &[PathBuf], language: String) -> Result<Content> {
    let refuse = |reason: String| Err(Error::Usage(reason));
    let [path] = paths else {
        return refuse("--language goes with one file, or a note from standard input".to_owned());
    };
    if args.to.is_some() {
        return refuse("a request link takes files as they are, without --language".to_owned());
    }
    let shown = path.display();
    if path.is_dir() {
        return refuse(format!(
            "`{shown}` is a folder, and --language goes with one file"
        ));
    }
    let body = std::fs::read(path)?;
    if body.contains(&0) || std::str::from_utf8(&body).is_err() {
        return refuse(format!(
            "`{shown}` is not text, so it has no language; send it without --language"
        ));
    }
    if args.title.is_none() {
        args.title = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
    }
    Ok(Content::Note {
        body,
        language: Some(language),
    })
}

/// A language as the site names it, from any name people have for it.
fn known_language(name: &str) -> Result<String> {
    language::by_name(name)
        .map(|language| language.id.clone())
        .ok_or_else(|| {
            Error::Usage(format!(
                "`{name}` is not a language the site knows; give its name or its extension, \
                 like `rust` or `py`"
            ))
        })
}

/// Uploads, and prints the link; or for a request link, who received it.
async fn send_content(mut args: SendArgs) -> Result<()> {
    let content = content(&mut args)?;
    let password = if args.password {
        Some(new_password()?)
    } else {
        None
    };
    let mut options = Options {
        encrypt: args.encrypt,
        password,
        title: args.title,
        message: args.message,
        alias: args.name,
        expires: args.expires,
        max_uses: args.max_uses,
        space: args.space,
        album: args.album,
        to: None,
        resume: Some(tessera_cli::resume::default_dir()?),
        leave_out: Vec::new(),
        skip_previews: false,
        keep_metadata: args.keep_metadata,
    };
    options.check(&content)?;
    if options.encrypt && options.password.is_none() && !args.hand_on.mail.is_empty() {
        return Err(Error::Usage(
            "the key of this share is in its link, which the instance cannot mail; add \
             --password, or send the link yourself"
                .to_owned(),
        ));
    }
    let (client, receiver) = if let Some(link) = args.to {
        let (client, asked, mut to) = answering(&link, args.instance.server).await?;
        if let Content::Files(paths) = &content {
            requests::check_files(&asked, paths)?;
        }
        to.sender = args.from;
        to.item = args.item;
        options.to = Some(to);
        (client, Some(asked.requester.unwrap_or_default()))
    } else {
        let client = if args.space || args.album {
            signed_in_client(args.instance)?
        } else {
            sending_client(args.instance)?
        };
        can_mail(&client, &args.hand_on.mail).await?;
        (client, None)
    };
    options.keep_metadata |= keeps_metadata(&client, &content).await;
    if let Content::Files(paths) = &content
        && send::will_resume(&client, paths, &options)
    {
        anstream::eprintln!("{DIM}Picking up where the last send of these files stopped.{DIM:#}");
    }
    let sent = send::send(&client, content, options, &mut progress).await?;
    clear_progress();
    if sent.skipped_empty > 0 {
        anstream::eprintln!(
            "{DIM}Left out {} empty file(s); a share cannot hold an empty file unless it is encrypted.{DIM:#}",
            sent.skipped_empty
        );
    }
    if let Some(link) = sent.link {
        writeln!(std::io::stdout(), "{link}")?;
        hand_on(&link, &args.hand_on)?;
        return mail(&client, "shares", &sent.code, &args.hand_on.mail).await;
    }
    match receiver.filter(|name| !name.is_empty()) {
        Some(name) => anstream::eprintln!("{OK}✓{OK:#} Sent to {STRONG}{name}{STRONG:#}"),
        None => anstream::eprintln!("{OK}✓{OK:#} Sent"),
    }
    Ok(())
}

/// Looks a request link up, asking for its password if it has one, and says
/// what it asks for. The client is anonymous: a request takes files from
/// anyone, and what is sent is not the sender's.
async fn answering(link: &str, server: Option<Url>) -> Result<(Client, Asked, Recipient)> {
    let server = match server {
        Some(server) => Some(server),
        None => config::load(&config::default_path()?)?.server,
    };
    let target = link::request(link, server.as_ref())?;
    let client = Client::new(target.server, None)?;
    let missing = |error| match error {
        Error::Server { status: 404, .. } => Error::Usage(format!(
            "no request with the code {}; it may have been deleted",
            target.code
        )),
        other => other,
    };
    let mut asked = client
        .describe_request(&target.code, None)
        .await
        .map_err(missing)?;
    let mut password = None;
    if !asked.unlocked {
        let given = share_password()?;
        asked = client.describe_request(&target.code, Some(&given)).await?;
        password = Some(given);
    }
    if let Some(title) = &asked.title {
        let requester = asked.requester.as_deref().unwrap_or("Someone");
        anstream::eprintln!("{DIM}{requester} is asking for{DIM:#} {STRONG}{title}{STRONG:#}");
    }
    if let Some(message) = &asked.message {
        anstream::eprintln!("{message}");
    }
    for item in &asked.items {
        anstream::eprintln!("  {item}");
    }
    let to = Recipient {
        code: target.code,
        password,
        sender: None,
        item: None,
    };
    Ok((client, asked, to))
}

/// Adds files to one of the account's shares.
async fn add(args: AddArgs) -> Result<()> {
    let (client, target) = own(&args.share, args.instance)?;
    let keep =
        args.keep_metadata || keeps_metadata(&client, &Content::Files(args.paths.clone())).await;
    let done = send::add(
        &client,
        &target.code,
        &args.paths,
        args.replace,
        keep,
        &mut progress,
    )
    .await?;
    clear_progress();
    if done.skipped_empty > 0 {
        anstream::eprintln!("{DIM}Left out {} empty file(s).{DIM:#}", done.skipped_empty);
    }
    let said = match (done.added, done.replaced) {
        (added, 0) => format!("Added {added}"),
        (0, replaced) => format!("Replaced {replaced}"),
        (added, replaced) => format!("Added {added}, replaced {replaced}"),
    };
    anstream::eprintln!("{OK}✓{OK:#} {said} in {STRONG}{}{STRONG:#}", target.code);
    writeln!(
        std::io::stdout(),
        "{}",
        link::to_share(client.server(), &target.code, None)
    )?;
    Ok(())
}

/// Changes one of the account's shares.
async fn edit(args: EditArgs) -> Result<()> {
    let (client, target) = own(&args.share, args.instance)?;
    // Empty clears it, as in the form on the site.
    let text = |value: String| Some(value.trim().to_owned()).filter(|value| !value.is_empty());
    let mut changes = Changes::default();
    if let Some(message) = args.message {
        changes = changes.set("message", text(message));
    }
    if let Some(name) = args.name {
        changes = changes.set("alias", text(name));
    }
    if let Some(expiry) = args.expires {
        changes = changes.expiry(expiry);
    }
    if let Some(uses) = args.max_uses {
        changes = changes.set("max_uses", Some(uses).filter(|uses| *uses > 0));
    }
    if args.no_password {
        changes = changes.set("remove_password", Some(true));
    }
    if args.publish {
        changes = changes.set("publish", Some(true));
    }
    for (field, on, off) in [
        ("space", args.space, args.no_space),
        ("contributions", args.album, args.no_album),
    ] {
        if on || off {
            changes = changes.set(field, Some(on));
        }
    }
    if args.password {
        changes = changes.password(Some(new_password()?));
    }
    if changes.is_empty() && args.title.is_none() {
        return Err(Error::Usage(
            "nothing to change; say what, as in --title or --expires".to_owned(),
        ));
    }
    shares::edit(
        &client,
        &target.code,
        target.key.as_ref(),
        args.title.as_deref(),
        changes,
    )
    .await?;
    anstream::eprintln!("{OK}✓{OK:#} Changed {STRONG}{}{STRONG:#}", target.code);
    Ok(())
}

/// `tess request`.
async fn request(command: RequestCommand) -> Result<()> {
    match command {
        RequestCommand::New {
            title,
            instance,
            message,
            expires,
            max_answers,
            max_size,
            items,
            accept,
            password,
            hand_on: hand,
        } => {
            let client = signed_in_client(instance)?;
            can_mail(&client, &hand.mail).await?;
            let mut asked = Changes::default()
                .set("title", Some(title))
                .set("expires_in_hours", Some(expiry::whole_hours(expires)?));
            if let Some(message) = message {
                asked = asked.set("message", Some(message));
            }
            if let Some(answers) = max_answers {
                asked = asked.set("max_deposits", Some(answers));
            }
            if let Some(size) = max_size {
                asked = asked.set("max_file_bytes", Some(size));
            }
            if !items.is_empty() {
                asked = asked.set("items", Some(items));
            }
            if !accept.is_empty() {
                asked = asked.set("accepts", Some(accept));
            }
            if password {
                asked = asked.password(Some(new_password()?));
            }
            let made = client.create_request(&asked).await?;
            let link = link::to_request(client.server(), &made.code);
            writeln!(std::io::stdout(), "{link}")?;
            hand_on(&link, &hand)?;
            mail(&client, "requests", &made.code, &hand.mail).await
        }
        RequestCommand::Ls { instance } => {
            let client = signed_in_client(instance)?;
            let mine = requests::all_mine(&client).await?;
            if mine.is_empty() {
                anstream::eprintln!("{DIM}No request links yet.{DIM:#}");
                return Ok(());
            }
            let now = time::OffsetDateTime::now_utc();
            anstream::print!("{}", requests::table(&mine, now));
            Ok(())
        }
        RequestCommand::Close(target) => set_closed(target, true).await,
        RequestCommand::Open(target) => set_closed(target, false).await,
        RequestCommand::Rm(target) => {
            let (client, code) = own_request(target)?;
            client.delete_request(&code).await?;
            anstream::eprintln!("{OK}✓{OK:#} Deleted {STRONG}{code}{STRONG:#}");
            Ok(())
        }
    }
}

async fn set_closed(target: RequestTarget, closed: bool) -> Result<()> {
    let (client, code) = own_request(target)?;
    let changes = Changes::default().set("closed", Some(closed));
    client.update_request(&code, &changes).await?;
    let done = if closed { "Closed" } else { "Opened" };
    anstream::eprintln!("{OK}✓{OK:#} {done} {STRONG}{code}{STRONG:#}");
    Ok(())
}

/// One of the account's request links, named by its code or the whole link.
fn own_request(target: RequestTarget) -> Result<(Client, String)> {
    let client = signed_in_client(target.instance)?;
    let named = link::request(&target.request, Some(client.server()))?;
    same_instance(&client, &named.server)?;
    Ok((client, named.code))
}

/// `tess` alone: on a terminal, the full-screen view, as a full-screen tool
/// opens on its name; anywhere else, the help.
async fn by_itself() -> Result<()> {
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return browse().await;
    }
    let help = <Cli as clap::CommandFactory>::command().render_help();
    write!(std::io::stdout(), "{help}")?;
    Ok(())
}

/// A client for `send`: flags and environment first, then what `tess login`
/// saved. The saved token goes only to the instance it came from.
fn sending_client(instance: Instance) -> Result<Client> {
    let saved = config::load(&config::default_path()?)?;
    let server = instance
        .server
        .or_else(|| saved.server.clone())
        .ok_or_else(|| {
            Error::Usage(
                "no instance to send to; give --server, or run `tess login` first".to_owned(),
            )
        })?;
    let token = instance
        .token
        .or_else(|| saved.token_for(&server).map(str::to_owned));
    Client::new(server, token)
}

/// Opens the full-screen view in the current folder. Without an instance it
/// still browses, and says where to sign in when asked to send.
async fn browse() -> Result<()> {
    let saved = config::load(&config::default_path()?)?;
    let client = match saved.server.clone() {
        Some(server) => {
            let token = saved.token_for(&server).map(str::to_owned);
            Some(Client::new(server, token)?)
        }
        None => None,
    };
    ui::run(ui::Launch {
        dir: std::env::current_dir()?,
        client,
        settings: saved.ui,
        local_offset: LOCAL_OFFSET.get().copied().unwrap_or(time::UtcOffset::UTC),
    })
    .await
}

/// Downloads a share, asking for its password if it has one.
async fn fetch(link: &str, server: Option<Url>, output: &std::path::Path) -> Result<()> {
    let saved = config::load(&config::default_path()?)?;
    let server = server.or_else(|| saved.server.clone());
    let target = link::parse(link, server.as_ref())?;
    // Signed in where there is a token for it: what a request link received
    // opens for its owner alone.
    let token = saved.token_for(&target.server).map(str::to_owned);
    let mut client = Client::new(target.server.clone(), token)?;
    let mut password = std::env::var("TESSERA_PASSWORD").ok();
    let fetched = loop {
        match get::get(
            &client,
            &target.code,
            target.key.clone(),
            password.as_deref(),
            output,
            &mut progress,
        )
        .await
        {
            Err(Error::PasswordRequired) if password.is_none() => {
                password = Some(rpassword::prompt_password("Password: ")?);
            }
            // A token that no longer works must not stand between a person and
            // a share anyone may open.
            Err(Error::Server {
                code: Some(code), ..
            }) if code == "not_signed_in" && client.signed_in() => {
                client = Client::new(target.server.clone(), None)?;
            }
            Err(Error::Server { status: 404, .. }) => {
                return Err(Error::Usage(format!(
                    "no share with the code {}; it may have expired or been used up",
                    target.code
                )));
            }
            other => break other?,
        }
    };
    clear_progress();
    if let Some(title) = &fetched.title {
        anstream::eprintln!("{STRONG}{title}{STRONG:#}");
    }
    if let Some(message) = &fetched.message {
        anstream::eprintln!("{message}");
    }
    let mut stdout = std::io::stdout();
    if let Some(note) = fetched.note {
        if stdout.is_terminal() {
            let text = String::from_utf8_lossy(&note);
            let title = fetched.title.as_deref().unwrap_or_default();
            let language = fetched
                .language
                .as_deref()
                .or_else(|| language::recognize(title, &text).map(|language| language.id.as_str()));
            let shown = highlight::for_terminal(&text, language);
            write!(anstream::stdout(), "{shown}")?;
        } else {
            // Into a file or another program: exactly what was sent
            stdout.write_all(&note)?;
        }
    }
    for file in fetched.files {
        writeln!(stdout, "{}", file.display())?;
    }
    Ok(())
}

/// The QR code on standard error and the clipboard, as asked: standard output
/// carries only the link, so it can still be piped.
fn hand_on(link: &str, asked: &HandOn) -> Result<()> {
    if asked.qr {
        // Straight to the terminal, not through `anstream`: the colours are
        // what makes it scan, so they stay even with `NO_COLOR`.
        write!(std::io::stderr(), "\n{}\n", output::qr(link)?)?;
    }
    if asked.copy {
        match output::copy(link)? {
            output::Copied::Here => anstream::eprintln!("{OK}✓{OK:#} Copied to the clipboard"),
            output::Copied::ToTerminal => anstream::eprintln!(
                "{OK}✓{OK:#} Copied through the terminal {DIM}(if your terminal allows it){DIM:#}"
            ),
        }
    }
    Ok(())
}

/// Refuses `--mail` before anything is sent, where it could only fail after.
async fn can_mail(client: &Client, to: &[String]) -> Result<()> {
    if to.is_empty() {
        return Ok(());
    }
    if !client.signed_in() {
        return Err(Error::Usage(
            "a mail is sent in your name; run `tess login` first".to_owned(),
        ));
    }
    if !client.capabilities().await?.invitations {
        return Err(Error::Usage(
            "this instance does not send links by mail".to_owned(),
        ));
    }
    Ok(())
}

/// Mails the link, and says who it reached.
async fn mail(client: &Client, kind: &str, code: &str, to: &[String]) -> Result<()> {
    if to.is_empty() {
        return Ok(());
    }
    let mailed = client.mail_link(kind, code, to).await?;
    let (reached, refused): (Vec<_>, Vec<_>) =
        mailed.iter().partition(|person| person.sent_at.is_some());
    for person in reached {
        anstream::eprintln!("{OK}✓{OK:#} Mailed to {STRONG}{}{STRONG:#}", person.email);
    }
    if refused.is_empty() {
        return Ok(());
    }
    let refused: Vec<_> = refused.iter().map(|person| person.email.as_str()).collect();
    Err(Error::Usage(format!(
        "the link works, but this address did not take the mail: {}",
        refused.join(", ")
    )))
}

/// Prints the account's shares.
async fn list(instance: Instance) -> Result<()> {
    let client = signed_in_client(instance)?;
    let mine = shares::all_mine(&client).await?;
    if mine.is_empty() {
        anstream::eprintln!("{DIM}No shares yet.{DIM:#}");
        return Ok(());
    }
    anstream::print!("{}", shares::table(&mine, time::OffsetDateTime::now_utc()));
    Ok(())
}

/// Deletes one of the account's shares, named by its code or its link.
async fn remove(share: &str, instance: Instance) -> Result<()> {
    let (client, target) = own(share, instance)?;
    client.delete_share(&target.code).await?;
    anstream::eprintln!("{OK}✓{OK:#} Deleted {STRONG}{}{STRONG:#}", target.code);
    Ok(())
}

/// One of the account's own shares, named by its code or its link.
fn own(share: &str, mut instance: Instance) -> Result<(Client, link::Target)> {
    // A link names its own instance; only a bare code needs one.
    if Url::parse(share).is_ok() {
        instance.server = None;
    }
    let client = signed_in_client(instance)?;
    let target = link::parse(share, Some(client.server()))?;
    same_instance(&client, &target.server)?;
    Ok((client, target))
}

fn same_instance(client: &Client, server: &Url) -> Result<()> {
    if server.origin() == client.server().origin() {
        return Ok(());
    }
    Err(Error::Usage(format!(
        "that link is on {server}, and you are signed in to {}",
        client.server()
    )))
}

/// A client for what is done as an account, and so needs a token.
fn signed_in_client(instance: Instance) -> Result<Client> {
    let client = sending_client(instance)?;
    if !client.signed_in() {
        return Err(Error::Usage(format!(
            "not signed in to {}; run `tess login {}` first",
            client.server(),
            client.server()
        )));
    }
    Ok(client)
}

/// Gets a token one of three ways, checks it, and saves it.
async fn log_in(server: Url, no_browser: bool, password: bool, with_token: bool) -> Result<()> {
    let client = Client::new(server.clone(), None)?;
    let token = if with_token {
        let mut token = String::new();
        std::io::stdin().read_to_string(&mut token)?;
        token.trim().to_owned()
    } else if password {
        sign_in_with_password(&client).await?
    } else {
        sign_in_with_browser(&client, no_browser).await?
    };
    // Asked once more with the token itself, so a pasted typo is
    // reported here and not on the first `send`.
    let account = Client::new(server.clone(), Some(token.clone()))?
        .account()
        .await
        .map_err(|error| match error {
            Error::Server { status: 401, .. } => {
                Error::Usage("that token is not accepted by this instance".to_owned())
            }
            other => other,
        })?;
    save_sign_in(server, token, &account.username)
}

/// Shows the link and code, and waits for someone to approve them.
async fn sign_in_with_browser(client: &Client, no_browser: bool) -> Result<String> {
    let started = client.start_device_sign_in(&login::client_name()).await?;
    let url = login::approval_url(client, &started)?;
    anstream::eprintln!(
        "\nOpen the link and check that it shows the same code:\n\n  \
         {DIM}Code{DIM:#}  {STRONG}{}{STRONG:#}\n  {DIM}Link{DIM:#}  {LINK}{url}{LINK:#}\n",
        started.user_code
    );
    let stderr = std::io::stderr();
    let opened = !no_browser && open_browser(&url);
    if stderr.is_terminal() {
        // A browser opening says nothing of whether the person is in front of
        // it, and a phone would rather scan than be typed into.
        anstream::eprintln!("{DIM}Or scan it with your phone:{DIM:#}\n");
        writeln!(&stderr, "{}", output::qr(url.as_str())?)?;
    }
    if opened {
        anstream::eprintln!("{DIM}Opened it in your browser.{DIM:#}\n");
    }
    spin(
        "Waiting for approval",
        login::wait_for_approval(client, &started),
    )
    .await
}

/// Shows a spinner beside `label` on a terminal until `work` is done.
async fn spin<T>(label: &str, work: impl Future<Output = T>) -> T {
    let mut stderr = std::io::stderr();
    if !stderr.is_terminal() {
        return work.await;
    }
    let mut work = std::pin::pin!(work);
    let mut ticks = tokio::time::interval(std::time::Duration::from_millis(100));
    let mut frames = SPINNER.iter().cycle();
    loop {
        tokio::select! {
            done = &mut work => {
                write!(stderr, "\r\x1b[2K").ok();
                return done;
            }
            _ = ticks.tick() => {
                let frame = frames.next().copied().unwrap_or(' ');
                anstream::eprint!("\r\x1b[2K{DIM}{frame} {label}…{DIM:#}");
            }
        }
    }
}

/// Asks for a username and password, and a code when the account has one.
async fn sign_in_with_password(client: &Client) -> Result<String> {
    let identifier = prompt("Username or email: ")?;
    let password = rpassword::prompt_password("Password: ")?;
    login::with_password(client, &identifier, &password, || {
        prompt("Code from your authenticator app: ")
    })
    .await
    .map_err(|error| match error {
        // The server does not say which accounts have no password, so this
        // cannot either; it can say where those accounts go instead.
        Error::Server {
            code: Some(code), ..
        } if code == "invalid_credentials" => Error::Usage(
            "wrong username or password. An account that signs in with a passkey or a \
             provider has no password here; run `tess login` without --password"
                .to_owned(),
        ),
        other => other,
    })
}

/// One line typed on the terminal, after `question` on standard error.
fn prompt(question: &str) -> Result<String> {
    let mut stderr = std::io::stderr();
    write!(stderr, "{question}")?;
    stderr.flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_owned())
}

/// Saves the instance and its token as the defaults.
fn save_sign_in(server: Url, token: String, username: &str) -> Result<()> {
    let path = config::default_path()?;
    let mut saved = config::load(&path)?;
    let host = host_of(&server);
    saved.server = Some(server);
    saved.token = Some(token);
    config::save(&path, &saved)?;
    anstream::eprintln!(
        "{OK}✓{OK:#} Signed in to {STRONG}{host}{STRONG:#} as {STRONG}{username}{STRONG:#}\n  \
         {DIM}Saved to {}{DIM:#}",
        tilde(&path)
    );
    Ok(())
}

/// `path` with the home directory written as `~`, the way people write it.
fn tilde(path: &std::path::Path) -> String {
    std::env::home_dir()
        .and_then(|home| path.strip_prefix(home).ok())
        .map_or_else(
            || path.display().to_string(),
            |rest| format!("~/{}", rest.display()),
        )
}

/// `share.example.com`, or with its port when it has one: how a person names
/// an instance.
fn host_of(server: &Url) -> String {
    match (server.host_str(), server.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_owned(),
        (None, _) => server.to_string(),
    }
}

/// Tries to open `url` in a browser, and says whether something took it.
///
/// Over SSH, or on a server with no desktop, nothing will; the link printed
/// above is the way then.
fn open_browser(url: &Url) -> bool {
    let url = url.as_str();
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut command = std::process::Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return false;
        }
        std::process::Command::new("xdg-open")
    };
    command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A password for a new share: from the environment, or typed twice.
fn new_password() -> Result<String> {
    if let Ok(password) = std::env::var("TESSERA_PASSWORD") {
        return Ok(password);
    }
    let first = rpassword::prompt_password("Password: ")?;
    let again = rpassword::prompt_password("Again: ")?;
    if first != again {
        return Err(Error::Usage("the two passwords differ".to_owned()));
    }
    Ok(first)
}

/// The password someone else set: from the environment, or typed once.
fn share_password() -> Result<String> {
    Ok(match std::env::var("TESSERA_PASSWORD") {
        Ok(password) => password,
        Err(_) => rpassword::prompt_password("Password: ")?,
    })
}

/// One line on standard error, rewritten in place, when it is a terminal:
/// the name, a bar, and how much of how much.
fn progress(name: &str, done: u64, total: u64) {
    let mut stderr = std::io::stderr();
    if !stderr.is_terminal() {
        return;
    }
    let percent = done.saturating_mul(100).checked_div(total).unwrap_or(100);
    let (filled, empty) = style::bar(done, total, 24);
    // Progress is a courtesy; a terminal that will not take it changes nothing.
    anstream::eprint!(
        "\r\x1b[2K{name}  {filled}{DIM}{empty}{DIM:#}  {percent:>3}%  {DIM}{} / {}{DIM:#}",
        style::bytes(done),
        style::bytes(total)
    );
    stderr.flush().ok();
}

fn clear_progress() {
    let mut stderr = std::io::stderr();
    if stderr.is_terminal() {
        write!(stderr, "\r\x1b[2K").ok();
    }
}
