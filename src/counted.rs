// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// `count` and the noun counted, singular for one, as in `1 byte` and `2 bytes`.
pub(crate) fn counted(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

#[cfg(test)]
mod tests {
    use super::counted;

    #[test]
    fn counts_one_in_the_singular() {
        assert_eq!(counted(0, "byte", "bytes"), "0 bytes");
        assert_eq!(counted(1, "byte", "bytes"), "1 byte");
        assert_eq!(counted(2, "byte", "bytes"), "2 bytes");
    }
}
