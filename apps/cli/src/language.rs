//! What language a note is in, going by its name, its `#!` line, then its text.
//!
//! The site answers the same question in `packages/upload/src/languages`. Both
//! read the three JSON files there: the languages, the rules that guess one,
//! and the examples the tests of both have to agree on. What is written twice
//! is only the few steps below.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

/// A language a note can be marked as.
#[derive(Debug, Deserialize)]
pub struct Language {
    /// What a share stores, such as `shellscript`.
    pub id: String,
    /// What people call it, such as `Shell`.
    pub label: String,
    /// Its files' extensions, without the dot, the usual one first.
    pub extensions: Vec<String>,
    /// What else other tools call it.
    #[serde(default)]
    names: Vec<String>,
    /// Whole file names, in lower case.
    #[serde(default)]
    files: Vec<String>,
    /// File names that may carry a suffix: `Dockerfile`, `Dockerfile.dev`.
    #[serde(default)]
    families: Vec<String>,
    /// What runs it, as a `#!` line names it, without a version.
    #[serde(default)]
    interpreters: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rule {
    id: String,
    /// Syntax valid only in this language; one match settles it.
    #[serde(default)]
    unique: Vec<Pattern>,
    /// Matched by at least half the lines, and `min_lines`: settles it as well.
    lines: Option<Pattern>,
    #[serde(default = "two")]
    min_lines: usize,
    #[serde(default)]
    hints: Vec<Pattern>,
    #[serde(default = "two")]
    min_hints: usize,
    /// Lines starting with `# ` mean something, and are not left out.
    #[serde(default)]
    whole_text: bool,
}

/// A language told apart from the one it extends: JSX from JavaScript.
#[derive(Deserialize)]
struct Upgrade {
    from: String,
    to: String,
    when: Pattern,
}

#[derive(Deserialize)]
struct Rules {
    rules: Vec<Rule>,
    upgrades: Vec<Upgrade>,
}

const fn two() -> usize {
    2
}

/// A pattern, compiled the first time it is asked something.
#[derive(Deserialize)]
#[serde(from = "String")]
struct Pattern {
    written: String,
    compiled: std::sync::OnceLock<Option<Regex>>,
}

impl From<String> for Pattern {
    fn from(written: String) -> Self {
        Self {
            written,
            compiled: std::sync::OnceLock::new(),
        }
    }
}

impl Pattern {
    fn is_match(&self, text: &str) -> bool {
        self.compiled
            .get_or_init(|| Regex::new(&as_rust(&self.written)).ok())
            .as_ref()
            .is_some_and(|regex| regex.is_match(text))
    }
}

// The files are part of the program and the tests read them, so a broken one
// never leaves the machine it was broken on.
static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../packages/upload/src/languages/languages.json"
    ))
    .unwrap_or_default()
});
static RULES: LazyLock<Rules> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../packages/upload/src/languages/rules.json"
    ))
    .unwrap_or(Rules {
        rules: Vec::new(),
        upgrades: Vec::new(),
    })
});

/// Read from the start of the text: enough to tell, and cheap at every key.
const SAMPLE_CHARS: usize = 16_384;
const MIN_CHARS_TO_GUESS: usize = 12;

/// Every language, plain text first and the rest by name.
#[must_use]
pub fn all() -> &'static [Language] {
    &LANGUAGES
}

fn which(is_it: impl Fn(&Language) -> bool) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| is_it(language))
}

fn has(values: &[String], value: &str) -> bool {
    values.iter().any(|known| known == value)
}

/// The language called `id` on the site.
#[must_use]
pub fn by_id(id: &str) -> Option<&'static Language> {
    which(|language| language.id == id)
}

/// The language a person means by `name`: its own name, another tool's, or
/// its extension.
#[must_use]
pub fn by_name(name: &str) -> Option<&'static Language> {
    let name = name.trim().to_lowercase();
    by_id(&name)
        .or_else(|| which(|language| has(&language.names, &name)))
        .or_else(|| which(|language| has(&language.extensions, &name)))
        .or_else(|| which(|language| language.label.to_lowercase() == name))
}

