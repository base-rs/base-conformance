// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Case, Completed, Exchange, Outcome, Protocol, session::interpret};
use std::fmt;

/// A case ready to run, with the features the implementation declares.
///
/// The implementation's runner function receives a case in the form its suite gives it, such as the `network` feature's `ServerCase`, creates a fresh endpoint for it, and runs it, which yields the [`Completed`] case it returns.
pub struct CaseRun<P: Protocol> {
    case: Case<P>,
    features: Vec<P::Feature>,
}

impl<P: Protocol> CaseRun<P> {
    /// `case`, for an implementation declaring `features`.
    pub fn new(case: Case<P>, features: Vec<P::Feature>) -> Self {
        Self { case, features }
    }

    /// The case.
    pub fn case(&self) -> &Case<P> {
        &self.case
    }

    /// The features the implementation declares.
    pub fn features(&self) -> &[P::Feature] {
        &self.features
    }

    /// Runs the case through `exchange`.
    pub fn run(self, exchange: &mut dyn Exchange<P>) -> Completed<P> {
        let (verdict, transcript) = interpret(&self.case, exchange, &self.features);
        Completed {
            outcome: Outcome {
                identifier: self.case.identifier().to_owned(),
                verdict,
                transcript,
            },
        }
    }
}

impl<P: Protocol> fmt::Debug for CaseRun<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CaseRun")
            .field("case", &self.case)
            .field("features", &self.features)
            .finish()
    }
}
