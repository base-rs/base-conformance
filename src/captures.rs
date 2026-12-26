// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Integer, Reason, Value};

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
    use super::Captures;
    use crate::{Integer, Value};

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
}
