//! The languages a note can be marked as.
//!
//! The clients have the whole table, `packages/upload/src/languages`, and do
//! the recognising. The server only needs what a note is saved as, which also
//! finds its syntax for the card. The table is not in reach of an image build,
//! so this is written out and a test holds it to the table.

/// What a note in `language` is saved as, without the dot. `None` for plain
/// text, and for a language from a client that knows more of them.
#[must_use]
pub fn extension_of(language: &str) -> Option<&'static str> {
    Some(match language {
        "c" => "c",
        "cpp" => "cpp",
        "csharp" => "cs",
        "css" => "css",
        "dart" => "dart",
        "diff" => "diff",
        "dockerfile" => "dockerfile",
        "dotenv" => "env",
        "elixir" => "ex",
        "go" => "go",
        "graphql" => "graphql",
        "html" => "html",
        "ini" => "ini",
        "java" => "java",
        "javascript" => "js",
        "json" => "json",
        "jsx" => "jsx",
        "kotlin" => "kt",
        "log" => "log",
        "lua" => "lua",
        "makefile" => "mk",
        "markdown" => "md",
        "mermaid" => "mmd",
        "nix" => "nix",
        "perl" => "pl",
        "php" => "php",
        "powershell" => "ps1",
        "python" => "py",
        "r" => "r",
        "ruby" => "rb",
        "rust" => "rs",
        "scala" => "scala",
        "scss" => "scss",
        "shellscript" => "sh",
        "sql" => "sql",
        "svelte" => "svelte",
        "svg" => "svg",
        "swift" => "swift",
        "terraform" => "tf",
        "toml" => "toml",
        "tsx" => "tsx",
        "typescript" => "ts",
        "vue" => "vue",
        "xml" => "xml",
        "yaml" => "yaml",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_of_the_clients_has_its_extension() {
        let table: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../packages/upload/src/languages/languages.json"
        ))
        .expect("the clients' table");
        let languages = table.as_array().expect("a list");
        assert!(languages.len() > 40);
        for language in languages {
            let id = language["id"].as_str().expect("a name");
            let expected = language["extensions"][0].as_str().expect("an extension");
            assert_eq!(extension_of(id).unwrap_or("txt"), expected, "{id}");
        }
    }
}
