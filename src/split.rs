// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::num::NonZeroUsize;

/// Where a transmission's encoded bytes are split into separate writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Split {
    /// At these offsets into the encoded bytes, in increasing order from 1, each within the bytes encoded; none is one write.
    At(Vec<usize>),
    /// Every this many bytes, from the start of the transmission, the last piece holding what remains, whatever the encoded size. The bytes are split as one sequence, across the boundaries of the frames they encode, so a port of Autobahn|Testsuite's `chopsize`, which chops each frame on its own, sends each frame in a transmission of its own.
    Every(NonZeroUsize),
}
