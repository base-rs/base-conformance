// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Shared scaffolding for conformance suites of protocol implementations.
//!
//! A suite's test peer plays the other end of a connection: it sends valid, invalid and adversarial input and grades the replies, as Autobahn|Testsuite does for WebSocket and h2spec for HTTP/2. This crate holds what every suite shares, and no suite of its own:
//!
//! - the case model: a [`Case`] is data, its metadata and [`Step`]s, which a suite's [`Protocol`] extends with its frames, observations and patterns;
//! - the interpreter and [`Session`], which run a case through an [`Exchange`] with the implementation under test;
//! - [`Verdict`]s, graded as Autobahn grades them, each failure carrying a nested [`Reason`], and [`Transcript`]s of what was exchanged;
//! - the implementation's [`Declaration`] of its optional features and expected verdicts, and strict grading against it;
//! - [`expand_cases!`], the macro machinery that expands a suite's case list into named `#[test]` functions, whether written by hand or generated from a vendored corpus as [`CorpusFile`]s.
//!
//! The optional features add the rest: `network`, the test peer's wire driver, which runs a case against a server under test named by its URL, or gives a client under test a URL of its own, over sockets; `tls`, which carries the driver over rustls with the caller's configuration; `export`, which writes a suite's cases as JSON with a versioned schema; and `runner`, the runner as a library, from which each wire suite builds its own binary, with JSON Lines and JUnit reports, `list`, `export`, and the comparison with an upstream's report. `network`, `export` and `runner` are each a module of that name, to which `tls` adds TLS in `network` and `runner`; `tls` includes `network`, and `runner` includes `network` and `export`.
//!
//! # Writing a suite
//!
//! A suite's [`Protocol`] gives the model its vocabulary: the frames the test peer sends, the observations it reads, the patterns that judge them, the handshake that opens a connection, and the optional features an implementation may declare. The [`guide`] defines `Lines`, a protocol whose server echoes each line it is sent, with `Line`, the pattern that judges a line. With it, a case is data, and a case list expands into the cases or, for an implementation's tests, into a `#[test]` per case:
//!
//! ```
//! # use base_conformance::*;
//! # use std::fmt;
//! # use std::time::Duration;
//! #
//! # #[derive(Debug)]
//! # pub enum Lines {}
//! #
//! # /// The optional features of the protocol, which an implementation declares when it supports them.
//! # #[derive(Clone, Copy, Debug, PartialEq, Eq)]
//! # pub enum Feature {
//! #     Upper,
//! # }
//! #
//! # impl base_conformance::Feature for Feature {
//! #     const ALL: &'static [Self] = &[Self::Upper];
//! #
//! #     fn name(&self) -> &'static str {
//! #         "upper"
//! #     }
//! # }
//! #
//! # /// What a case expects to observe.
//! # #[derive(Debug)]
//! # pub enum Line {
//! #     Is(&'static str),
//! # }
//! #
//! # impl fmt::Display for Line {
//! #     fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
//! #         match self {
//! #             Self::Is(line) => write!(formatter, "the line {line:?}"),
//! #         }
//! #     }
//! # }
//! #
//! # impl Pattern<Lines> for Line {
//! #     type State = ();
//! #
//! #     fn observe(&self, _: &mut (), event: &Event<Lines>, _: &Captures) -> Progress {
//! #         match (self, event) {
//! #             (Self::Is(expected), Event::Observed(line)) if line == expected => Progress::Matched(None),
//! #             (_, Event::Observed(line)) => Progress::Mismatched(Reason::new(format!("{self}")).with_observed(format!("{line:?}"))),
//! #             (_, event) => Progress::Mismatched(Reason::new(format!("{self}")).with_observed(format!("{event:?}"))),
//! #         }
//! #     }
//! # }
//! #
//! # impl Protocol for Lines {
//! #     const NAME: &'static str = "lines";
//! #     const TIMEOUT: Duration = Duration::from_secs(1);
//! #     type Feature = Feature;
//! #     type Handshake = ();
//! #     type Frame = &'static str;
//! #     type Observation = String;
//! #     type Report = String;
//! #     type Pattern = Line;
//! #
//! #     fn handshake(_: &(), _: Role, _: &[Feature]) -> Vec<Step<Self>> {
//! #         vec![connect()]
//! #     }
//! # }
//! #
//! /// A case is data: its metadata, with the requirement it checks, and its steps.
//! pub fn echoes_a_line() -> Case<Lines> {
//!     Case::server("echoes_a_line")
//!         .reference(Section::new("Lines", "2"), Level::Must, "the server MUST echo each line")
//!         .steps([open(()), send("hello"), expect(Line::Is("hello"))])
//! }
//!
//! let cases: Vec<Case<Lines>> = expand_cases! { (list) protocol: Lines;
//!     echoing {
//!         echoes_a_line => echoes_a_line(),
//!     }
//! };
//! assert_eq!(cases[0].identifier(), "echoes_a_line");
//! ```
//!
//! The [`guide`], Writing a Suite, goes on to case lists and test macros, grading, the wire driver, export, the runner and vendored corpora. The crate's own self-tests, in `tests/echo` in [its repository](https://github.com/base-rs/base-conformance), define a richer echo protocol, `Echo`, and a suite for it.
//!
//! Suites live with their protocols, each in its implementation's workspace; such as a WebSocket suite in base-http. The [proposal](https://github.com/base-rs/base-conformance/blob/main/design/proposal.md) records the design and how it was decided.
#![forbid(unsafe_code)]