/// The language a file is in, going by its name or path alone: its whole name
/// (`Dockerfile`), its extension, or the name it is a variant of
/// (`.env.local`).
#[must_use]
pub fn by_path(path: &str) -> Option<&'static Language> {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let whole = which(|language| has(&language.files, &name) || has(&language.families, &name));
    if whole.is_some() {
        return whole;
    }
    let (stem, extension) = name.rsplit_once('.')?;
    if !stem.is_empty()
        && let Some(found) = which(|language| has(&language.extensions, extension))
    {
        return Some(found);
    }
    // `.env.local` is a variant of `.env`, whose own dot does not count
    let first = name.chars().next()?.len_utf8();
    let suffix = first + name.get(first..)?.find('.')?;
    let family = name.get(..suffix)?;
    which(|language| has(&language.families, family))
}

/// The language of a file, from the surest sign to the weakest: its name, its
/// `#!` line, then its text.
#[must_use]
pub fn recognize(name: &str, text: &str) -> Option<&'static Language> {
    by_path(name).or_else(|| detect(text))
}

/// The language `text` is in, or `None` when unsure.
#[must_use]
pub fn detect(text: &str) -> Option<&'static Language> {
    let text = text.trim();
    text.chars().nth(MIN_CHARS_TO_GUESS - 1)?;
    if let Some(named) = by_interpreter(text) {
        return Some(named);
    }
    if text.starts_with(['{', '[']) && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok() {
        return by_id("json");
    }
    let sample = Sample::of(text);
    let found = RULES
        .rules
        .iter()
        .find(|rule| sample.settles(rule))
        .or_else(|| sample.best_by_hints())?
        .id
        .as_str();
    let upgrade = RULES
        .upgrades
        .iter()
        .find(|upgrade| upgrade.from == found && upgrade.when.is_match(&sample.code));
    by_id(upgrade.map_or(found, |upgrade| &upgrade.to))
}

/// `#!/usr/bin/env -S python3.12 -u` names `python`.
fn by_interpreter(text: &str) -> Option<&'static Language> {
    let program = text
        .strip_prefix("#!")?
        .lines()
        .next()?
        .split_whitespace()
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='))?
        .to_lowercase();
    let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    which(|language| has(&language.interpreters, name))
}

struct Sample {
    text: String,
    /// The text without its `# ` lines: a comment is prose, and prose has the
    /// words of any language in it.
    code: String,
}

impl Sample {
    fn of(text: &str) -> Self {
        let text = text
            .chars()
            .take(SAMPLE_CHARS)
            .collect::<String>()
            .replace("\r\n", "\n");
        let code = text
            .split('\n')
            .filter(|line| !is_comment(line))
            .collect::<Vec<_>>()
            .join("\n");
        Self { text, code }
    }

    fn read_by(&self, rule: &Rule) -> &str {
        if rule.whole_text {
            &self.text
        } else {
            &self.code
        }
    }

    fn settles(&self, rule: &Rule) -> bool {
        if let Some(alike) = &rule.lines {
            let lines = self.code.split('\n').filter(|line| !line.trim().is_empty());
            let total = lines.clone().count();
            let count = lines.filter(|line| alike.is_match(line)).count();
            if count >= rule.min_lines && count * 2 >= total {
                return true;
            }
        }
        let text = self.read_by(rule);
        rule.unique.iter().any(|pattern| pattern.is_match(text))
    }

    /// On a tie the earlier one wins.
    fn best_by_hints(&self) -> Option<&'static Rule> {
        let mut best = None;
        let mut most = 0;
        for rule in &RULES.rules {
            let text = self.read_by(rule);
            let count = rule
                .hints
                .iter()
                .filter(|pattern| pattern.is_match(text))
                .count();
            if count >= rule.min_hints && count > most {
                best = Some(rule);
                most = count;
            }
        }
        best
    }
}

