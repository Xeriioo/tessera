//! The picture a chat client shows for a pasted share link.
//!
//! # Why the server draws it
//!
//! What unfurls a link does not run JavaScript, so the picture has to exist as
//! bytes at a URL. That is why this is in Rust and not in the app:
//! see [`crate::api::preview`], which puts the tags pointing at it into the
//! page.
//!
//! # Why it is drawn per request and not cached
//!
//! Caching each card in the object store was the original plan, keyed by the
//! layout version, the font configuration and the share's own fields. Measured,
//! a card costs about **three milliseconds**, so the cache would be a store to
//! write, a key to get right and an invalidation to get wrong in exchange for
//! three milliseconds. The route already loads the share row to build the tags,
//! and drawing is the cheaper half of what it then does.
//!
//! It also buys something: the fields that move, such as how long is left and
//! how many retrievals remain, are correct every time they are looked at,
//! because there is no older copy to serve.
//!
//! # What it must not do
//!
//! The rules are [`crate::api::preview`]'s, enforced by sharing its decision
//! instead of repeating it. [`Card`] says what may be drawn; this module only
//! draws it. A locked share reaches here as [`Card::Locked`], carrying no file
//! name, no size and no file count, so there is nothing here to leak.
//!
//! Spending a retrieval is prevented the same way: the route reads the share
//! through [`preview::lookup`](crate::api::preview::lookup), which does not
//! count.
//!
//! # Why the layouts are HTML
//!
//! There will be a layout editor eventually, and one that edits the same source
//! the server renders cannot drift from it. A node tree built in Rust would
//! have meant inventing a format later and maintaining two implementations: the
//! preview in the browser and the real thing here.

pub mod cache;
mod card;
pub mod code;
pub mod layout;

use std::result::Result;

use takumi::{from_html, prelude::*, render, write_image};

use crate::api::preview::{Card, Preview};

/// The size every unfurler expects. 1200×630 is what Open Graph documents and
/// what Slack, Discord and Twitter all crop against.
pub const WIDTH: u32 = 1200;
/// See [`WIDTH`].
pub const HEIGHT: u32 = 630;

/// Which design the built-in card is on.
///
/// Part of every card's entity tag. The rest of the tag is what the card says,
/// so without this a crawler that saw a share before the design changed would be
/// told its old picture is still the current one. Raise it with any change to
/// the look of the card or to [`FACES`].
pub const DESIGN: u8 = 2;

/// Something went wrong drawing a card.
///
/// Its own type, not a variant of [`crate::error::Error`], because none
/// of these depend on the request. A card that will not draw means the layout
/// or the embedded fonts are wrong, and the caller's only sensible response is
/// to serve the page without a picture.
#[derive(Debug, thiserror::Error)]
pub enum CardError {
    /// An embedded face would not decode. A build problem.
    #[error("an embedded font will not decode: {0}")]
    Font(String),
    /// The layout would not parse.
    #[error("the card layout will not parse: {0}")]
    Layout(String),
    /// The image would not draw or encode.
    #[error("the card will not render: {0}")]
    Render(String),
}

/// The faces, decoded once.
///
/// Decoding is the expensive part of drawing a card, several times the cost of
/// the drawing itself, so this is built at startup and shared. Which faces and
/// why is recorded in `assets/fonts/README.md`.
pub struct Cards {
    fonts: Fonts,
}

impl std::fmt::Debug for Cards {
    /// `Fonts` is a decode cache with nothing printable in it, and the faces it
    /// holds are a compile-time constant, so the count is the only fact worth
    /// showing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cards")
            .field("faces", &FACES.len())
            .finish_non_exhaustive()
    }
}

