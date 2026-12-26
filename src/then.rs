// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Verdict;

/// What happens when an alternative is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    /// Continue with the next step, earning the verdict: the case's verdict is the worst it earns.
    Continue(Verdict),
    /// End the case with the verdict, or with a worse one it earned before.
    End(Verdict),
}

/// End the case with `verdict`.
pub fn end(verdict: Verdict) -> Then {
    Then::End(verdict)
}

/// Continue with the next step.
pub fn proceed() -> Then {
    Then::Continue(Verdict::Pass)
}

/// Continue with the next step, earning `verdict`.
pub fn earn(verdict: Verdict) -> Then {
    Then::Continue(verdict)
}
