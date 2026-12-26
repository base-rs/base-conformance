// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Outcome, Protocol};

/// What a runner function returns: a case that has run. It can only be made by running a case, so a runner that forgets to run its case cannot pass.
#[derive(Debug)]
pub struct Completed<P: Protocol> {
    pub(crate) outcome: Outcome<P>,
}

impl<P: Protocol> Completed<P> {
    /// The case's outcome.
    pub fn outcome(&self) -> &Outcome<P> {
        &self.outcome
    }

    /// The case's outcome, by value.
    pub fn into_outcome(self) -> Outcome<P> {
        self.outcome
    }
}