mod alternative;
mod applicability;
mod body;
mod captures;
mod case;
mod case_run;
mod closure;
mod completed;
mod corpus_file;
mod counted;
mod deadline;
mod declaration;
mod encoder;
mod entry;
mod event;
mod exchange;
mod expect;
mod expected;
mod expected_verdict;
#[cfg(feature = "export")]
pub mod export;
mod feature;
mod feature_condition;
mod function;
mod integer;
mod level;
mod macros;
mod metadata;
#[cfg(feature = "network")]
pub mod network;
mod origin;
mod otherwise;
mod outcome;
mod pattern;
mod payload;
mod prepare;
mod progress;
mod protocol;
mod reason;
mod record;
mod reference;
mod role;
#[cfg(feature = "runner")]
pub mod runner;
mod section;
mod send_error;
mod session;
mod split;
mod step;
mod then;
mod transcript;
mod transmission;
mod value;
mod verdict;

#[doc(hidden)]
#[path = "private.rs"]
pub mod __private;

pub use alternative::{Alternative, on, on_closed};
pub use applicability::Applicability;
pub use body::Body;
pub use captures::Captures;
pub use case::{Case, CaseBuilder};
pub use case_run::CaseRun;
pub use closure::Closure;
pub use completed::Completed;
pub use corpus_file::CorpusFile;
pub use deadline::Deadline;
pub use declaration::Declaration;
pub use encoder::Encoder;
pub use entry::Entry;
pub use event::Event;
pub use exchange::Exchange;
pub use expect::Expect;
pub use expected::Expected;
pub use expected_verdict::ExpectedVerdict;
pub use feature::{Feature, NoFeature};
pub use feature_condition::FeatureCondition;
pub use function::Function;
pub use integer::Integer;
pub use level::Level;
pub use metadata::Metadata;
pub use origin::Origin;
pub use otherwise::Otherwise;
pub use outcome::Outcome;
pub use pattern::Pattern;
pub use payload::Payload;
pub use prepare::Prepare;
pub use progress::Progress;
pub use protocol::Protocol;
pub use reason::Reason;
pub use record::Record;
pub use reference::Reference;
pub use role::Role;
pub use section::Section;
pub use send_error::SendError;
pub use session::{Flow, Session};
pub use split::Split;
pub use step::{
    Step, capture, close_sending, connect, expect, expect_closed, expect_nothing_for,
    expect_report, milliseconds, open, seconds, send, send_bytes, transmit, wait, within,
};
pub use then::{Then, earn, end, proceed};
pub use transcript::Transcript;
pub use transmission::Transmission;
pub use value::Value;
pub use verdict::{Verdict, VerdictKind};

/// Writing a Suite, the guide to building a conformance suite on this crate.
/// It is documentation only, and holds no items.
#[cfg(any(doc, doctest))]
#[doc = ""]
#[doc = include_str!("../context/writing-a-suite.md")]
pub mod guide {}
