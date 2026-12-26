// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Alternative, Expect, Expected, Otherwise, Protocol, Then, Transmission, Verdict};
use std::fmt;
use std::time::Duration;

/// One step of a case: what the test peer does, or what it accepts.
pub enum Step<P: Protocol> {
    /// Open the transport only: connect to the server under test, or accept the client under test. A case that writes its own handshake follows this with the handshake's steps.
    Connect,
    /// Open the transport and run the suite's own handshake, as [`Protocol::handshake`] gives its steps.
    Open(P::Handshake),
    /// Send frames or raw bytes, optionally split.
    Send(Transmission<P>),
    /// Wait a duration.
    Wait(Duration),
    /// Close the sending direction.
    CloseSending,
    /// Wait for what the implementation sends to match one of several alternatives.
    Expect(Expect<P>),
    /// Expect nothing from the implementation for a duration.
    ExpectNothing(Duration),
    /// Wait for the client under test to report what its application received, and match the report against alternatives, as [`Step::Expect`] does with what the implementation sends.
    Report(Expect<P>),
}

impl<P: Protocol> Step<P> {
    /// Whether the step sends or observes on the connection, and so needs it open.
    pub(crate) fn uses_connection(&self) -> bool {
        matches!(
            self,
            Self::Send(_) | Self::CloseSending | Self::Expect(_) | Self::ExpectNothing(_)
        )
    }

    /// Continue with the case when no alternative has matched by the end of this expectation's duration, rather than ending it with the verdict of its requirement.
    ///
    /// # Panics
    ///
    /// When the step is not an expectation, which is a mistake in the case.
    pub fn or_continue(self) -> Self {
        self.map_expect("or_continue", |expect| {
            expect.otherwise = Otherwise::Continue
        })
    }

    /// End the case with `verdict` when no alternative has matched by the end of this expectation's duration.
    ///
    /// # Panics
    ///
    /// When the step is not an expectation, which is a mistake in the case.
    pub fn or_end(self, verdict: Verdict) -> Self {
        self.map_expect("or_end", |expect| {
            expect.otherwise = Otherwise::End(verdict)
        })
    }

    /// Earn `verdict` when this expectation is met, and continue: the case's verdict is the worst it earns.
    ///
    /// # Panics
    ///
    /// When the step is not an expectation, or is one whose alternatives end the case, which is a mistake in the case.
    pub fn earns(self, verdict: Verdict) -> Self {
        self.map_expect("earns", |expect| {
            for alternative in &mut expect.alternatives {
                assert!(
                    matches!(alternative.then, Then::Continue(_)),
                    "`earns` applies to expectations whose alternatives continue the case"
                );
                alternative.then = Then::Continue(verdict.clone());
            }
        })
    }

    fn map_expect(mut self, name: &str, change: impl FnOnce(&mut Expect<P>)) -> Self {
        match &mut self {
            Self::Expect(expect) | Self::Report(expect) => change(expect),
            _ => panic!("`{name}` applies to expectations, not to {self}"),
        }
        self
    }
}

impl<P: Protocol> fmt::Display for Step<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect => formatter.write_str("connect"),
            Self::Open(handshake) => write!(formatter, "open with {handshake:?}"),
            Self::Send(transmission) => write!(formatter, "send {transmission}"),
            Self::Wait(duration) => write!(formatter, "wait {}", Seconds(*duration)),
            Self::CloseSending => formatter.write_str("close the sending direction"),
            Self::Expect(expect) => write!(formatter, "expect {expect}"),
            Self::ExpectNothing(duration) => {
                write!(formatter, "expect nothing for {}", Seconds(*duration))
            }
            Self::Report(expect) => write!(formatter, "expect a report of {expect}"),
        }
    }
}

impl<P: Protocol> fmt::Debug for Step<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect => formatter.write_str("Connect"),
            Self::Open(handshake) => formatter.debug_tuple("Open").field(handshake).finish(),
            Self::Send(transmission) => formatter.debug_tuple("Send").field(transmission).finish(),
            Self::Wait(duration) => formatter.debug_tuple("Wait").field(duration).finish(),
            Self::CloseSending => formatter.write_str("CloseSending"),
            Self::Expect(expect) => formatter.debug_tuple("Expect").field(expect).finish(),
            Self::ExpectNothing(duration) => formatter
                .debug_tuple("ExpectNothing")
                .field(duration)
                .finish(),
            Self::Report(expect) => formatter.debug_tuple("Report").field(expect).finish(),
        }
    }
}

