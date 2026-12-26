// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Rust identifiers for the generated case list: its section, its cases, and the paths it names in the suite.

/// Rust's keywords that are never identifiers and cannot be raw, or that a raw identifier would make awkward as a test's name: the strict and reserved keywords, with edition 2024's `gen`.
const KEYWORDS: [&str; 52] = [
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// `text` as a Rust identifier: lower case, with `_` for anything else, a leading `_` before a digit, and a trailing `_` while it is empty, `_` or a keyword.
pub(crate) fn identifier(text: &str) -> String {
    let mut identifier = String::with_capacity(text.len() + 2);
    if text.starts_with(|character: char| character.is_ascii_digit()) {
        identifier.push('_');
    }
    identifier.extend(text.chars().map(|character| {
        if character.is_ascii_alphanumeric() {
            character.to_ascii_lowercase()
        } else {
            '_'
        }
    }));
    while identifier.is_empty() || identifier == "_" || KEYWORDS.contains(&identifier.as_str()) {
        identifier.push('_');
    }
    identifier
}

/// The file's case identifier: its path without the extension, as an identifier.
pub(crate) fn file_identifier(path: &str) -> String {
    let (directory, name) = path
        .rsplit_once('/')
        .map_or(("", path), |(directory, name)| (directory, name));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    identifier(format!("{directory}/{stem}").trim_start_matches('/'))
}

/// Whether `text` is a Rust identifier, in ASCII, and not a keyword.
pub(crate) fn is_identifier(text: &str) -> bool {
    text.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
        && text != "_"
        && !KEYWORDS.contains(&text)
}

#[cfg(test)]
mod tests {
    use super::{KEYWORDS, file_identifier, identifier, is_identifier};

    #[test]
    fn names_cases_by_path() {
        assert_eq!(identifier("hpack-test-case"), "hpack_test_case");
        assert_eq!(file_identifier("nghttp2/story_00.json"), "nghttp2_story_00");
        assert_eq!(
            file_identifier("raw-data/story_31.json"),
            "raw_data_story_31"
        );
        assert_eq!(file_identifier("Story.Final.json"), "story_final");
        assert_eq!(file_identifier("00"), "_00");
        assert_eq!(file_identifier("a/b/C"), "a_b_c");
        assert_eq!(file_identifier("é.txt"), "__");
    }

    #[test]
    fn makes_awkward_names_identifiers() {
        assert_eq!(identifier(""), "__");
        assert_eq!(identifier("_"), "__");
        assert_eq!(file_identifier(".json"), "__");
        assert_eq!(identifier("fn"), "fn_");
        assert_eq!(identifier("Self"), "self_");
        assert_eq!(identifier("gen"), "gen_");
        assert_eq!(identifier("union"), "union");
        for keyword in KEYWORDS {
            let identifier = identifier(keyword);
            assert!(is_identifier(&identifier), "{keyword} is {identifier}");
        }
    }

    #[test]
    fn recognises_identifiers() {
        assert!(is_identifier("stories"));
        assert!(is_identifier("_0"));
        assert!(is_identifier("Stories"));
        assert!(!is_identifier(""));
        assert!(!is_identifier("_"));
        assert!(!is_identifier("0a"));
        assert!(!is_identifier("a-b"));
        assert!(!is_identifier("é"));
        assert!(!is_identifier("self"));
        assert!(!is_identifier("Self"));
    }
}
