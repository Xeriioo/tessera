//! `tess ls`, `tess edit` and `tess rm`: the signed-in account's own shares.

use std::fmt::Write as _;

use tessera_crypto::ShareKey;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use unicode_width::UnicodeWidthStr;

use crate::{
    Error, Result,
    client::{Changes, Client, OwnShare},
    names::{self, SealedDetails},
    style::{DIM, STRONG},
};

/// Changes one of the account's shares. `title`, when given, is its new title,
/// empty for none: on an encrypted share it is sealed first, which takes the
/// `key` from its link.
///
/// # Errors
///
/// When there is no such share of this account's, the server refuses, or a
/// title is given for an encrypted share without its key.
pub async fn edit(
    client: &Client,
    code: &str,
    key: Option<&ShareKey>,
    title: Option<&str>,
    changes: Changes,
) -> Result<()> {
    let changes = match title {
        Some(title) => titled(client, code, key, title.trim(), changes).await?,
        None => changes,
    };
    client.update_share(code, None, &changes).await
}

async fn titled(
    client: &Client,
    code: &str,
    key: Option<&ShareKey>,
    title: &str,
    changes: Changes,
) -> Result<Changes> {
    let title = (!title.is_empty()).then(|| title.to_owned());
    let share = client.describe(code, None).await?;
    if share.encryption.is_none() {
        return Ok(changes.set("title", title));
    }
    let Some(key) = key else {
        return Err(Error::Usage(
            "this share is encrypted, and so is its title: give its whole link, with the key \
             after `#`"
                .to_owned(),
        ));
    };
    // The language is sealed along with the title, and stays.
    let before: SealedDetails = match &share.sealed_details {
        Some(sealed) => names::open(key, sealed)?,
        None => SealedDetails::default(),
    };
    let details = SealedDetails { title, ..before };
    Ok(changes.set("sealed_details", Some(names::seal(key, &details)?)))
}

/// Every share the account owns, newest first, across as many pages as the
/// server splits them into.
///
/// # Errors
///
/// When there is no token, or the server refuses.
pub async fn all_mine(client: &Client) -> Result<Vec<OwnShare>> {
    let mut shares = Vec::new();
    let mut offset: u64 = 0;
    loop {
        let page = client.list_shares(offset).await?;
        let got = u64::try_from(page.data.len()).unwrap_or(u64::MAX);
        offset = offset.saturating_add(got);
        shares.extend(page.data);
        // An empty page also ends it, so a total that moved under the loop
        // cannot keep it asking.
        if got == 0 || offset >= page.meta.total {
            return Ok(shares);
        }
    }
}

/// What a share is called in the list: its title, else its first file, with
/// how many more there are.
pub(crate) fn name(share: &OwnShare) -> String {
    if share.encryption.is_some() {
        // The name is sealed with a key the server never had, and neither does
        // this list: it lives in the link.
        return "(encrypted)".to_owned();
    }
    if let Some(title) = share.title.as_deref().filter(|title| !title.is_empty()) {
        return title.to_owned();
    }
    if share.kind.as_deref() == Some("link") {
        return "(link)".to_owned();
    }
    // A folder sent whole, from the web page or `tess send <dir>`: every name
    // starts with the folder's, and the folder is what the person sent.
    if share.files.len() > 1
        && let Some((folder, _)) = share
            .files
            .first()
            .and_then(|file| file.filename.as_deref())
            .and_then(|first| first.split_once('/'))
        && share.files.iter().all(|file| {
            file.filename
                .as_deref()
                .and_then(|name| name.strip_prefix(folder))
                .is_some_and(|rest| rest.starts_with('/'))
        })
    {
        return format!("{folder}/ ({} files)", share.files.len());
    }
    let mut names = share
        .files
        .iter()
        .filter_map(|file| file.filename.as_deref());
    match (names.next(), share.files.len()) {
        (None, 0) => "(note)".to_owned(),
        (None, _) => "(file)".to_owned(),
        (Some(first), 1) => first.to_owned(),
        (Some(first), count) => format!("{first} (+{})", count - 1),
    }
}