/// Open the transport only. See [`Step::Connect`].
pub fn connect<P: Protocol>() -> Step<P> {
    Step::Connect
}

/// Open the transport and run the suite's own handshake. See [`Step::Open`].
pub fn open<P: Protocol>(handshake: P::Handshake) -> Step<P> {
    Step::Open(handshake)
}

/// Send a frame, encoded by the suite's reference model.
pub fn send<P: Protocol>(frame: P::Frame) -> Step<P> {
    Step::Send(Transmission::new().frame(frame))
}

/// Send raw bytes, as they are.
pub fn send_bytes<P: Protocol>(bytes: impl Into<Vec<u8>>) -> Step<P> {
    Step::Send(Transmission::new().bytes(bytes))
}

/// Send frames and bytes together, optionally split. See [`Transmission`].
pub fn transmit<P: Protocol>(transmission: Transmission<P>) -> Step<P> {
    Step::Send(transmission)
}

/// Wait a duration.
pub fn wait<P: Protocol>(duration: Duration) -> Step<P> {
    Step::Wait(duration)
}

/// Close the sending direction.
pub fn close_sending<P: Protocol>() -> Step<P> {
    Step::CloseSending
}

/// Expect what the implementation sends to match `pattern` within the protocol's timeout, and continue.
pub fn expect<P: Protocol>(pattern: P::Pattern) -> Step<P> {
    Step::Expect(single(Expected::Pattern(pattern), None))
}

/// Expect the transport to close within the protocol's timeout, and continue.
pub fn expect_closed<P: Protocol>() -> Step<P> {
    Step::Expect(single(Expected::Closed, None))
}

/// Expect what the implementation sends to match `pattern`, and capture the value it yields under `name`, for later steps' frames and expectations.
pub fn capture<P: Protocol>(name: &'static str, pattern: P::Pattern) -> Step<P> {
    Step::Expect(single(Expected::Pattern(pattern), Some(name)))
}

/// Expect nothing from the implementation for `duration`.
pub fn expect_nothing_for<P: Protocol>(duration: Duration) -> Step<P> {
    Step::ExpectNothing(duration)
}

/// Within `duration`, expect what the implementation sends to match one of `alternatives`.
pub fn within<P: Protocol>(
    duration: Duration,
    alternatives: impl IntoIterator<Item = Alternative<P>>,
) -> Step<P> {
    Step::Expect(Expect {
        window: Some(duration),
        alternatives: alternatives.into_iter().collect(),
        otherwise: Otherwise::Requirement,
    })
}

/// Expect the client under test to report what `pattern` accepts within the protocol's timeout, and continue.
pub fn expect_report<P: Protocol>(pattern: P::Pattern) -> Step<P> {
    Step::Report(single(Expected::Pattern(pattern), None))
}

/// A duration of `count` seconds.
pub fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// A duration of `count` milliseconds.
pub fn milliseconds(count: u64) -> Duration {
    Duration::from_millis(count)
}

fn single<P: Protocol>(expected: Expected<P>, capture: Option<&'static str>) -> Expect<P> {
    Expect {
        window: None,
        alternatives: vec![Alternative {
            expected,
            then: Then::Continue(Verdict::Pass),
            capture,
        }],
        otherwise: Otherwise::Requirement,
    }
}

/// Displays a duration in seconds or milliseconds, as cases state them: `1 s`, `500 ms`.
pub(crate) struct Seconds(pub(crate) Duration);

impl fmt::Display for Seconds {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let duration = self.0;
        if duration.subsec_nanos() == 0 {
            write!(formatter, "{} s", duration.as_secs())
        } else if duration.subsec_nanos().is_multiple_of(1_000_000) {
            write!(formatter, "{} ms", duration.as_millis())
        } else {
            write!(formatter, "{:?}", duration)
        }
    }
}