/// The embedded fonts, in lookup order.
///
/// The site's own face first, so a mostly-Latin name looks as it does on the
/// page; each fallback covers what the ones before it do not. The names of the
/// families stay what they were, so a stored layout asking for `DejaVu Sans`
/// still gets it.
///
/// Named as well as embedded, because `GET /fonts/{name}` also serves
/// [`FACES`]. An editor rendering the same card in a browser needs the same
/// fonts in the same order, or its wrapping and glyphs differ from what this
/// server produces, which is exactly what the operator is checking.
pub const FACES: [(&str, &[u8]); 8] = [
    (
        "Geist.woff2",
        include_bytes!("../../assets/fonts/Geist.woff2"),
    ),
    (
        "DejaVuSans.woff2",
        include_bytes!("../../assets/fonts/DejaVuSans.woff2"),
    ),
    (
        "DejaVuSans-Bold.woff2",
        include_bytes!("../../assets/fonts/DejaVuSans-Bold.woff2"),
    ),
    (
        "DroidSansFallback.woff2",
        include_bytes!("../../assets/fonts/DroidSansFallback.woff2"),
    ),
    (
        "NotoSansKR-hangul.woff2",
        include_bytes!("../../assets/fonts/NotoSansKR-hangul.woff2"),
    ),
    (
        "NotoEmoji.woff2",
        include_bytes!("../../assets/fonts/NotoEmoji.woff2"),
    ),
    // Code is set in a monospace face, and not only because it looks right:
    // indentation on a card is drawn as padding measured in character widths,
    // a number only when every character is the same width.
    (
        "GeistMono.woff2",
        include_bytes!("../../assets/fonts/GeistMono.woff2"),
    ),
    (
        "DejaVuSansMono.woff2",
        include_bytes!("../../assets/fonts/DejaVuSansMono.woff2"),
    ),
];

impl Cards {
    /// Decodes the embedded faces.
    ///
    /// # Errors
    ///
    /// Returns [`CardError::Font`] if a face will not decode, which can only
    /// mean the embedded bytes are wrong: a build problem, not a runtime one.
    pub fn new() -> Result<Self, CardError> {
        let mut fonts = Fonts::default();
        for (_, face) in FACES {
            fonts
                .register(FontResource::new(face))
                .map_err(|error| CardError::Font(error.to_string()))?;
        }
        Ok(Self { fonts })
    }

    /// Draws `preview` for the share reached by `code`, as a PNG.
    ///
    /// # Errors
    ///
    /// Returns [`CardError`] if the layout will not parse or the image will not
    /// encode. Neither depends on the share, so both mean this module is broken
    /// and not the request.
    pub fn draw(&self, preview: &Preview, code: &str) -> Result<Vec<u8>, CardError> {
        self.draw_with(preview, code, "")
    }

    /// The same, with the operator's own layout if they have set one.
    ///
    /// A layout that no longer passes its own rules falls back to the built-in
    /// card and says so in the log. The rules can tighten after a layout was
    /// stored, and a card that is not the operator's design still tells the
    /// reader what the share is. An error on a stranger's screen tells them
    /// nothing.
    ///
    /// # Errors
    ///
    /// As [`Cards::draw`].
    pub fn draw_with(
        &self,
        preview: &Preview,
        code: &str,
        custom: &str,
    ) -> Result<Vec<u8>, CardError> {
        let markup = if custom.trim().is_empty() {
            card::markup(preview, code)
        } else if let Err(refused) = layout::check(custom) {
            tracing::warn!(%refused, "the configured card layout is no longer allowed; drawing the built-in one");
            card::markup(preview, code)
        } else {
            layout::fill(custom, &placeholder_values(preview, code))
        };
        let node = from_html(&markup, FromHtmlOptions::default())
            .map_err(|error| CardError::Layout(error.to_string()))?;
        let options = RenderOptions::builder()
            .viewport(Viewport::new((WIDTH, HEIGHT)))
            .node(node)
            .fonts(&self.fonts)
            .build();
        let image = render(options).map_err(|error| CardError::Render(error.to_string()))?;

        let mut out = Vec::new();
        write_image(&image, &mut out, OutputFormat::Png)
            .map_err(|error| CardError::Render(error.to_string()))?;
        Ok(out)
    }
}

