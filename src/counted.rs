// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fmt;

/// Displays a count and the noun counted, singular for one, as in `1 byte` and `2 bytes`: the count, the singular, then the plural.
pub(crate) struct Counted(
    pub(crate) usize,
    pub(crate) &'static str,
    pub(crate) &'static str,
);

impl fmt::Display for Counted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(count, singular, plural) = *self;
        let noun = if count == 1 { singular } else { plural };
        write!(formatter, "{count} {noun}")
    }
}

#[cfg(test)]
mod tests {
    use super::Counted;

    #[test]
    fn counts_one_in_the_singular() {
        assert_eq!(Counted(0, "byte", "bytes").to_string(), "0 bytes");
        assert_eq!(Counted(1, "byte", "bytes").to_string(), "1 byte");
        assert_eq!(Counted(2, "byte", "bytes").to_string(), "2 bytes");
    }
}
