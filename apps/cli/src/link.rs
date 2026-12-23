//! Reading what a person pastes: a whole link, or a bare code.

use tessera_crypto::ShareKey;
use url::Url;

use crate::{Error, Result};

/// A share, as a person identified it.
#[derive(Debug)]
pub struct Target {
    /// The instance it lives on.
    pub server: Url,
    /// Its retrieval code.
    pub code: String,
    /// The key from after `#`, when the link carried one.
    pub key: Option<ShareKey>,
}

/// A request link, as a person identified it: a place to send files to.
#[derive(Debug, Clone)]
pub struct Request {
    /// The instance it lives on.
    pub server: Url,
    /// Its code.
    pub code: String,
}

/// What a link leads to.
#[derive(Debug)]
pub enum Place {
    /// `/s/CODE`: something to fetch.
    Share(Target),
    /// `/r/CODE`: someone asking for files.
    Request(Request),
}

/// Reads `input` as either kind of link, or as a share's code on `server`.
///
/// # Errors
///
/// [`Error::Usage`] for any other link, a key after `#` that does not decode,
/// or a bare code with no server to look it up on.
pub fn place(input: &str, server: Option<&Url>) -> Result<Place> {
    let input = input.trim();
    let Ok(url) = Url::parse(input) else {
        let server = server.ok_or_else(|| {
            Error::Usage(format!(
                "`{input}` is not a link; give the whole link, or the code with --server"
            ))
        })?;
        return Ok(Place::Share(Target {
            server: server.clone(),
            code: input.to_owned(),
            key: None,
        }));
    };

    let mut segments = url.path_segments().into_iter().flatten();
    let (is_request, code) = match (segments.next(), segments.next(), segments.next()) {
        (Some(place @ ("s" | "r")), Some(code), None) if !code.is_empty() => {
            (place == "r", code.to_owned())
        }
        _ => {
            return Err(Error::Usage(format!(
                "`{input}` is not a share link; those look like https://host/s/CODE"
            )));
        }
    };
    let mut server = url.clone();
    server.set_path("/");
    server.set_query(None);
    server.set_fragment(None);
    if is_request {
        return Ok(Place::Request(Request { server, code }));
    }
    let key = url
        .fragment()
        .filter(|fragment| !fragment.is_empty() && !points_at_lines(fragment))
        .map(|fragment| {
            ShareKey::parse(fragment).map_err(|_| {
                Error::Usage(
                    "the part of the link after `#` is not a key; was it cut off?".to_owned(),
                )
            })
        })
        .transpose()?;
    Ok(Place::Share(Target { server, code, key }))
}

/// Whether `fragment` is one the share page writes to point at lines, `L10`,
/// `L10-L20` or `F2-L10`, rather than a key.
fn points_at_lines(fragment: &str) -> bool {
    let number = |text: &str, letter: char| {
        let digits = text.strip_prefix(letter).unwrap_or_default();
        !digits.is_empty() && digits.len() < 8 && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let lines = match fragment.split_once('-') {
        Some((file, lines)) if number(file, 'F') => lines,
        _ => fragment,
    };
    lines.split('-').count() <= 2 && lines.split('-').all(|line| number(line, 'L'))
}

/// Reads `input` as a share's link, or as its code on `server`.
///
/// # Errors
///
/// As [`place`], and for a request link, which has nothing to fetch.
pub fn parse(input: &str, server: Option<&Url>) -> Result<Target> {
    match place(input, server)? {
        Place::Share(target) => Ok(target),
        Place::Request(_) => Err(Error::Usage(format!(
            "`{input}` asks for files and has none to fetch; send to it with \
             `tess send --to {input} FILE...`"
        ))),
    }
}

/// Reads `input` as a request link, or as its code on `server`.
///
/// # Errors
///
/// As [`place`], and for a share's link, which takes no files.
pub fn request(input: &str, server: Option<&Url>) -> Result<Request> {
    match place(input, server)? {
        Place::Request(request) => Ok(request),
        // A code alone does not say which kind it is of.
        Place::Share(target) if Url::parse(input.trim()).is_err() => Ok(Request {
            server: target.server,
            code: target.code,
        }),
        Place::Share(_) => Err(Error::Usage(format!(
            "`{input}` is a share, not a request link; those look like https://host/r/CODE"
        ))),
    }
}

/// An instance as a person names it: a whole URL, or only its host, which
/// means HTTPS.
///
/// # Errors
///
/// When it is neither.
pub fn instance(text: &str) -> Result<Url> {
    let text = text.trim();
    let written = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    Url::parse(&written)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some())
        .ok_or_else(|| {
            Error::Usage(format!(
                "`{text}` is not an instance; give its address, like share.example.com"
            ))
        })
}

