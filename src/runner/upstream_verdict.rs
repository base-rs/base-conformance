// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::VerdictKind;

/// One case's verdict in upstream's report, such as Autobahn's `OK` for case 5.1, as the suite's reader of that report maps it to the verdict scale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamVerdict {
    /// Upstream's identifier of the case, as ported cases give it in their origin, such as `5.1`.
    pub identifier: String,
    /// The verdict.
    pub verdict: VerdictKind,
}

impl UpstreamVerdict {
    /// Upstream's case `identifier`, with `verdict`.
    pub fn new(identifier: impl Into<String>, verdict: VerdictKind) -> Self {
        Self {
            identifier: identifier.into(),
            verdict,
        }
    }
}