fn is_comment(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t']);
    let text = line.trim_start_matches('#');
    text.len() < line.len() && text.starts_with([' ', '\t'])
}

/// A pattern as JavaScript reads it, for this engine: there `\w`, `\d` and
/// `\b` know ASCII alone, and a `[` inside a class is only a `[`.
fn as_rust(pattern: &str) -> String {
    let mut written = String::with_capacity(pattern.len() + 16);
    let mut in_class = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match (chars.next(), in_class) {
                (Some('w'), true) => written.push_str("0-9A-Za-z_"),
                (Some('w'), false) => written.push_str("[0-9A-Za-z_]"),
                (Some('d'), true) => written.push_str("0-9"),
                (Some('d'), false) => written.push_str("[0-9]"),
                (Some('b'), false) => written.push_str(r"(?-u:\b)"),
                (Some(escaped), _) => written.extend(['\\', escaped]),
                (None, _) => written.push('\\'),
            },
            '[' if in_class => written.push_str(r"\["),
            '&' | '~' if in_class => written.extend(['\\', c]),
            '[' => {
                in_class = true;
                written.push(c);
            }
            ']' => {
                in_class = false;
                written.push(c);
            }
            _ => written.push(c),
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Named {
        name: String,
        language: Option<String>,
    }

    #[derive(Deserialize)]
    struct Written {
        text: String,
        language: Option<String>,
    }

    #[derive(Deserialize)]
    struct Examples {
        names: Vec<Named>,
        texts: Vec<Written>,
    }

    fn examples() -> Examples {
        serde_json::from_str(include_str!(
            "../../../packages/upload/src/languages/examples.json"
        ))
        .expect("the examples the site is tested with")
    }

    fn id(language: Option<&'static Language>) -> Option<&'static str> {
        language.map(|language| language.id.as_str())
    }

    #[test]
    fn every_pattern_reads_here_too() {
        let patterns = RULES.rules.iter().flat_map(|rule| {
            rule.unique
                .iter()
                .chain(&rule.hints)
                .chain(rule.lines.as_ref())
        });
        let mut count = 0;
        for pattern in patterns.chain(RULES.upgrades.iter().map(|upgrade| &upgrade.when)) {
            let regex = Regex::new(&as_rust(&pattern.written));
            assert!(regex.is_ok(), "{}: {regex:?}", pattern.written);
            count += 1;
        }
        assert!(count > 100, "{count} patterns");
        assert!(all().len() > 40);
    }

    #[test]
    fn names_are_read_as_the_site_reads_them() {
        for Named { name, language } in examples().names {
            assert_eq!(id(by_path(&name)), language.as_deref(), "{name}");
        }
    }

    #[test]
    fn texts_are_read_as_the_site_reads_them() {
        for Written { text, language } in examples().texts {
            assert_eq!(id(detect(&text)), language.as_deref(), "{text}");
        }
    }

    #[test]
    fn a_name_comes_before_the_text() {
        assert_eq!(
            id(recognize("notes.md", "fn main() { let mut a = 1; }")),
            Some("markdown")
        );
        assert_eq!(
            id(recognize("run", "#!/bin/sh\necho hello")),
            Some("shellscript")
        );
        assert_eq!(id(recognize("", "see you at noon tomorrow")), None);
    }

    #[test]
    fn a_language_goes_by_several_names() {
        for (name, language) in [
            ("rust", "rust"),
            ("rs", "rust"),
            ("PY", "python"),
            ("C++", "cpp"),
            ("bash", "shellscript"),
            ("txt", "plaintext"),
            ("plaintext", "plaintext"),
        ] {
            assert_eq!(id(by_name(name)), Some(language), "{name}");
        }
        assert_eq!(id(by_name("klingon")), None);
    }
}
