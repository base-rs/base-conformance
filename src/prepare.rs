// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{CaseRun, Protocol, Reason};

/// How a suite's runner functions receive a case. The suite macro builds each test's case and hands it to the implementation's runner function as the type that function takes.
pub trait Prepare<P: Protocol>: Sized {
    /// Prepares `run`.
    ///
    /// # Errors
    ///
    /// When the case cannot be prepared, such as a client case given to a server's runner, or a listener that cannot be bound.
    fn prepare(run: CaseRun<P>) -> Result<Self, Reason>;
}

impl<P: Protocol> Prepare<P> for CaseRun<P> {
    fn prepare(run: CaseRun<P>) -> Result<Self, Reason> {
        Ok(run)
    }
}