/// What each placeholder is worth for this share.
///
/// Read off [`Card`], the same thing the built-in layout reads. A locked share
/// has no `size` and no `label` to give, so a layout asking for them gets
/// nothing: the discretion is in the value, not in the layout's manners.
fn placeholder_values<'a>(
    preview: &'a Preview,
    code: &'a str,
) -> std::collections::BTreeMap<&'static str, String> {
    let said = preview.words();
    let mut values = std::collections::BTreeMap::new();
    values.insert("code", code.to_owned());
    values.insert("title", preview.title().to_owned());

    match &preview.card {
        Card::Open {
            label,
            chips,
            footer,
            expires,
            snippet,
        } => {
            values.insert("label", (*label).to_owned());
            values.insert("size", chips.join(" · "));
            values.insert("footer", footer.clone());
            if let Some(when) = expires {
                values.insert("expires", when.clone());
            }
            if let Some(snippet) = snippet {
                values.insert("language", snippet.language.clone());
            }
        }
        Card::Sealed { chips, footer } => {
            values.insert("label", said.label_sealed.to_owned());
            values.insert("size", chips.join(" · "));
            values.insert("footer", footer.clone());
        }
        Card::Locked => {
            values.insert("label", said.label_locked.to_owned());
            values.insert("footer", said.locked_footer.to_owned());
        }
        Card::Gone => {
            values.insert("label", said.label_gone.to_owned());
            values.insert("footer", said.gone_footer.to_owned());
        }
    }
    values
}

/// What each placeholder is worth, reachable from the integration tests.
///
/// The rule it carries, that a locked share has no size to give, is worth
/// testing from outside this crate, where a test cannot reach a private
/// function and asserting on drawn pixels would test the renderer instead.
#[must_use]
pub fn placeholder_values_for_test(
    preview: &Preview,
    code: &str,
) -> std::collections::BTreeMap<&'static str, String> {
    placeholder_values(preview, code)
}

/// Escapes text going into the layout.
///
/// The same hole [`crate::api::preview`] escapes for, one parser along: the title and file name
/// came from whoever made the share and are spliced into HTML that `takumi` will parse. An
/// unescaped `"` ends the style attribute and the rest of the name becomes markup. On a picture
/// that is a broken card and not script execution, but a name may not restructure the layout.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::preview::{Preview, testing};

    /// Writes the cards out so a person can look at them. Ignored by default,
    /// since it checks nothing and only produces something to judge.
    #[test]
    #[ignore = "draws the cards to /tmp for a person to look at"]
    fn draw_the_cards() {
        use crate::db::repository::share::{
            Content, Encryption, FilePart, ShareKind, StorageLocation,
        };

        let cards = Cards::new().expect("the fonts");
        let content = Content::Files(vec![FilePart {
            item: None,
            contributor: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            id: "file".to_owned(),
            has_preview: false,
            segments: Vec::new(),
            filename: Some("Q3-2026-finance-and-operations-review.pdf".to_owned()),
            content_type: None,
            detected_type: None,
            sealed_name: None,
            scan: None,
            size_bytes: 26_000_000,
            storage: StorageLocation::Inline,
        }]);
        let now = time::OffsetDateTime::now_utc();

        let base = testing::share(ShareKind::Text);
        let note = Preview::of(&base, &content, now, crate::config::Language::En).with_snippet(
            "export function withAuth(handler: Handler) {\n  return async (req: Request) => {\n    const token = req.headers.get(\"authorization\");\n    if (!token) return new Response(\"Unauthorized\", { status: 401 });\n\n    const session = await verifySession(token);\n    return handler(req, session);\n  };\n}\n\nexport default withAuth;\n",
            Some("ts"),
        );

        let file = testing::share(ShareKind::File);
        let locked = crate::db::repository::share::Share {
            password_hash: Some("x".to_owned()),
            ..testing::share(ShareKind::File)
        };
        let sealed = crate::db::repository::share::Share {
            encryption: Some(Encryption::Link),
            ..testing::share(ShareKind::File)
        };
        let gone = crate::db::repository::share::Share {
            disabled_at: Some(now),
            ..testing::share(ShareKind::File)
        };
        let of = |share| Preview::of(share, &content, now, crate::config::Language::En);

        for (name, preview) in [
            ("note", note),
            ("file", of(&file)),
            ("locked", of(&locked)),
            ("sealed", of(&sealed)),
            ("gone", of(&gone)),
        ] {
            let png = cards.draw(&preview, "K3P9XQ2M").expect("a card");
            std::fs::write(format!("/tmp/card-{name}.png"), png).expect("write");
            println!("wrote /tmp/card-{name}.png");
        }
    }
}
