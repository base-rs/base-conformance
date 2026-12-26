// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;

/// Whether a case runs for an implementation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applicability {
    /// The case runs.
    Applicable,
    /// The case needs a feature the implementation does not declare: it is not run, and is reported unimplemented.
    Unimplemented(Reason),
    /// The case checks that a feature is declined, and the implementation declares it: it is not run.
    NotApplicable(Reason),
}
