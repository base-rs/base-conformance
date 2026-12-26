// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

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
            Self::Bytes(bytes) => write!(formatter, "{}", crate::entry::EscapedBytes(bytes)),
        }
    }
}
