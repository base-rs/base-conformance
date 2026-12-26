// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Encoder, Protocol};

/// The suite's reference model for one connection: it encodes what the peer sends and decodes, leniently, what the implementation sends.
///
/// The codec is the suite's own code and shares none with the implementation under test, so that a bug in both cannot cancel out.
pub trait Codec<P: Protocol>: Encoder<P> {
    /// Decodes the next observation from the front of `input`, returning it with the size of the input it used, or `None` when more input is needed. Whatever arrives decodes to an observation, invalid frames included.
    fn decode(&mut self, input: &[u8]) -> Option<(P::Observation, usize)>;

    /// The observation for `input`, never empty, left over when the transport closed before it formed a whole frame, such as a truncated frame.
    fn finish(&mut self, input: &[u8]) -> P::Observation;
}
