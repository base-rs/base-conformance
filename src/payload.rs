// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Protocol;
use std::fmt;

/// A frame or raw bytes.
pub enum Payload<P: Protocol> {
    /// A frame, encoded by the suite's reference model.
    Frame(P::Frame),
    /// Raw bytes, sent as they are.
    Bytes(Vec<u8>),
}

impl<P: Protocol> fmt::Debug for Payload<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frame(frame) => formatter.debug_tuple("Frame").field(frame).finish(),
            Self::Bytes(bytes) => formatter.debug_tuple("Bytes").field(bytes).finish(),
        }
    }
}
