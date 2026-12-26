// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Event, Protocol};
use std::borrow::Cow;
use std::fmt;

/// What a transcript records.
pub enum Record<P: Protocol> {
    /// The start of a step: `step 3`, or `handshake step 1` within an open step.
    Step {
        /// `step` or `handshake step`.
        label: &'static str,
        /// The step's number, from 1.
        number: usize,
    },
    /// Bytes the test peer wrote, one record per write.
    Sent(Vec<u8>),
    /// Bytes the test peer read, one record per read.
    Received(Vec<u8>),
    /// An event, as the reference model decoded it.
    Observed(Event<P>),
    /// Something else worth knowing, such as a write that failed because the implementation had closed the connection.
    Note(Cow<'static, str>),
}

impl<P: Protocol> fmt::Debug for Record<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Step { label, number } => formatter
                .debug_struct("Step")
                .field("label", label)
                .field("number", number)
                .finish(),
            Self::Sent(bytes) => formatter.debug_tuple("Sent").field(bytes).finish(),
            Self::Received(bytes) => formatter.debug_tuple("Received").field(bytes).finish(),
            Self::Observed(event) => formatter.debug_tuple("Observed").field(event).finish(),
            Self::Note(note) => formatter.debug_tuple("Note").field(note).finish(),
        }
    }
}
