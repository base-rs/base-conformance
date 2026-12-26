// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Closure, Protocol};

/// What a session observes of the implementation.
#[derive(Debug)]
pub enum Event<P: Protocol> {
    /// The reference model decoded something the implementation sent.
    Observed(P::Observation),
    /// The transport closed. Once closed, it stays closed.
    Closed(Closure),
    /// A client under test reported what its application received.
    Report(P::Report),
}
