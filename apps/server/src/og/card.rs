//! The built-in card: the share page's own panel, drawn as a picture.
//!
//! # What it is modelled on
//!
//! The page the link opens, in its dark colours: a raised layer with the kind of file, its name
//! and one line of facts, over a lower one with what goes with it. Whoever follows the link should
//! recognise what they saw in the chat. The values come from `globals.css`, `panel.tsx` and
//! `file-tile.tsx` in the web app, scaled up about two and a half times.
//!
//! # Why everything is so large
//!
//! A card is seen at about 400 pixels wide in a chat on a phone, a third of its size. The smallest
//! text here, a long snippet's, is 28 pixels, which is nine there.

use super::{HEIGHT, WIDTH, code::Snippet, escape};
use crate::api::preview::{Card, Preview};

/// The palette of the site's dark theme, as the hex this renderer takes.
mod ink {
    /// The page behind the panel: `--background`.
    pub(super) const PAGE: &str = "#111111";
    /// The lower layer: `--panel`.
    pub(super) const PANEL: &str = "#181818";
    /// Its edge: `--border`, over the panel.
    pub(super) const PANEL_EDGE: &str = "#1f1f1f";
    /// The upper layer: `--raised`.
    pub(super) const RAISED: &str = "#1f1f1f";
    /// Its edge: `--raised-border`.
    pub(super) const RAISED_EDGE: &str = "#252525";
    /// The square behind an icon: `--tile`.
    pub(super) const TILE: &str = "#292929";
    /// What is read first: `--foreground`.
    pub(super) const TEXT: &str = "#e5e5e5";
    /// Everything else: `--muted-foreground`.
    pub(super) const QUIET: &str = "#959595";
}

/// The card for `preview`, as the markup the renderer draws.
pub(super) fn markup(preview: &Preview, code: &str) -> String {
    let headline = preview.title();
    let said = preview.words();
    let (icon, facts, footer) = match &preview.card {
        // A note with a snippet has its own arrangement: the text is the picture.
        Card::Open {
            snippet: Some(snippet),
            chips,
            footer,
            ..
        } => {
            return panel(&note(headline, chips, snippet, said.and_more), footer, code);
        }
        Card::Open {
            label,
            chips,
            footer,
            ..
        } => {
            let icon = if *label == said.label_folder {
                icon::ARCHIVE
            } else if *label == said.label_note {
                icon::NOTE
            } else if *label == said.label_link {
                icon::LINK
            } else {
                // From the headline and nothing else. A title may stand where the file name was,
                // and what kind of file it hides is not this card's to add.
                icon::of_file(headline)
            };
            (icon, chips.join(" · "), footer.as_str())
        }
        Card::Sealed { chips, footer } => (icon::KEY, chips.join(" · "), footer.as_str()),
        Card::Locked => (icon::LOCK, said.locked_footer.to_owned(), ""),
        Card::Gone => (icon::MISSING, said.gone_footer.to_owned(), ""),
    };
    panel(&hero(icon, headline, &facts), footer, code)
}

/// The two layers, with `top` on the raised one.
fn panel(top: &str, footer: &str, code: &str) -> String {
    format!(
        r#"<div style="width:{WIDTH}px;height:{HEIGHT}px;background:{page};display:flex;padding:36px;color:{text};font-family:Geist">
  <div style="flex-grow:1;width:100%;display:flex;flex-direction:column;background:{base};border:2px solid {base_edge};border-radius:44px">
    <div style="position:relative;flex-grow:1;margin:-2px;display:flex;flex-direction:column;background:{raised};border:2px solid {raised_edge};border-radius:44px">
      {top}
    </div>
    <div style="height:104px;flex-shrink:0;display:flex;align-items:center;justify-content:space-between;gap:32px;padding:0 44px">
      <div style="display:flex;align-items:center;gap:20px;flex-shrink:0">{logo}<div style="font-family:Geist Mono;font-size:38px">{code}</div></div>
      <div style="font-size:32px;color:{quiet};text-align:right">{footer}</div>
    </div>
  </div>
</div>"#,
        page = ink::PAGE,
        text = ink::TEXT,
        base = ink::PANEL,
        base_edge = ink::PANEL_EDGE,
        raised = ink::RAISED,
        raised_edge = ink::RAISED_EDGE,
        quiet = ink::QUIET,
        logo = logo(),
        code = escape(code),
        footer = escape(&sentence(footer)),
    )
}

