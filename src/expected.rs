// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Protocol;
use std::fmt;

/// What an alternative accepts.
pub enum Expected<P: Protocol> {
    /// What the suite's pattern accepts.
    Pattern(P::Pattern),
    /// The transport closing. Other events are ignored while waiting for it, as h2spec's verifiers wait for an event of one kind.
    Closed,
}

impl<P: Protocol> fmt::Display for Expected<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern(pattern) => write!(formatter, "{pattern}"),
            Self::Closed => formatter.write_str("the transport closing"),
        }
    }
}

impl<P: Protocol> fmt::Debug for Expected<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern(pattern) => formatter
                .debug_tuple("Pattern")
                .field(&format_args!("{pattern}"))
                .finish(),
            Self::Closed => formatter.write_str("Closed"),
        }
    }
}
