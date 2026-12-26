// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Captures, Event, Progress, Protocol, Reason};
use std::fmt;

/// What the test peer accepts: a pattern over the events of a session, such as a close with one of a set of codes.
///
/// A pattern is data. While an expectation waits, the interpreter feeds it each event in turn with state of its own, which starts at its default, so that a pattern can span several events, such as a message in fragments, or ignore events that do not concern it, as h2spec's verifiers ignore unrelated frames.
pub trait Pattern<P: Protocol>: fmt::Display {
    /// What the pattern remembers between events while one expectation waits.
    type State: Default + Send;

    /// Judges the next event.
    fn observe(&self, state: &mut Self::State, event: &Event<P>, captures: &Captures) -> Progress;

    /// Detail for a reason when the expectation's time runs out before the pattern matched, such as the part of a message received so far.
    fn missing(&self, state: &Self::State) -> Option<Reason> {
        let _ = state;
        None
    }
}
