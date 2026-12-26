// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::VerdictKind;

/// One case's verdict in upstream's report, such as Autobahn's `OK` for case 5.1, as the suite's reader of that report maps it to the verdict scale, with what the case accepts when the report records it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamVerdict {
    /// Upstream's identifier of the case, as ported cases give it in their origin, such as `5.1`.
    pub identifier: String,
    /// The verdict.
    pub verdict: VerdictKind,
    /// What upstream's case accepts, described as the suite describes its ported cases' alternatives, such as the close codes of Autobahn's `expectedClose`; `None` when the report does not record it, as h2spec's does not for a passing case.
    pub accepts: Option<String>,
}

impl UpstreamVerdict {
    /// Upstream's case `identifier`, with `verdict`.
    pub fn new(identifier: impl Into<String>, verdict: VerdictKind) -> Self {
        Self {
            identifier: identifier.into(),
            verdict,
            accepts: None,
        }
    }

    /// The case as upstream's report records what it accepts, described as `accepts`.
    pub fn accepting(mut self, accepts: impl Into<String>) -> Self {
        self.accepts = Some(accepts.into());
        self
    }
}
