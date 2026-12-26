// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Reason, Verdict};
use std::fmt;

/// A requirement's level, as RFC 2119 defines them, and informational for behaviour no requirement states.
///
/// An expectation that is not met ends the case with its level's verdict: fail for `MUST`, non-strict for `SHOULD`, and informational for `MAY` and for informational cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// `MUST`, `MUST NOT`, `REQUIRED`, `SHALL` or `SHALL NOT`.
    Must,
    /// `SHOULD`, `SHOULD NOT` or `RECOMMENDED`.
    Should,
    /// `MAY` or `OPTIONAL`.
    May,
    /// No requirement states the behaviour, such as a close reason's echo; the case records it.
    Informational,
}

impl Level {
    /// `MUST`, `SHOULD`, `MAY` or `informational`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Must => "MUST",
            Self::Should => "SHOULD",
            Self::May => "MAY",
            Self::Informational => "informational",
        }
    }

    /// The verdict for an unmet expectation of a requirement at this level.
    pub fn unmet(self, reason: Reason) -> Verdict {
        match self {
            Self::Must => Verdict::Fail(reason),
            Self::Should => Verdict::NonStrict(reason),
            Self::May | Self::Informational => Verdict::Informational(reason),
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
