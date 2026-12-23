//! A note in colours, for reading it in a terminal.
//!
//! In the terminal's own sixteen colours, which its owner chose to be legible
//! on their background, rather than a theme's.

use std::{
    fmt::Write as _,
    sync::LazyLock,
    time::{Duration, Instant},
};

use anstyle::{AnsiColor, Color, Style};
use syntect::{
    parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet},
    util::LinesWithEndings,
};

use crate::language;

/// Someone waits for this in front of a prompt. What has no colours by then is
/// printed without any.
const PATIENCE: Duration = Duration::from_secs(2);
/// Minified code takes a parser seconds, and nobody reads its colours.
const MAX_LINE: usize = 2000;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

const fn colour(colour: AnsiColor) -> Style {
    Style::new().fg_color(Some(Color::Ansi(colour)))
}

/// The first that starts a scope gives its style, so the exceptions are first.
static STYLES: LazyLock<Vec<(Scope, Style)>> = LazyLock::new(|| {
    let blue = colour(AnsiColor::Blue);
    let cyan = colour(AnsiColor::Cyan);
    let green = colour(AnsiColor::Green);
    let magenta = colour(AnsiColor::Magenta);
    let red = colour(AnsiColor::Red);
    let yellow = colour(AnsiColor::Yellow);
    [
        ("comment", Style::new().dimmed()),
        ("markup.inserted", green),
        ("markup.deleted", red),
        ("markup.heading", blue.bold()),
        ("markup.bold", Style::new().bold()),
        ("markup.italic", Style::new().italic()),
        ("markup.raw", green),
        ("meta.diff.range", cyan),
        ("meta.diff.header", Style::new().bold()),
        ("string", green),
        ("constant.character.escape", cyan),
        ("constant", yellow),
        ("keyword.operator", Style::new()),
        ("keyword", magenta),
        ("storage.type.numeric", yellow),
        ("storage", magenta),
        ("entity.name.function", blue),
        ("support.function", blue),
        ("variable.function", blue),
        ("entity.name.tag", blue),
        ("entity.other.attribute-name", cyan),
        ("entity.name", cyan),
        ("support.type", cyan),
        ("support.class", cyan),
        ("variable.language", magenta),
    ]
    .into_iter()
    .filter_map(|(scope, style)| Some((Scope::new(scope).ok()?, style)))
    .collect()
});

/// `text` for a terminal, coloured as `language` when its syntax is known.
///
/// Whatever else could steer the terminal is shown instead of sent: a note may
/// come from anyone, and an escape sequence can rewrite what is on the screen
/// or put text on the clipboard.
#[must_use]
pub fn for_terminal(text: &str, language: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    match language.and_then(syntax_of) {
        Some(syntax) => coloured(text, syntax, &mut out),
        None => visible(text, &mut out),
    }
    if !out.is_empty() && !text.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn syntax_of(language: &str) -> Option<&'static SyntaxReference> {
    let extensions = match language {
        "plaintext" => return None,
        // The same syntax reads both here
        "jsx" => vec!["tsx"],
        _ => language::by_id(language)?
            .extensions
            .iter()
            .map(String::as_str)
            .collect(),
    };
    extensions
        .into_iter()
        .find_map(|extension| SYNTAXES.find_syntax_by_extension(extension))
        .or_else(|| SYNTAXES.find_syntax_by_token(language))
}

fn coloured(text: &str, syntax: &SyntaxReference, out: &mut String) {
    let started = Instant::now();
    let mut state = ParseState::new(syntax);
    let mut scopes = ScopeStack::new();
    let mut given_up = false;
    for line in LinesWithEndings::from(text) {
        given_up |= started.elapsed() > PATIENCE;
        let changes = if given_up || line.len() > MAX_LINE {
            None
        } else {
            state.parse_line(line, &SYNTAXES).ok()
        };
        let Some(changes) = changes else {
            visible(line, out);
            continue;
        };
        let mut at = 0;
        for (place, change) in changes {
            piece(line.get(at..place).unwrap_or_default(), &scopes, out);
            at = place;
            if scopes.apply(&change).is_err() {
                given_up = true;
            }
        }
        piece(line.get(at..).unwrap_or_default(), &scopes, out);
    }
}

/// Part of a line, all under the same scopes.
fn piece(text: &str, scopes: &ScopeStack, out: &mut String) {
    let style = scopes
        .as_slice()
        .iter()
        .rev()
        .find_map(|scope| {
            STYLES
                .iter()
                .find(|(prefix, _)| prefix.is_prefix_of(*scope))
        })
        .map_or_else(Style::new, |(_, style)| *style);
    // A pager or a selection handles a line at a time, so no style spans two
    let (words, end) = text
        .strip_suffix('\n')
        .map_or((text, ""), |words| (words, "\n"));
    if words.trim().is_empty() || style.is_plain() {
        visible(words, out);
    } else {
        let _ = write!(out, "{style}");
        visible(words, out);
        let _ = write!(out, "{style:#}");
    }
    out.push_str(end);
}

/// Control characters as the symbols that stand for them.
fn visible(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\n' | '\t' => out.push(c),
            // Half of a line end from Windows, which shows as nothing
            '\r' => {}
            '\u{7f}' => out.push('␡'),
            c if c.is_ascii_control() => {
                out.push(char::from_u32(0x2400 + u32::from(c)).unwrap_or('\u{fffd}'));
            }
            c if c.is_control() => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the colours, as a terminal would show it.
    fn shown(text: &str) -> String {
        anstream::adapter::strip_str(text).to_string()
    }

    #[test]
    fn code_is_coloured_and_says_the_same() {
        let code = "// a note\nfn main() {\n\tlet name = \"Ada\";\n}\n";
        let out = for_terminal(code, Some("rust"));
        assert_eq!(shown(&out), code);
        assert!(out.contains("\u{1b}[32m"), "a string in green: {out:?}");
        assert!(
            out.lines()
                .all(|line| !line.contains("\u{1b}[") || line.trim_end().contains("\u{1b}[0m")),
            "every line closes what it opens: {out:?}"
        );
        let diff = for_terminal("--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new\n", Some("diff"));
        assert!(
            diff.contains("\u{1b}[31m") && diff.contains("\u{1b}[32m"),
            "{diff:?}"
        );
    }

    #[test]
    fn a_note_cannot_steer_the_terminal() {
        let nasty = "a\u{1b}]52;c;aGk=\u{7}b\u{9b}2Jc\r\n";
        for language in [None, Some("plaintext"), Some("rust"), Some("klingon")] {
            let out = for_terminal(nasty, language);
            let sent = shown(&out);
            assert!(sent.contains("␛]52;c;aGk=␇"), "{sent:?}");
            assert!(
                !sent.contains(['\u{1b}', '\u{7}', '\u{9b}', '\r']),
                "{sent:?}"
            );
        }
    }

    #[test]
    fn a_last_line_is_ended_for_the_prompt() {
        assert_eq!(for_terminal("hi", None), "hi\n");
        assert_eq!(for_terminal("", None), "");
    }

    /// The syntaxes that `two-face` does not carry. One that disappears from
    /// this list can be taken off it.
    #[test]
    fn nearly_every_language_has_a_syntax() {
        let without: Vec<_> = language::all()
            .iter()
            .map(|language| language.id.as_str())
            .filter(|id| syntax_of(id).is_none())
            .collect();
        assert_eq!(without, ["plaintext", "mermaid", "powershell"]);
    }
}
