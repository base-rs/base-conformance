// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Captures, Protocol, Reason};

/// A suite's reference encoder for one connection or context: the bytes the test peer sends for each frame.
///
/// The wire driver's codec is one, and so is the encoder of a suite tested at its codec. Export encodes each case's frames in order with a fresh encoder, so that an encoder with state, such as HPACK's dynamic table, gives the bytes the case sends.
pub trait Encoder<P: Protocol> {
    /// Encodes `frame`, resolving the captures it uses, onto `output`.
    ///
    /// # Errors
    ///
    /// When the frame cannot be encoded, such as for a capture that was not set.
    fn encode(
        &mut self,
        frame: &P::Frame,
        captures: &Captures,
        output: &mut Vec<u8>,
    ) -> Result<(), Reason>;
}
