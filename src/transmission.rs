// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Payload, Protocol, Split};
use std::fmt;
use std::num::NonZeroUsize;

/// What one send step sends: frames and raw bytes, encoded in order into one sequence of bytes, written in pieces split at the given offsets or every given number of bytes.
///
/// The pieces are written separately, with `TCP_NODELAY` set, but the implementation may still read them coalesced. A case that needs a wait between pieces sends them in separate steps.
pub struct Transmission<P: Protocol> {
    /// What is sent, in order.
    pub payloads: Vec<Payload<P>>,
    /// Where the encoded bytes are split into separate writes.
    pub split: Split,
}

impl<P: Protocol> Transmission<P> {
    /// Nothing to send yet.
    pub fn new() -> Self {
        Self {
            payloads: Vec::new(),
            split: Split::At(Vec::new()),
        }
    }

    /// Adds a frame, encoded by the suite's reference model.
    pub fn frame(mut self, frame: P::Frame) -> Self {
        self.payloads.push(Payload::Frame(frame));
        self
    }

    /// Adds raw bytes, sent as they are.
    pub fn bytes(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.payloads.push(Payload::Bytes(bytes.into()));
        self
    }

    /// Splits the encoded bytes at `offsets` into separate writes. Each offset must fall within the encoded bytes, which the wire driver checks as it sends them.
    ///
    /// # Panics
    ///
    /// When the offsets are not increasing from 1, which is a mistake in the case.
    pub fn split(mut self, offsets: impl IntoIterator<Item = usize>) -> Self {
        let offsets: Vec<usize> = offsets.into_iter().collect();
        assert!(
            offsets
                .iter()
                .try_fold(0, |start, &offset| (offset > start).then_some(offset))
                .is_some(),
            "`split` takes increasing offsets from 1, not {offsets:?}"
        );
        self.split = Split::At(offsets);
        self
    }

    /// Splits the encoded bytes into separate writes of `size` bytes each, the last holding what remains, so that a case need not know how many bytes its frames encode to. The bytes are split as one sequence, across frames; Autobahn|Testsuite's `chopsize` chops each frame on its own, so a port of it sends each frame in a transmission of its own.
    ///
    /// # Panics
    ///
    /// When `size` is 0, which is a mistake in the case.
    pub fn split_every(mut self, size: usize) -> Self {
        let size = NonZeroUsize::new(size).expect("`split_every` takes a size from 1, not 0");
        self.split = Split::Every(size);
        self
    }
}

impl<P: Protocol> Default for Transmission<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Protocol> fmt::Display for Transmission<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let payloads: Vec<String> = self
            .payloads
            .iter()
            .map(|payload| match payload {
                Payload::Frame(frame) => format!("{frame:?}"),
                Payload::Bytes(bytes) => crate::entry::EscapedBytes(bytes).to_string(),
            })
            .collect();
        let payloads = payloads.join(", ");
        match &self.split {
            Split::At(offsets) if offsets.is_empty() => formatter.write_str(&payloads),
            Split::At(offsets) => write!(formatter, "{payloads}, split at {offsets:?}"),
            Split::Every(size) => write!(formatter, "{payloads}, split in {size}-byte pieces"),
        }
    }
}

impl<P: Protocol> fmt::Debug for Transmission<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Transmission")
            .field("payloads", &self.payloads)
            .field("split", &self.split)
            .finish()
    }
}