/// How long until `expires_at`, coarsely: `3d`, `5h`, `12m`, `expired`.
pub(crate) fn expires(expires_at: Option<&str>, now: OffsetDateTime) -> String {
    let Some(at) = expires_at.and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok()) else {
        return if expires_at.is_some() { "?" } else { "never" }.to_owned();
    };
    let left = at - now;
    if left.is_negative() {
        "expired".to_owned()
    } else if left.whole_hours() >= 24 {
        // Rounded, not cut: a share made to last three days says `3d` for
        // most of its first day, not `2d` from its first minute.
        format!("{}d", (left.whole_hours() + 12) / 24)
    } else if left.whole_hours() > 0 {
        format!("{}h", left.whole_hours())
    } else {
        format!("{}m", left.whole_minutes().max(1))
    }
}

/// Whether a share still opens, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It opens.
    Live,
    /// Held while the instance checks it for malware.
    Scanning,
    /// That check found something.
    Blocked,
    /// Turned off by an administrator.
    Disabled,
    /// Past its end.
    Expired,
    /// Retrieved as many times as it may be.
    UsedUp,
}

impl State {
    /// Its word in a list.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Scanning => "scanning",
            Self::Blocked => "blocked",
            Self::Disabled => "disabled",
            Self::Expired => "expired",
            Self::UsedUp => "used up",
        }
    }
}

impl OwnShare {
    /// Where it stands at `now`. As the site decides it.
    #[must_use]
    pub fn state(&self, now: OffsetDateTime) -> State {
        let expired = self
            .expires_at
            .as_deref()
            .and_then(|at| OffsetDateTime::parse(at, &Rfc3339).ok())
            .is_some_and(|at| at <= now);
        if self.disabled {
            if self.scan_state.as_deref() == Some("infected") {
                State::Blocked
            } else {
                State::Disabled
            }
        } else if expired {
            State::Expired
        } else if self.uses_remaining == Some(0) {
            State::UsedUp
        } else if self.scanning {
            State::Scanning
        } else {
            State::Live
        }
    }

    /// What its link goes by: its readable name when it has one.
    #[must_use]
    pub fn address(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.code)
    }

    /// What sets it apart in a list, in few words: who sent it, what for,
    /// and what stands in front of it.
    pub(crate) fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if let Some(sender) = &self.sender_name {
            notes.push(format!("from {sender}"));
        }
        if let Some(request) = &self.request {
            notes.push(format!("for “{}”", request.title));
        }
        if self.private {
            notes.push("only you".to_owned());
        }
        if self.has_password {
            notes.push("password".to_owned());
        }
        if let Some(alias) = &self.alias {
            notes.push(format!("/s/{alias}"));
        }
        notes
    }
}

/// The shares as aligned columns, with a header, styled for a terminal.
/// Nothing when there are none.
#[must_use]
pub fn table(shares: &[OwnShare], now: OffsetDateTime) -> String {
    let rows: Vec<Row<4>> = shares
        .iter()
        .map(|share| Row {
            cells: [
                share.code.clone(),
                match share.state(now) {
                    State::Live => expires(share.expires_at.as_deref(), now),
                    other => other.as_str().to_owned(),
                },
                share
                    .uses_remaining
                    .map_or_else(|| "-".to_owned(), |left| left.to_string()),
                name(share),
            ],
            note: share.notes().join(", "),
        })
        .collect();
    columns(["CODE", "EXPIRES", "LEFT", "NAME"], &rows)
}

/// One line of a list: its columns, and what is said dimly after them.
pub(crate) struct Row<const N: usize> {
    pub(crate) cells: [String; N],
    pub(crate) note: String,
}

