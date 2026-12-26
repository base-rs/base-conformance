// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fmt;

/// An integer in a frame or an expectation: a literal, or a captured integer plus an offset.
///
/// Captures and the expressions over them are deliberately few, so that every case remains data another program can read. h2spec's case 4.2, which sends a DATA frame one byte larger than the server's `SETTINGS_MAX_FRAME_SIZE`, is a capture of the setting and a frame whose payload size is `Integer::captured("max_frame_size").plus(1)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Integer {
    /// A literal value.
    Literal(u64),
    /// The integer captured under `name`, plus `offset`.
    Captured {
        /// The capture's name.
        name: &'static str,
        /// What is added to the captured value.
        offset: i64,
    },
}

impl Integer {
    /// The integer captured under `name`.
    pub fn captured(name: &'static str) -> Self {
        Self::Captured { name, offset: 0 }
    }

    /// This integer plus `offset`, which may be negative.
    ///
    /// # Panics
    ///
    /// When the result overflows, which is a mistake in the case.
    pub fn plus(self, offset: i64) -> Self {
        match self {
            Self::Literal(value) => Self::Literal(
                value
                    .checked_add_signed(offset)
                    .expect("a literal integer plus its offset fits in a u64"),
            ),
            Self::Captured { name, offset: base } => Self::Captured {
                name,
                offset: base
                    .checked_add(offset)
                    .expect("a capture's offsets sum to an i64"),
            },
        }
    }
}

impl From<u64> for Integer {
    fn from(value: u64) -> Self {
        Self::Literal(value)
    }
}

impl fmt::Display for Integer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Literal(value) => write!(formatter, "{value}"),
            Self::Captured { name, offset: 0 } => write!(formatter, "{name}"),
            Self::Captured { name, offset } if offset < 0 => {
                write!(formatter, "{name} - {}", offset.unsigned_abs())
            }
            Self::Captured { name, offset } => write!(formatter, "{name} + {offset}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Integer;

    #[test]
    fn displays_integers() {
        assert_eq!(Integer::from(3).plus(2).to_string(), "5");
        assert_eq!(Integer::captured("size").to_string(), "size");
        assert_eq!(Integer::captured("size").plus(1).to_string(), "size + 1");
        assert_eq!(
            Integer::captured("size").plus(1).plus(-3).to_string(),
            "size - 2"
        );
    }

    #[test]
    #[should_panic(expected = "fits in a u64")]
    fn refuses_an_overflowing_literal() {
        let _ = Integer::from(u64::MAX).plus(1);
    }

    #[test]
    #[should_panic(expected = "sum to an i64")]
    fn refuses_overflowing_offsets() {
        let _ = Integer::captured("size").plus(i64::MAX).plus(1);
    }
}
