// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// Where a transmission's encoded bytes are split into separate writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Split {
    /// At these offsets into the encoded bytes, in increasing order from 1, each within the bytes encoded; none is one write.
    At(Vec<usize>),
    /// Every this many bytes, from the start, the last piece holding what remains, as Autobahn|Testsuite's `chopsize` splits, whatever the encoded size.
    Every(usize),
}

impl Split {
    /// The offsets at which `size` encoded bytes are split.
    #[cfg(feature = "network")]
    pub(crate) fn offsets(&self, size: usize) -> std::borrow::Cow<'_, [usize]> {
        match self {
            Self::At(offsets) => std::borrow::Cow::Borrowed(offsets),
            Self::Every(piece_size) => {
                std::borrow::Cow::Owned((*piece_size..size).step_by(*piece_size).collect())
            }
        }
    }
}
