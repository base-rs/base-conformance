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
//! Suites live with their protocols, such as `base-http-websocket-conformance` in base-http; see the [proposal](https://github.com/base-rs/base-conformance/blob/main/design/proposal.md).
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

#[cfg(doctest)]
#[doc = include_str!("../context/writing-a-suite.md")]
struct WritingASuiteGuide;
