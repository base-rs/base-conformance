// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fmt;

/// How the transport closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Closure {
    /// The implementation finished sending: the end of the stream.
    Finished,
    /// The connection was reset or aborted.
    Reset,
}

impl fmt::Display for Closure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Finished => "the transport closed",
            Self::Reset => "the transport was reset",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Closure;

    #[test]
    fn names() {
        assert_eq!(Closure::Finished.to_string(), "the transport closed");
        assert_eq!(Closure::Reset.to_string(), "the transport was reset");
    }
}