/// What a share without a snippet has on its upper layer: its tile, its name and its facts.
fn hero(icon: &str, headline: &str, facts: &str) -> String {
    let facts = if facts.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div style="font-size:38px;color:{quiet};text-align:center">{facts}</div>"#,
            quiet = ink::QUIET,
            facts = escape(facts),
        )
    };
    // No `text-wrap: balance`, which the page has: this renderer measures the balanced lines and
    // then leaves them on the left of the box. `line-clamp` alone clips without its ellipsis.
    format!(
        r#"<div style="flex-grow:1;display:flex;flex-direction:column;align-items:center;justify-content:center;padding:0 64px">
        {tile}
        <div style="width:100%;margin-top:30px;margin-bottom:12px;font-size:{size}px;line-height:1.2;letter-spacing:-0.02em;text-align:center;overflow-wrap:anywhere;line-clamp:2;overflow:hidden;text-overflow:ellipsis">{headline}</div>
        {facts}
      </div>"#,
        tile = tile(icon, 116),
        size = headline_size(headline),
        headline = escape(headline),
    )
}

/// How large to set a headline, so that a short one fills the card and a long one still fits.
///
/// Counted in columns, a wide character being two, because the renderer cannot be asked how wide
/// a line came out before it is drawn.
fn headline_size(headline: &str) -> u32 {
    let columns: usize = headline
        .chars()
        .map(|character| if character < '\u{1100}' { 1 } else { 2 })
        .sum();
    match columns {
        0..=24 => 76,
        25..=52 => 62,
        _ => 50,
    }
}

/// What a text share has on its upper layer: its name, then its first lines.
fn note(headline: &str, chips: &[String], snippet: &Snippet, and_more: &str) -> String {
    // "Plain Text" is what the highlighter calls having found no language, and says nothing.
    let plain = snippet.language == "Plain Text";
    let facts = std::iter::once(&snippet.language)
        .filter(|_| !plain)
        .chain(chips)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" · ");
    format!(
        r#"<div style="flex-grow:1;display:flex;flex-direction:column;gap:22px;padding:30px 44px 0">
        <div style="display:flex;align-items:center;gap:24px">
          {tile}
          <div style="flex-grow:1;flex-basis:0;min-width:0;font-size:44px;letter-spacing:-0.02em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">{headline}</div>
          <div style="flex-shrink:0;font-size:32px;color:{quiet}">{facts}</div>
        </div>
        {block}
      </div>"#,
        tile = tile(if plain { icon::NOTE } else { icon::CODE }, 72),
        headline = escape(headline),
        quiet = ink::QUIET,
        facts = escape(&facts),
        block = code_block(snippet, and_more),
    )
}

