// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::VerdictKind;
use std::fmt;

/// A case on which the runner's report and upstream's disagree, by upstream's identifier: in verdict, in what the case accepts, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disagreement {
    /// Upstream's identifier of the case.
    pub identifier: String,
    /// The ported cases' verdict, the worst of them when several are ported from one upstream case, or `None` when no ported case ran with this origin, or none applied.
    pub ours: Option<VerdictKind>,
    /// Upstream's verdict, or `None` when upstream's report has no such case.
    pub upstream: Option<VerdictKind>,
    /// What the ported cases accept and what upstream's case accepts, when both are described and differ.
    pub accepts: Option<(String, String)>,
}

impl fmt::Display for Disagreement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verdict =
            |verdict: Option<VerdictKind>| verdict.map_or("no verdict", VerdictKind::name);
        let mut parts = Vec::with_capacity(2);
        if self.ours != self.upstream {
            parts.push(format!(
                "{} here, {} upstream",
                verdict(self.ours),
                verdict(self.upstream)
            ));
        }
        if let Some((ours, upstream)) = &self.accepts {
            parts.push(format!("accepts {ours} here, {upstream} upstream"));
        }
        write!(formatter, "{}: {}", self.identifier, parts.join("; "))
    }
}
