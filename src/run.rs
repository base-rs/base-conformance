// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Case, Exchange, Protocol, Reason, Transcript, Verdict, session::interpret};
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

/// What a runner function returns: a case that has run. It can only be made by running a case, so a runner that forgets to run its case cannot pass.
#[derive(Debug)]
pub struct Completed<P: Protocol> {
    outcome: Outcome<P>,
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

/// What running a case produced: its verdict, with its reason, and its transcript.
#[derive(Debug)]
pub struct Outcome<P: Protocol> {
    /// The case's identifier.
    pub identifier: String,
    /// The verdict.
    pub verdict: Verdict,
    /// What was exchanged.
    pub transcript: Transcript<P>,
}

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
