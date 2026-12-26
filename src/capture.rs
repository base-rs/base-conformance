// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;
use std::fmt;

/// A value captured from what the implementation sent, such as a stream identifier or a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// An integer, such as a setting's value or a length.
    Integer(u64),
    /// Bytes, such as a key the implementation chose.
    Bytes(Vec<u8>),
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(value) => write!(formatter, "{value}"),
            Self::Bytes(bytes) => write!(formatter, "{}", crate::transcript::EscapedBytes(bytes)),
        }
    }
}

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

/// The values a case has captured so far, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Captures {
    values: Vec<(&'static str, Value)>,
}

impl Captures {
    /// No captured values.
    pub fn new() -> Self {
        Self::default()
    }

    /// The value captured under `name`, if any.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values
            .iter()
            .find(|(captured, _)| *captured == name)
            .map(|(_, value)| value)
    }

    /// Captures `value` under `name`, replacing an earlier value of that name.
    pub fn set(&mut self, name: &'static str, value: Value) {
        match self
            .values
            .iter_mut()
            .find(|(captured, _)| *captured == name)
        {
            Some((_, existing)) => *existing = value,
            None => self.values.push((name, value)),
        }
    }

    /// Resolves `integer` against the captured values.
    ///
    /// # Errors
    ///
    /// When a capture it names was not set, holds bytes, or the offset takes the value out of range.
    pub fn integer(&self, integer: &Integer) -> Result<u64, Reason> {
        match *integer {
            Integer::Literal(value) => Ok(value),
            Integer::Captured { name, offset } => match self.get(name) {
                Some(Value::Integer(value)) => value.checked_add_signed(offset).ok_or_else(|| {
                    Reason::new(format!("capture `{name}`"))
                        .with_observed(format!("{value}, which {integer} takes out of range"))
                }),
                Some(value @ Value::Bytes(_)) => Err(Reason::new(format!("capture `{name}`"))
                    .with_expected("an integer")
                    .with_observed(value)),
                None => Err(Reason::new(format!("capture `{name}` was not set"))),
            },
        }
    }

    /// The bytes captured under `name`.
    ///
    /// # Errors
    ///
    /// When the capture was not set or holds an integer.
    pub fn bytes(&self, name: &str) -> Result<&[u8], Reason> {
        match self.get(name) {
            Some(Value::Bytes(bytes)) => Ok(bytes),
            Some(value @ Value::Integer(_)) => Err(Reason::new(format!("capture `{name}`"))
                .with_expected("bytes")
                .with_observed(value)),
            None => Err(Reason::new(format!("capture `{name}` was not set"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Captures, Integer, Value};

    #[test]
    fn resolves_integers() {
        let mut captures = Captures::new();
        captures.set("size", Value::Integer(10));
        captures.set("key", Value::Bytes(b"k".to_vec()));
        assert_eq!(captures.integer(&Integer::from(7)), Ok(7));
        assert_eq!(captures.integer(&Integer::captured("size").plus(1)), Ok(11));
        assert_eq!(
            captures.integer(&Integer::captured("size").plus(-10)),
            Ok(0)
        );
        assert_eq!(
            captures
                .integer(&Integer::captured("size").plus(-11))
                .unwrap_err()
                .to_string(),
            "capture `size`: observed 10, which size - 11 takes out of range"
        );
        assert_eq!(
            captures
                .integer(&Integer::captured("key"))
                .unwrap_err()
                .to_string(),
            "capture `key`: expected an integer, observed \"k\""
        );
        assert_eq!(
            captures
                .integer(&Integer::captured("other"))
                .unwrap_err()
                .to_string(),
            "capture `other` was not set"
        );
        captures.set("size", Value::Integer(20));
        assert_eq!(captures.get("size"), Some(&Value::Integer(20)));
    }

    #[test]
    fn resolves_bytes() {
        let mut captures = Captures::new();
        captures.set("key", Value::Bytes(b"k".to_vec()));
        captures.set("size", Value::Integer(1));
        assert_eq!(captures.bytes("key"), Ok(&b"k"[..]));
        assert_eq!(
            captures.bytes("size").unwrap_err().to_string(),
            "capture `size`: expected bytes, observed 1"
        );
        assert_eq!(
            captures.bytes("other").unwrap_err().to_string(),
            "capture `other` was not set"
        );
    }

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