/// `rows` as aligned columns under `header`, the first of them bold. Nothing
/// when there are none.
pub(crate) fn columns<const N: usize>(header: [&str; N], rows: &[Row<N>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let mut widths = header.map(UnicodeWidthStr::width);
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(&row.cells) {
            *width = cell.width().max(*width);
        }
    }
    // Padded apart from the styling, so the escapes do not count as width. The
    // last column runs on.
    let padded = |index: usize, cell: &str| {
        let room = widths.get(index).copied().unwrap_or(0);
        let missing = if index + 1 == N {
            0
        } else {
            room.saturating_sub(cell.width()) + 2
        };
        format!("{cell}{}", " ".repeat(missing))
    };

    let mut out = String::new();
    let titles: String = header
        .iter()
        .enumerate()
        .map(|(index, cell)| padded(index, cell))
        .collect();
    // Writing to a `String` cannot fail.
    writeln!(out, "{DIM}{titles}{DIM:#}").ok();
    for row in rows {
        for (index, cell) in row.cells.iter().enumerate() {
            let cell = padded(index, cell);
            if index == 0 {
                write!(out, "{STRONG}{cell}{STRONG:#}").ok();
            } else {
                out.push_str(&cell);
            }
        }
        if !row.note.is_empty() {
            write!(out, "  {DIM}{}{DIM:#}", row.note).ok();
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::client::OwnFile;

    fn share(code: &str) -> OwnShare {
        OwnShare {
            code: code.to_owned(),
            ..OwnShare::default()
        }
    }

    #[test]
    fn expiry_is_coarse_and_relative() {
        let now = datetime!(2026-10-18 12:00 UTC);
        assert_eq!(expires(None, now), "never");
        assert_eq!(expires(Some("2026-10-21T13:00:00Z"), now), "3d");
        assert_eq!(expires(Some("2026-10-21T11:59:00Z"), now), "3d");
        assert_eq!(expires(Some("2026-10-18T17:30:00Z"), now), "5h");
        assert_eq!(expires(Some("2026-10-18T12:00:20Z"), now), "1m");
        assert_eq!(expires(Some("2026-10-18T11:00:00Z"), now), "expired");
    }

    #[test]
    fn a_share_is_named_by_what_can_be_read_of_it() {
        let mut files = share("A");
        files.files = vec![
            OwnFile {
                id: None,
                filename: Some("report.pdf".to_owned()),
            },
            OwnFile {
                id: None,
                filename: Some("notes.txt".to_owned()),
            },
        ];
        assert_eq!(name(&files), "report.pdf (+1)");
        assert_eq!(name(&share("B")), "(note)");
        let mut folder = share("C");
        folder.files = ["photos/a.jpg", "photos/2024/b.jpg"]
            .map(|name| OwnFile {
                id: None,
                filename: Some(name.to_owned()),
            })
            .to_vec();
        assert_eq!(name(&folder), "photos/ (2 files)");
        let mut sealed = files;
        sealed.encryption = Some("link".to_owned());
        assert_eq!(name(&sealed), "(encrypted)");
    }

    #[test]
    fn the_columns_line_up() {
        let mut long = share("P8D72PSF");
        long.uses_remaining = Some(12);
        let out = table(&[long, share("AB")], datetime!(2026-10-18 12:00 UTC));
        assert_eq!(
            anstream::adapter::strip_str(&out).to_string(),
            "CODE      EXPIRES  LEFT  NAME\n\
             P8D72PSF  never    12    (note)\n\
             AB        never    -     (note)\n"
        );
    }

    #[test]
    fn a_received_share_says_who_sent_it_and_that_it_is_private() {
        let received = OwnShare {
            title: Some("Lake".to_owned()),
            sender_name: Some("Ana".to_owned()),
            private: true,
            has_password: true,
            alias: Some("lake-2026".to_owned()),
            ..share("P8D72PSF")
        };
        let out = table(&[received], datetime!(2026-10-18 12:00 UTC));
        let text = anstream::adapter::strip_str(&out).to_string();
        assert!(
            text.ends_with("Lake  from Ana, only you, password, /s/lake-2026\n"),
            "{text}"
        );
    }

    #[test]
    fn a_share_that_no_longer_opens_says_why() {
        let now = datetime!(2026-10-18 12:00 UTC);
        let state = |change: fn(&mut OwnShare)| {
            let mut one = share("A");
            change(&mut one);
            one.state(now)
        };
        assert_eq!(state(|_| {}), State::Live);
        assert_eq!(state(|share| share.uses_remaining = Some(0)), State::UsedUp);
        assert_eq!(state(|share| share.scanning = true), State::Scanning);
        assert_eq!(state(|share| share.disabled = true), State::Disabled);
        assert_eq!(
            state(|share| {
                share.disabled = true;
                share.scan_state = Some("infected".to_owned());
            }),
            State::Blocked
        );
        assert_eq!(
            state(|share| share.expires_at = Some("2026-10-18T11:00:00Z".to_owned())),
            State::Expired
        );
    }
}
