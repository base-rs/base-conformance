// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Captures, Reason, Step, Value};
use std::fmt;
use std::time::Duration;

/// A protocol's vocabulary, which a suite adds to the case model: what the test peer sends, what it observes, what it accepts, and the optional features an implementation may declare.
///
/// A suite implements this for a marker type of its own, such as `WebSocket`, and its cases are values of [`Case<WebSocket>`](crate::Case). Everything here is the suite's own reference model, which shares no code with the implementation under test.
pub trait Protocol: fmt::Debug + Sized + Send + Sync + 'static {
    /// The suite's name in reports, such as `websocket`.
    const NAME: &'static str;

    /// How long an expectation waits when its case gives no duration, such as h2spec's two seconds.
    const TIMEOUT: Duration;

    /// The suite's closed set of optional features.
    type Feature: Feature;

    /// What a case's [`open`](crate::open) step asks of the suite's own handshake, such as the extensions a WebSocket peer offers.
    type Handshake: fmt::Debug + Send + Sync;

    /// What the test peer sends, built field by field, including invalid values.
    type Frame: fmt::Debug + Send + Sync;

    /// What the suite's reference model decodes from the implementation's output. The decoder is lenient: whatever arrives becomes an observation, invalid frames included.
    type Observation: fmt::Debug + Send;

    /// What a client under test reports its application received, for suites whose clients report one, such as the HTTP suites; `()` for suites whose clients report nothing.
    type Report: fmt::Debug + Send;

    /// What the test peer accepts.
    type Pattern: Pattern<Self> + Send + Sync;

    /// The steps of the suite's own handshake, for a case's `open` step: what the peer sends and what it accepts, as data the interpreter runs like any other steps. `features` are those the implementation declares, so that the handshake can offer them and fail when a declared feature is declined.
    fn handshake(
        handshake: &Self::Handshake,
        role: Role,
        features: &[Self::Feature],
    ) -> Vec<Step<Self>>;
}

/// The role of the implementation under test. Suites generate server and client tests separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The implementation is the server; the test peer is its client.
    Server,
    /// The implementation is the client; the test peer is its server.
    Client,
}

impl Role {
    /// `server` or `client`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// An optional feature of a protocol, one per extension or capability and without parameters, such as permessage-deflate or extended CONNECT.
///
/// A suite defines its features as a closed set, usually an enumeration, and defines what supporting each means, following upstream.
pub trait Feature: Copy + Eq + fmt::Debug + Send + Sync + 'static {
    /// Every feature of the protocol, so that a runner's configuration can name them.
    const ALL: &'static [Self];

    /// The feature's name in reports and messages, such as `permessage-deflate`.
    fn name(&self) -> &'static str;
}

/// The features of a protocol that has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoFeature {}

impl Feature for NoFeature {
    const ALL: &'static [Self] = &[];

    fn name(&self) -> &'static str {
        match *self {}
    }
}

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

/// What a pattern made of an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Not matched yet: the pattern ignored the event, or needs more.
    Pending,
    /// Matched, with the value a capture step stores, if the pattern yields one.
    Matched(Option<Value>),
    /// Cannot match, and why.
    Mismatched(Reason),
}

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

/// How the transport closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Closure {
    /// The implementation finished sending: the end of the stream.
    Finished,
    /// The connection was reset or aborted.
    Reset,
}

impl fmt::Display for Closure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Finished => "the transport closed",
            Self::Reset => "the transport was reset",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Closure, Role};

    #[test]
    fn names() {
        assert_eq!(Role::Server.to_string(), "server");
        assert_eq!(Role::Client.to_string(), "client");
        assert_eq!(Closure::Finished.to_string(), "the transport closed");
        assert_eq!(Closure::Reset.to_string(), "the transport was reset");
    }
}
