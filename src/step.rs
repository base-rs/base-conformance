// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Protocol, Verdict};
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

/// What one send step sends: frames and raw bytes, encoded in order into one sequence of bytes, written in pieces split at the given offsets.
///
/// The pieces are written separately, with `TCP_NODELAY` set, but the implementation may still read them coalesced. A case that needs a wait between pieces sends them in separate steps.
pub struct Transmission<P: Protocol> {
    /// What is sent, in order.
    pub payloads: Vec<Payload<P>>,
    /// Offsets into the encoded bytes at which they are split into separate writes, in increasing order.
    pub split: Vec<usize>,
}

impl<P: Protocol> Transmission<P> {
    /// Nothing to send yet.
    pub fn new() -> Self {
        Self {
            payloads: Vec::new(),
            split: Vec::new(),
        }
    }

    /// Adds a frame, encoded by the suite's reference model.
    pub fn frame(mut self, frame: P::Frame) -> Self {
        self.payloads.push(Payload::Frame(frame));
        self
    }

    /// Adds raw bytes, sent as they are.
    pub fn bytes(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.payloads.push(Payload::Bytes(bytes.into()));
        self
    }

    /// Splits the encoded bytes at `offsets` into separate writes. Each offset must fall within the encoded bytes, which the wire driver checks as it sends them.
    ///
    /// # Panics
    ///
    /// When the offsets are not increasing from 1, which is a mistake in the case.
    pub fn split(mut self, offsets: impl IntoIterator<Item = usize>) -> Self {
        self.split = offsets.into_iter().collect();
        assert!(
            self.split
                .iter()
                .try_fold(0, |start, &offset| (offset > start).then_some(offset))
                .is_some(),
            "`split` takes increasing offsets from 1, not {:?}",
            self.split
        );
        self
    }
}

impl<P: Protocol> Default for Transmission<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Protocol> fmt::Display for Transmission<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let payloads: Vec<String> = self
            .payloads
            .iter()
            .map(|payload| match payload {
                Payload::Frame(frame) => format!("{frame:?}"),
                Payload::Bytes(bytes) => crate::transcript::EscapedBytes(bytes).to_string(),
            })
            .collect();
        let payloads = payloads.join(", ");
        if self.split.is_empty() {
            formatter.write_str(&payloads)
        } else {
            write!(formatter, "{payloads}, split at {:?}", self.split)
        }
    }
}

impl<P: Protocol> fmt::Debug for Transmission<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Transmission")
            .field("payloads", &self.payloads)
            .field("split", &self.split)
            .finish()
    }
}

/// A frame or raw bytes.
pub enum Payload<P: Protocol> {
    /// A frame, encoded by the suite's reference model.
    Frame(P::Frame),
    /// Raw bytes, sent as they are.
    Bytes(Vec<u8>),
}

impl<P: Protocol> fmt::Debug for Payload<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frame(frame) => formatter.debug_tuple("Frame").field(frame).finish(),
            Self::Bytes(bytes) => formatter.debug_tuple("Bytes").field(bytes).finish(),
        }
    }
}

/// An expectation: within a duration, what the implementation sends must match one of several alternatives, each of which either ends the case with the verdict it earns or lets the case continue.
pub struct Expect<P: Protocol> {
    /// How long to wait; the protocol's [`TIMEOUT`](Protocol::TIMEOUT) when none is given.
    pub window: Option<Duration>,
    /// What is accepted, tried in order for each event.
    pub alternatives: Vec<Alternative<P>>,
    /// What happens when no alternative has matched by the end of the window.
    pub otherwise: Otherwise,
}

impl<P: Protocol> fmt::Display for Expect<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.window {
            Some(window) => write!(
                formatter,
                "within {}, {}",
                Seconds(window),
                Alternatives(&self.alternatives)
            ),
            None => write!(formatter, "{}", Alternatives(&self.alternatives)),
        }
    }
}

/// Displays an expectation's alternatives: the one alternative, or `one of: a; b`.
pub(crate) struct Alternatives<'a, P: Protocol>(pub(crate) &'a [Alternative<P>]);

impl<P: Protocol> fmt::Display for Alternatives<'_, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let [alternative] = self.0 {
            return write!(formatter, "{alternative}");
        }
        let alternatives: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        write!(formatter, "one of: {}", alternatives.join("; "))
    }
}

impl<P: Protocol> fmt::Debug for Expect<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Expect")
            .field("window", &self.window)
            .field("alternatives", &self.alternatives)
            .field("otherwise", &self.otherwise)
            .finish()
    }
}

/// One accepted alternative of an expectation.
pub struct Alternative<P: Protocol> {
    /// What is accepted.
    pub expected: Expected<P>,
    /// What happens when it is.
    pub then: Then,
    /// The name under which the matched value is captured, for a capture step.
    pub capture: Option<&'static str>,
}

impl<P: Protocol> fmt::Display for Alternative<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let capture = match self.capture {
            Some(name) => format!(", captured as `{name}`"),
            None => String::new(),
        };
        let then = match &self.then {
            Then::Continue(Verdict::Pass) => String::new(),
            Then::Continue(verdict) => format!(", earning {}", verdict.kind()),
            Then::End(verdict) => format!(", ending with {}", verdict.kind()),
        };
        write!(formatter, "{}{capture}{then}", self.expected)
    }
}

impl<P: Protocol> fmt::Debug for Alternative<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Alternative")
            .field("expected", &self.expected)
            .field("then", &self.then)
            .field("capture", &self.capture)
            .finish()
    }
}

/// What an alternative accepts.
pub enum Expected<P: Protocol> {
    /// What the suite's pattern accepts.
    Pattern(P::Pattern),
    /// The transport closing. Other events are ignored while waiting for it, as h2spec's verifiers wait for an event of one kind.
    Closed,
}

impl<P: Protocol> fmt::Display for Expected<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern(pattern) => write!(formatter, "{pattern}"),
            Self::Closed => formatter.write_str("the transport closing"),
        }
    }
}

impl<P: Protocol> fmt::Debug for Expected<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pattern(pattern) => formatter
                .debug_tuple("Pattern")
                .field(&format_args!("{pattern}"))
                .finish(),
            Self::Closed => formatter.write_str("Closed"),
        }
    }
}

/// What happens when an alternative is accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    /// Continue with the next step, earning the verdict: the case's verdict is the worst it earns.
    Continue(Verdict),
    /// End the case with the verdict, or with a worse one it earned before.
    End(Verdict),
}

/// What happens when no alternative has matched by the end of an expectation's window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Otherwise {
    /// End the case with the verdict of the requirement it checks: fail for `MUST`, non-strict for `SHOULD`.
    Requirement,
    /// Continue with the next step.
    Continue,
    /// End the case with the verdict.
    End(Verdict),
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

/// An alternative accepting `pattern`, then doing `then`.
pub fn on<P: Protocol>(pattern: P::Pattern, then: Then) -> Alternative<P> {
    Alternative {
        expected: Expected::Pattern(pattern),
        then,
        capture: None,
    }
}

/// An alternative accepting the transport closing, then doing `then`.
pub fn on_closed<P: Protocol>(then: Then) -> Alternative<P> {
    Alternative {
        expected: Expected::Closed,
        then,
        capture: None,
    }
}

/// End the case with `verdict`.
pub fn end(verdict: Verdict) -> Then {
    Then::End(verdict)
}

/// Continue with the next step.
pub fn proceed() -> Then {
    Then::Continue(Verdict::Pass)
}

/// Continue with the next step, earning `verdict`.
pub fn earn(verdict: Verdict) -> Then {
    Then::Continue(verdict)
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