/// The link to a share, with its key after `#` when there is one to carry.
#[must_use]
pub fn to_share(server: &Url, code: &str, key: Option<&ShareKey>) -> String {
    let mut link = server.clone();
    link.set_path(&format!("/s/{code}"));
    link.set_query(None);
    link.set_fragment(key.map(ShareKey::encode).as_deref());
    link.to_string()
}

/// The link to a request, to hand to whoever should answer it.
#[must_use]
pub fn to_request(server: &Url, code: &str) -> String {
    let mut link = server.clone();
    link.set_path(&format!("/r/{code}"));
    link.set_query(None);
    link.set_fragment(None);
    link.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_link_is_told_from_a_share() {
        let link = "https://files.example/r/H3GBBRCT";
        let asked = request(link, None).expect("a request");
        assert_eq!(asked.code, "H3GBBRCT");
        assert_eq!(to_request(&asked.server, &asked.code), link);
        let refusal = parse(link, None).expect_err("nothing to fetch");
        assert!(refusal.to_string().contains("send --to"), "{refusal}");
        assert!(request("https://files.example/s/0ZPQ4M7K", None).is_err());

        let server = Url::parse("https://files.example").expect("a url");
        let bare = request("H3GBBRCT", Some(&server)).expect("a code");
        assert_eq!(bare.code, "H3GBBRCT");
    }

    #[test]
    fn an_instance_can_be_named_by_its_host() {
        let read = |text| instance(text).expect(text).to_string();
        assert_eq!(read("share.example.com"), "https://share.example.com/");
        assert_eq!(
            read("share.example.com:8443"),
            "https://share.example.com:8443/"
        );
        assert_eq!(read("http://localhost:3000"), "http://localhost:3000/");
        assert_eq!(
            read(" https://share.example.com/ "),
            "https://share.example.com/"
        );
        assert!(instance("ftp://share.example.com").is_err());
        assert!(instance("").is_err());
    }

    const KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc";

    #[test]
    fn a_whole_link_gives_the_server_the_code_and_the_key() {
        let target = parse(&format!("https://files.example/s/0ZPQ4M7K#{KEY}"), None).unwrap();
        assert_eq!(target.server.as_str(), "https://files.example/");
        assert_eq!(target.code, "0ZPQ4M7K");
        assert_eq!(target.key.unwrap().encode(), KEY);
    }

    #[test]
    fn a_link_round_trips() {
        let server = Url::parse("http://127.0.0.1:12923").unwrap();
        let key = ShareKey::parse(KEY).unwrap();
        let link = to_share(&server, "0ZPQ4M7K", Some(&key));
        assert_eq!(link, format!("http://127.0.0.1:12923/s/0ZPQ4M7K#{KEY}"));
        assert_eq!(parse(&link, None).unwrap().key.unwrap().encode(), KEY);
    }

    #[test]
    fn a_bare_code_needs_a_server() {
        assert!(matches!(parse("0ZPQ4M7K", None), Err(Error::Usage(_))));
        let server = Url::parse("https://files.example").unwrap();
        let target = parse("0ZPQ4M7K", Some(&server)).unwrap();
        assert_eq!(target.code, "0ZPQ4M7K");
        assert!(target.key.is_none());
    }

    #[test]
    fn a_cut_off_key_is_said_to_be_one() {
        let refusal = parse("https://files.example/s/0ZPQ4M7K#BwcHBwcH", None).unwrap_err();
        assert!(refusal.to_string().contains("cut off"), "{refusal}");
    }

    #[test]
    fn a_link_to_some_lines_is_a_link_to_the_share() {
        for end in ["#L10", "#L10-L20", "#F2-L10-L20", "?lines=10-20"] {
            let target = parse(&format!("https://files.example/s/0ZPQ4M7K{end}"), None).unwrap();
            assert_eq!(target.code, "0ZPQ4M7K", "{end}");
            assert!(target.key.is_none(), "{end}");
        }
        let link = format!("https://files.example/s/0ZPQ4M7K?lines=10-20#{KEY}");
        assert_eq!(parse(&link, None).unwrap().key.unwrap().encode(), KEY);
        assert!(parse("https://files.example/s/0ZPQ4M7K#L10-", None).is_err());
    }

    #[test]
    fn a_link_that_is_not_a_share_is_refused() {
        assert!(parse("https://files.example/admin", None).is_err());
    }
}
