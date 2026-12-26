// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::counted::Counted;
use crate::{Reason, Split};
use std::slice;

/// The pieces of a transmission's encoded bytes, in order, which the driver writes separately, borrowed from the bytes: at least one, an empty one for no bytes.
pub(super) enum Pieces<'a> {
    /// What remains of `bytes` from `start`, split at the remaining `offsets`, until it is `done`.
    At {
        bytes: &'a [u8],
        offsets: slice::Iter<'a, usize>,
        start: usize,
        done: bool,
    },
    /// Pieces of a fixed size.
    Every(slice::Chunks<'a, u8>),
}

impl<'a> Pieces<'a> {
    /// The pieces into which `split` splits `bytes`.
    ///
    /// # Errors
    ///
    /// When the offsets are not increasing from 1 within the bytes.
    pub(super) fn new(bytes: &'a [u8], split: &'a Split) -> Result<Self, Reason> {
        match split {
            Split::Every(size) if !bytes.is_empty() => Ok(Self::Every(bytes.chunks(size.get()))),
            Split::Every(_) => Ok(Self::at(bytes, &[])),
            // `Transmission::split` checks the order, but the field can be set directly.
            Split::At(offsets)
                if offsets
                    .iter()
                    .try_fold(0, |start, &offset| {
                        (start < offset && offset < bytes.len()).then_some(offset)
                    })
                    .is_none() =>
            {
                Err(Reason::new("split")
                    .with_expected(format!(
                        "increasing offsets from 1 within the {} encoded",
                        Counted(bytes.len(), "byte", "bytes")
                    ))
                    .with_observed(format!("{offsets:?}")))
            }
            Split::At(offsets) => Ok(Self::at(bytes, offsets)),
        }
    }

    fn at(bytes: &'a [u8], offsets: &'a [usize]) -> Self {
        Self::At {
            bytes,
            offsets: offsets.iter(),
            start: 0,
            done: false,
        }
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        match self {
            Self::Every(chunks) => chunks.next(),
            Self::At { done: true, .. } => None,
            Self::At {
                bytes,
                offsets,
                start,
                done,
            } => {
                let end = offsets.next().copied().unwrap_or_else(|| {
                    *done = true;
                    bytes.len()
                });
                let piece = &bytes[*start..end];
                *start = end;
                Some(piece)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pieces;
    use crate::Split;
    use std::num::NonZeroUsize;

    fn pieces<'a>(bytes: &'a [u8], split: &'a Split) -> Vec<&'a [u8]> {
        Pieces::new(bytes, split).unwrap().collect()
    }

    #[test]
    fn splits_at_offsets() {
        let none = Split::At(Vec::new());
        assert_eq!(pieces(b"", &none), [b""]);
        assert_eq!(pieces(b"abc", &none), [b"abc"]);
        let offsets = Split::At(vec![1, 2]);
        assert_eq!(pieces(b"abc", &offsets), [b"a", b"b", b"c"]);
        for offsets in [vec![1, 3], vec![2, 1], vec![0]] {
            let refused = Split::At(offsets.clone());
            assert_eq!(
                Pieces::new(b"abc", &refused).err().unwrap().to_string(),
                format!(
                    "split: expected increasing offsets from 1 within the 3 bytes encoded, observed {offsets:?}"
                )
            );
        }
    }

    #[test]
    fn splits_every_size() {
        let every = |size| Split::Every(NonZeroUsize::new(size).unwrap());
        assert_eq!(pieces(b"", &every(2)), [b""]);
        assert_eq!(pieces(b"abcdefg", &every(3)), [&b"abc"[..], b"def", b"g"]);
        assert_eq!(pieces(b"abcdef", &every(3)), [b"abc", b"def"]);
        assert_eq!(pieces(b"ab", &every(3)), [b"ab"]);
        assert_eq!(pieces(b"abc", &every(1)), [b"a", b"b", b"c"]);
    }
}
