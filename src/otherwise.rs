// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Verdict;

/// What happens when no alternative has matched by the end of an expectation's window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Otherwise {
    /// End the case with the verdict of the requirement it checks: fail for `MUST`, non-strict for `SHOULD`.
    Requirement,
    /// Continue with the next step.
    Continue,
    /// End the case with the verdict.
    End(Verdict),
}
