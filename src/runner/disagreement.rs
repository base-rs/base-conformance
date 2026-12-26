// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::VerdictKind;
use std::fmt;

/// A case on which the runner's report and upstream's disagree, by upstream's identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disagreement {
    /// Upstream's identifier of the case.
    pub identifier: String,
    /// The ported case's verdict, or `None` when no ported case ran with this origin, or it did not apply.
    pub ours: Option<VerdictKind>,
    /// Upstream's verdict, or `None` when upstream's report has no such case.
    pub upstream: Option<VerdictKind>,
}

impl fmt::Display for Disagreement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verdict =
            |verdict: Option<VerdictKind>| verdict.map_or("no verdict", VerdictKind::name);
        write!(
            formatter,
            "{}: {} here, {} upstream",
            self.identifier,
            verdict(self.ours),
            verdict(self.upstream)
        )
    }
}
