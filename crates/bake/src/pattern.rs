// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// Whether `path`, `/`-separated, matches `pattern`: `*` matches any part of one component, and a `**` component any number of components.
pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    components(
        &pattern.split('/').collect::<Vec<_>>(),
        &path.split('/').collect::<Vec<_>>(),
    )
}

fn components(pattern: &[&str], path: &[&str]) -> bool {
    match (pattern.split_first(), path.split_first()) {
        (None, None) => true,
        (Some((&"**", rest)), _) => {
            components(rest, path)
                || path
                    .split_first()
                    .is_some_and(|(_, tail)| components(pattern, tail))
        }
        (Some((pattern, rest)), Some((component, tail))) => {
            component_matches(pattern, component) && components(rest, tail)
        }
        _ => false,
    }
}

fn component_matches(pattern: &str, component: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == component,
        Some((prefix, rest)) => component.strip_prefix(prefix).is_some_and(|remainder| {
            remainder
                .char_indices()
                .map(|(index, _)| index)
                .chain([remainder.len()])
                .any(|index| component_matches(rest, &remainder[index..]))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn matches_components_and_wildcards() {
        assert!(matches("LICENSE", "LICENSE"));
        assert!(!matches("LICENSE", "README"));
        assert!(matches("*/story_*.json", "nghttp2/story_00.json"));
        assert!(!matches("*/story_*.json", "story_00.json"));
        assert!(!matches("*/story_*.json", "a/b/story_00.json"));
        assert!(!matches("*/story_*.json", "nghttp2/story_00.yaml"));
        assert!(matches("**/*.json", "story_00.json"));
        assert!(matches("**/*.json", "a/b/story_00.json"));
        assert!(!matches("**/*.json", "a/b/story_00.yaml"));
        assert!(matches("a/**", "a/b/c"));
        assert!(matches("*", "é"));
        assert!(matches("*é*", "aéb"));
        assert!(!matches("a", "a/b"));
    }
}
