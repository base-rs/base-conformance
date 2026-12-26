// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A line-based echo protocol, the self-tests' vocabulary. A client says `HELLO`, offering `HELLO upper` when it would like replies in upper case, and the server answers `WELCOME` or `WELCOME upper`. The server then echoes each line, in upper case when that was agreed, answers `SIZE?` with `SIZE 5`, and closes on `QUIT`.

use base_conformance::{
    Captures, Event, Integer, Progress, Protocol, Reason, Role, Step, Value, expect, send,
};
use std::fmt;
use std::time::Duration;

#[derive(Debug)]
pub struct Echo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Upper,
}

impl base_conformance::Feature for Feature {
    const ALL: &'static [Self] = &[Self::Upper];

    fn name(&self) -> &'static str {
        match self {
            Self::Upper => "upper",
        }
    }
}

/// What the peer's handshake offers. Upper case is expected to be agreed when it is offered and the implementation declares it, and declined when it does not.
#[cfg_attr(feature = "export", derive(serde::Serialize))]
#[derive(Debug, Default)]
pub struct Hello {
    pub upper: bool,
}

#[cfg_attr(feature = "export", derive(serde::Serialize))]
#[derive(Debug)]
pub enum Frame {
    /// A line of text.
    Line(&'static str),
    /// A line of `x`, as long as the integer.
    Filler(Integer),
    /// A line of the authority and request target of the server's URL, separated by a space, which only a codec for a connection to a server has.
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    Target,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Observation {
    Line(String),
    /// Bytes at the end of the stream without a newline, which only the wire driver observes.
    #[cfg_attr(not(feature = "network"), allow(dead_code))]
    Unterminated(Vec<u8>),
}

#[cfg_attr(feature = "export", derive(serde::Serialize))]
#[derive(Debug)]
pub enum Pattern {
    /// Exactly this line.
    Line(&'static str),
    /// These lines, one after another.
    Lines(Vec<&'static str>),
    /// `SIZE n`, yielding `n`.
    Size,
    /// Any line, yielding nothing.
    AnyLine,
    /// A line as long as the integer.
    LineOfLength(Integer),
    /// The server's welcome, accepting upper case when `upper`.
    Welcome { upper: bool },
    /// A client's hello.
    Hello,
    /// The client's report.
    Reported(&'static str),
}

impl fmt::Display for Pattern {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(line) => write!(formatter, "the line {line:?}"),
            Self::Lines(lines) => write!(formatter, "the lines {lines:?}"),
            Self::Size => formatter.write_str("a size"),
            Self::AnyLine => formatter.write_str("any line"),
            Self::LineOfLength(length) => write!(formatter, "a line of length {length}"),
            Self::Welcome { upper: true } => formatter.write_str("a welcome in upper case"),
            Self::Welcome { upper: false } => formatter.write_str("a welcome"),
            Self::Hello => formatter.write_str("a hello"),
            Self::Reported(report) => write!(formatter, "the report {report:?}"),
        }
    }
}

fn observed_line(event: &Event<Echo>) -> Result<&str, Reason> {
    match event {
        Event::Observed(Observation::Line(line)) => Ok(line),
        Event::Observed(Observation::Unterminated(bytes)) => Err(Reason::new("line")
            .with_expected("a line")
            .with_observed(format!(
                "{:?} without a newline",
                String::from_utf8_lossy(bytes)
            ))),
        Event::Closed(closure) => Err(Reason::new("line")
            .with_expected("a line")
            .with_observed(closure)),
        Event::Report(report) => Err(Reason::new("line")
            .with_expected("a line")
            .with_observed(format!("a report of {report:?}"))),
    }
}

fn line_progress(expected: &str, event: &Event<Echo>) -> Progress {
    match observed_line(event) {
        Ok(line) if line == expected => Progress::Matched(None),
        Ok(line) => Progress::Mismatched(
            Reason::new("line")
                .with_expected(format!("{expected:?}"))
                .with_observed(format!("{line:?}"))
                .with_upstream_grade("WRONG LINE"),
        ),
        Err(reason) => Progress::Mismatched(reason),
    }
}

impl base_conformance::Pattern<Echo> for Pattern {
    /// How many of `Lines` have arrived.
    type State = usize;

    fn observe(&self, state: &mut usize, event: &Event<Echo>, captures: &Captures) -> Progress {
        match self {
            Self::Line(expected) => line_progress(expected, event),
            Self::Lines(lines) => match line_progress(lines[*state], event) {
                Progress::Matched(_) if *state + 1 == lines.len() => Progress::Matched(None),
                Progress::Matched(_) => {
                    *state += 1;
                    Progress::Pending
                }
                other => other,
            },
            Self::Size => match observed_line(event) {
                Ok(line) => match line
                    .strip_prefix("SIZE ")
                    .and_then(|size| size.parse().ok())
                {
                    Some(size) => Progress::Matched(Some(Value::Integer(size))),
                    None => Progress::Mismatched(
                        Reason::new("size")
                            .with_expected("SIZE n")
                            .with_observed(format!("{line:?}")),
                    ),
                },
                Err(reason) => Progress::Mismatched(reason),
            },
            Self::AnyLine => match observed_line(event) {
                Ok(_) => Progress::Matched(None),
                Err(reason) => Progress::Mismatched(reason),
            },
            Self::LineOfLength(length) => match (observed_line(event), captures.integer(length)) {
                (Ok(line), Ok(length)) if line.len() as u64 == length => Progress::Matched(None),
                (Ok(line), Ok(length)) => Progress::Mismatched(
                    Reason::new("line length")
                        .with_expected(length)
                        .with_observed(line.len()),
                ),
                (Err(reason), _) | (_, Err(reason)) => Progress::Mismatched(reason),
            },
            Self::Welcome { upper } => match (observed_line(event), upper) {
                (Ok("WELCOME upper"), true) | (Ok("WELCOME"), false) => Progress::Matched(None),
                (Ok("WELCOME"), true) => Progress::Mismatched(
                    Reason::new("handshake")
                        .with_expected("upper case, which the implementation declares")
                        .with_observed("it declined"),
                ),
                (Ok(line), _) => Progress::Mismatched(
                    Reason::new("handshake")
                        .with_expected(self)
                        .with_observed(format!("{line:?}")),
                ),
                (Err(reason), _) => Progress::Mismatched(reason),
            },
            Self::Hello => match observed_line(event) {
                Ok(line) if line.starts_with("HELLO") => Progress::Matched(None),
                Ok(line) => Progress::Mismatched(
                    Reason::new("handshake")
                        .with_expected("HELLO")
                        .with_observed(format!("{line:?}")),
                ),
                Err(reason) => Progress::Mismatched(reason),
            },
            Self::Reported(expected) => match event {
                Event::Report(report) if report == expected => Progress::Matched(None),
                Event::Report(report) => Progress::Mismatched(
                    Reason::new("report")
                        .with_expected(format!("{expected:?}"))
                        .with_observed(format!("{report:?}")),
                ),
                _ => Progress::Pending,
            },
        }
    }
}

impl Protocol for Echo {
    const NAME: &'static str = "echo";
    const TIMEOUT: Duration = Duration::from_secs(2);

    type Feature = Feature;
    type Handshake = Hello;
    type Frame = Frame;
    type Observation = Observation;
    type Report = String;
    type Pattern = Pattern;

    fn handshake(hello: &Hello, role: Role, features: &[Feature]) -> Vec<Step<Self>> {
        let upper = hello.upper && features.contains(&Feature::Upper);
        match role {
            Role::Server => vec![
                send(Frame::Line(if hello.upper {
                    "HELLO upper"
                } else {
                    "HELLO"
                })),
                expect(Pattern::Welcome { upper }),
            ],
            Role::Client => vec![expect(Pattern::Hello), send(Frame::Line("WELCOME"))],
        }
    }
}

/// The reference model's encoder.
pub fn encode(frame: &Frame, captures: &Captures, output: &mut Vec<u8>) -> Result<(), Reason> {
    match frame {
        Frame::Line(line) => output.extend_from_slice(line.as_bytes()),
        Frame::Filler(length) => {
            let length = captures.integer(length)?;
            output.extend(std::iter::repeat_n(b'x', length as usize));
        }
        Frame::Target => {
            return Err(Reason::new("the server's URL")
                .with_expected("a codec for a connection to a server"));
        }
    }
    output.push(b'\n');
    Ok(())
}

/// The reference model's lenient decoder: the next line and the size it used, if a whole line has arrived.
pub fn decode(input: &[u8]) -> Option<(Observation, usize)> {
    let end = input.iter().position(|&byte| byte == b'\n')?;
    Some((
        Observation::Line(String::from_utf8_lossy(&input[..end]).into_owned()),
        end + 1,
    ))
}

/// The reference model at the wire, for the wire driver and export, with the line [`Frame::Target`] sends to a server.
#[cfg_attr(not(any(feature = "network", feature = "export")), allow(dead_code))]
#[derive(Default)]
pub struct EchoCodec {
    pub target: Option<String>,
}

impl base_conformance::Encoder<Echo> for EchoCodec {
    fn encode(
        &mut self,
        frame: &Frame,
        captures: &Captures,
        output: &mut Vec<u8>,
    ) -> Result<(), Reason> {
        match (frame, &self.target) {
            (Frame::Target, Some(target)) => {
                output.extend_from_slice(target.as_bytes());
                output.push(b'\n');
                Ok(())
            }
            _ => encode(frame, captures, output),
        }
    }
}

#[cfg(feature = "network")]
impl base_conformance::network::Codec<Echo> for EchoCodec {
    fn decode(&mut self, input: &[u8]) -> Option<(Observation, usize)> {
        decode(input)
    }

    fn finish(&mut self, input: &[u8]) -> Observation {
        Observation::Unterminated(input.to_vec())
    }
}

#[cfg(feature = "network")]
impl base_conformance::network::WireProtocol for Echo {
    type Codec = EchoCodec;

    const SCHEMES: &'static [base_conformance::network::Scheme] = &[
        base_conformance::network::Scheme {
            name: "echo",
            port: 7,
            tls: false,
        },
        base_conformance::network::Scheme {
            name: "echos",
            port: 7,
            tls: true,
        },
    ];

    fn server_codec(url: &base_conformance::network::ServerUrl) -> EchoCodec {
        EchoCodec {
            target: Some(format!("{} {}", url.authority(), url.request_target())),
        }
    }

    fn client_codec() -> EchoCodec {
        EchoCodec::default()
    }

    fn client_url(
        address: std::net::SocketAddr,
        tls: bool,
        case: &base_conformance::Case<Self>,
    ) -> String {
        let scheme = if tls { "echos" } else { "echo" };
        format!("{scheme}://{address}/{}", case.identifier())
    }
}
