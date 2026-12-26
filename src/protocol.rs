// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Feature, Pattern, Role, Step};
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