/// The first lines of a note, coloured, as a block of line boxes.
///
/// One `div` per line because takumi lays out with flexbox, where the newlines inside a `<pre>`
/// are whitespace and the whole snippet would come out as a single line running off the card.
fn code_block(snippet: &Snippet, and_more: &str) -> String {
    use std::fmt::Write as _;

    // A few lines at the size a full snippet needs would be lost on an empty card.
    let (size, height) = if snippet.lines.len() <= 5 {
        (38, 54)
    } else {
        (28, 37)
    };
    let mut lines = String::new();
    for line in &snippet.lines {
        let mut runs = String::new();
        for (colour, text) in &line.runs {
            // Spaces become non-breaking ones, so that the layout engine keeps every one of them.
            let text = escape(text).replace(' ', "\u{a0}");
            let _ = write!(runs, r#"<span style="color:{colour}">{text}</span>"#);
        }
        if runs.is_empty() {
            // A blank line still needs something in its box, or the lines below it move up.
            runs.push('\u{a0}');
        }
        // Indentation as padding: every character of the monospace faces is 0.6em wide, and this
        // renderer ignores the `ch` that would say so.
        let tenths = line.indent * 6;
        let _ = write!(
            lines,
            r#"<div style="height:{height}px;padding-left:{em}.{tenth}em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">{runs}</div>"#,
            em = tenths / 10,
            tenth = tenths % 10,
        );
    }
    if snippet.truncated {
        let _ = write!(
            lines,
            r#"<div style="height:{height}px;color:{quiet}">{and_more}</div>"#,
            quiet = ink::QUIET,
            and_more = escape(and_more),
        );
    }
    // The fallback is named: without it a character Geist Mono lacks would come from the first
    // proportional face that has it.
    format!(
        r#"<div style="display:flex;flex-direction:column;font-family:Geist Mono, DejaVu Sans Mono;font-size:{size}px;line-height:{height}px">{lines}</div>"#
    )
}

/// An icon in its rounded square, `size` pixels wide: the web app's `FileTile`.
///
/// Inline SVG, not an icon font or an image: takumi rasterises the subtree itself, so the card
/// still needs nothing outside the binary.
fn tile(shapes: &str, size: u32) -> String {
    format!(
        r#"<div style="width:{size}px;height:{size}px;flex-shrink:0;background:{tile};border-radius:{radius}px;display:flex;align-items:center;justify-content:center"><svg width="{drawn}" height="{drawn}" viewBox="0 0 24 24" fill="none" stroke="{text}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg></div>"#,
        tile = ink::TILE,
        text = ink::TEXT,
        radius = size / 3,
        drawn = size / 2,
    )
}

/// The ticket from the web app's `logo.tsx`, in one colour.
///
/// The slashes and the perforation are holes in the page's logo and painted in the ground's colour
/// here, which on a flat ground is the same thing.
fn logo() -> String {
    format!(
        r#"<svg width="60" height="60" viewBox="40 40 432 432"><g transform="rotate(-12 256 256)"><path fill="{text}" d="M92 160 H420 A28 28 0 0 1 448 188 V222 A34 34 0 0 0 448 290 V324 A28 28 0 0 1 420 352 H92 A28 28 0 0 1 64 324 V290 A34 34 0 0 0 64 222 V188 A28 28 0 0 1 92 160 Z"/><g fill="{ground}"><rect height="22" rx="8" width="16" x="332" y="175"/><rect height="22" rx="8" width="16" x="332" y="214"/><rect height="22" rx="8" width="16" x="332" y="253"/><rect height="22" rx="8" width="16" x="332" y="292"/><rect height="22" rx="8" width="16" x="332" y="331"/><path d="M118 304 L156 208 H186 L148 304 Z"/><path d="M170 304 L208 208 H238 L200 304 Z"/><path d="M222 304 L260 208 H290 L252 304 Z"/></g></g></svg>"#,
        text = ink::TEXT,
        ground = ink::PANEL,
    )
}

/// `text` with a capital first letter.
///
/// The phrases are written to follow a size in a chat client's description, and here they stand
/// alone. Only ASCII: no phrase in either language starts with an accented letter.
fn sentence(text: &str) -> String {
    let mut out = text.to_owned();
    if let Some(first) = out.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    out
}

/// The shapes inside each tile, on a 24-unit grid.
///
/// Tabler's, the set the web app uses, and the same one for the same thing: `MARKS` in
/// `file-tile.tsx`.
mod icon {
    /// `file-type-zip`, for several files too: they download as one.
    pub(super) const ARCHIVE: &str = r#"<path d="M14 3v4a1 1 0 0 0 1 1h4"/><path d="M5 12v-7a2 2 0 0 1 2 -2h7l5 5v4"/><path d="M16 18h1.5a1.5 1.5 0 0 0 0 -3h-1.5v6"/><path d="M12 15v6"/><path d="M5 15h3l-3 6h3"/>"#;
    /// `wave-sine`.
    const AUDIO: &str = r#"<path d="M21 12h-2c-.894 0 -1.662 -.857 -1.761 -2c-.296 -3.45 -.749 -6 -2.749 -6s-2.5 3.582 -2.5 8s-.5 8 -2.5 8s-2.452 -2.547 -2.749 -6c-.1 -1.147 -.867 -2 -1.763 -2h-2"/>"#;
    /// `code`.
    pub(super) const CODE: &str =
        r#"<path d="M7 8l-4 4l4 4"/><path d="M17 8l4 4l-4 4"/><path d="M14 4l-4 16"/>"#;
    /// `file-text`.
    const DOCUMENT: &str = r#"<path d="M14 3v4a1 1 0 0 0 1 1h4"/><path d="M17 21h-10a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2h7l5 5v11a2 2 0 0 1 -2 2"/><path d="M9 9l1 0"/><path d="M9 13l6 0"/><path d="M9 17l6 0"/>"#;
    /// `photo`.
    const IMAGE: &str = r#"<path d="M15 8h.01"/><path d="M3 6a3 3 0 0 1 3 -3h12a3 3 0 0 1 3 3v12a3 3 0 0 1 -3 3h-12a3 3 0 0 1 -3 -3v-12"/><path d="M3 16l5 -5c.928 -.893 2.072 -.893 3 0l5 5"/><path d="M14 14l1 -1c.928 -.893 2.072 -.893 3 0l3 3"/>"#;
    /// `key`. Not the padlock: a sealed share has no password. What opens it is the key at the end
    /// of its link.
    pub(super) const KEY: &str = r#"<path d="M16.555 3.843l3.602 3.602a2.877 2.877 0 0 1 0 4.069l-2.643 2.643a2.877 2.877 0 0 1 -4.069 0l-.301 -.301l-6.558 6.558a2 2 0 0 1 -1.239 .578l-.175 .008h-1.172a1 1 0 0 1 -.993 -.883l-.007 -.117v-1.172a2 2 0 0 1 .467 -1.284l.119 -.13l.414 -.414h2v-2h2v-2l2.144 -2.144l-.301 -.301a2.877 2.877 0 0 1 0 -4.069l2.643 -2.643a2.877 2.877 0 0 1 4.069 0"/><path d="M15 9h.01"/>"#;
    /// `link`.
    pub(super) const LINK: &str = r#"<path d="M9 15l6 -6"/><path d="M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464"/><path d="M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463"/>"#;
    /// `lock`.
    pub(super) const LOCK: &str = r#"<path d="M5 13a2 2 0 0 1 2 -2h10a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-6"/><path d="M11 16a1 1 0 1 0 2 0a1 1 0 0 0 -2 0"/><path d="M8 11v-4a4 4 0 1 1 8 0v4"/>"#;
    /// `unlink`.
    pub(super) const MISSING: &str = r#"<path d="M17 22v-2"/><path d="M9 15l6 -6"/><path d="M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464"/><path d="M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463"/><path d="M20 17h2"/><path d="M2 7h2"/><path d="M7 2v2"/>"#;
    /// `align-left`.
    pub(super) const NOTE: &str =
        r#"<path d="M4 6l16 0"/><path d="M4 12l10 0"/><path d="M4 18l14 0"/>"#;
    /// `file`.
    const OTHER: &str = r#"<path d="M14 3v4a1 1 0 0 0 1 1h4"/><path d="M17 21h-10a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2h7l5 5v11a2 2 0 0 1 -2 2"/>"#;
    /// `file-type-pdf`.
    const PDF: &str = r#"<path d="M14 3v4a1 1 0 0 0 1 1h4"/><path d="M5 12v-7a2 2 0 0 1 2 -2h7l5 5v4"/><path d="M5 18h1.5a1.5 1.5 0 0 0 0 -3h-1.5v6"/><path d="M17 18h2"/><path d="M20 15h-3v6"/><path d="M11 15v6h1a2 2 0 0 0 2 -2v-2a2 2 0 0 0 -2 -2h-1"/>"#;
    /// `table`.
    const TABLE: &str = r#"<path d="M3 5a2 2 0 0 1 2 -2h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14"/><path d="M3 10h18"/><path d="M10 3v18"/>"#;
    /// `video`.
    const VIDEO: &str = r#"<path d="M15 10l4.553 -2.276a1 1 0 0 1 1.447 .894v6.764a1 1 0 0 1 -1.447 .894l-4.553 -2.276v-4"/><path d="M3 8a2 2 0 0 1 2 -2h8a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2l0 -8"/>"#;

    /// The icon for a file of this name, by its extension.
    ///
    /// The same extensions as the web app's `file-kind.ts`, so the card and the page it links to
    /// show the same file the same way.
    pub(super) fn of_file(name: &str) -> &'static str {
        // A name without a dot is compared whole, after a slash: `/dockerfile`
        let extension = name
            .rsplit_once('.')
            .map_or_else(|| format!("/{name}"), |(_, extension)| extension.to_owned())
            .to_ascii_lowercase();
        match extension.as_str() {
            "pdf" => PDF,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" => ARCHIVE,
            "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "oga" | "opus" | "weba" | "aiff"
            | "mid" => AUDIO,
            "text" | "c" | "cpp" | "cc" | "cxx" | "c++" | "h" | "hh" | "hpp" | "hxx" | "ipp"
            | "cs" | "csx" | "css" | "dart" | "diff" | "patch" | "dockerfile" | "/dockerfile"
            | "containerfile" | "/containerfile" | "env" | "envrc" | "flaskenv" | "ex" | "exs"
            | "go" | "graphql" | "gql" | "graphqls" | "html" | "htm" | "xhtml" | "ini" | "cfg"
            | "conf" | "properties" | "service" | "timer" | "socket" | "desktop"
            | "editorconfig" | "gitconfig" | "gitmodules" | "npmrc" | "pylintrc" | "java"
            | "js" | "mjs" | "cjs" | "json" | "jsonc" | "json5" | "jsonl" | "ndjson"
            | "geojson" | "webmanifest" | "har" | "babelrc" | "eslintrc" | "prettierrc"
            | "swcrc" | "jsx" | "kt" | "kts" | "log" | "lua" | "mk" | "mak" | "make"
            | "/makefile" | "/gnumakefile" | "markdown" | "mdown" | "mdx" | "mmd" | "mermaid"
            | "nix" | "pl" | "pm" | "php" | "phtml" | "ps1" | "psm1" | "psd1" | "py" | "pyi"
            | "pyw" | "r" | "rprofile" | "rb" | "rake" | "gemspec" | "/gemfile" | "/rakefile"
            | "/podfile" | "/fastfile" | "/vagrantfile" | "/brewfile" | "/guardfile" | "ru"
            | "rs" | "scala" | "sbt" | "sc" | "scss" | "sh" | "bash" | "zsh" | "ksh" | "fish"
            | "bashrc" | "bash_profile" | "bash_aliases" | "bash_logout" | "profile" | "zshrc"
            | "zshenv" | "zprofile" | "zlogin" | "/pkgbuild" | "sql" | "svelte" | "swift"
            | "tf" | "tfvars" | "hcl" | "toml" | "/pipfile" | "tsx" | "ts" | "mts" | "cts"
            | "vue" | "xml" | "xsd" | "xsl" | "xslt" | "rss" | "atom" | "plist" | "xaml"
            | "csproj" | "fsproj" | "vbproj" | "props" | "targets" | "resx" | "wsdl" | "yaml"
            | "yml" | "clang-format" | "clang-tidy" | "yamllint" => CODE,
            "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "pages" | "epub" | "ppt" | "pptx"
            | "odp" | "key" => DOCUMENT,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "svg" | "heic" | "heif"
            | "tif" | "tiff" | "psd" | "raw" | "dng" => IMAGE,
            "xls" | "xlsx" | "csv" | "tsv" | "ods" | "numbers" => TABLE,
            "mp4" | "m4v" | "webm" | "mov" | "mkv" | "ogv" | "avi" => VIDEO,
            _ => OTHER,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The card and the page have to agree, and a name with no extension, or one that only looks
    /// like it has one, is a plain file on both.
    #[test]
    fn a_file_has_the_icon_its_page_gives_it() {
        assert_eq!(icon::of_file("Trip.MP4"), icon::of_file("clip.webm"));
        assert_ne!(icon::of_file("report.pdf"), icon::of_file("report.docx"));
        for code in ["main.rs", "Program.cs", "main.tf", "Dockerfile", "a/b.vue"] {
            assert_eq!(icon::of_file(code), icon::of_file("app.js"), "{code}");
        }
        for plain in ["README", "log", "Minutes of 12.03", "backup.old"] {
            assert_eq!(icon::of_file(plain), icon::of_file(""), "{plain}");
        }
    }

    /// A wide character takes two columns, so forty of them are a long name and not a middling one.
    #[test]
    fn a_long_name_is_set_smaller() {
        assert!(headline_size("a.zip") > headline_size(&"a".repeat(40)));
        assert!(headline_size(&"a".repeat(40)) > headline_size(&"字".repeat(40)));
    }

    /// A name may not close the element it is drawn in.
    #[test]
    fn a_name_cannot_restructure_the_card() {
        let drawn = hero(icon::LOCK, "\"><div>.zip", "");

        assert!(drawn.contains("&quot;&gt;&lt;div&gt;.zip"), "{drawn}");
    }
}
