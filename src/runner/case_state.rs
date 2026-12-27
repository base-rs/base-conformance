// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Verdict;

/// Where a case stands in a run of clients the suite routes itself, as [`ClientRun::state`](super::ClientRun::state) gives it, by which the suite answers what the client under test asks of a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseState<'r> {
    /// The run does not offer the case: the suite has no such client case, the run's `--case` does not name it, or it does not apply to the implementation or is unimplemented, as HTTP's 404 says.
    NotOffered,
    /// The case waits for the client under test to connect for it.
    Pending,
    /// The case has run, with this verdict, so it runs no more, as HTTP's 409 says; Autobahn's `getCaseStatus` gives it.
    Ran(&'r Verdict),
}
