// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A suite's cases in a language-independent form: JSON, with a versioned schema, generated from the Rust values, for implementations in other languages and for checking against a Lean model.
//!
//! Each case appears with its metadata and its steps, a frame both as its fields, as the suite serialises them, and as the bytes the suite's reference encoder makes of it, unless it depends on a capture, and a fallback case with its metadata and the reason the model cannot express it. The export is never read back as the source of a case.
//!
//! ```text
//! let cases = websocket_server_cases();
//! let url = ServerUrl::parse("ws://localhost/", WebSocket::SCHEMES)?;
//! let export = Export::new(&cases, |role| match role {
//!     Role::Server => WebSocket::server_codec(&url),
//!     Role::Client => WebSocket::client_codec(),
//! })
//! .server_url(url.to_string());
//! serde_json::to_writer_pretty(output, &export)?;
//! ```

pub(crate) mod node;

use crate::{Body, Case, Encoder, Integer, Protocol, Role, Value};
use node::{CaseNode, Node};
use serde::{Serialize, Serializer};
use std::fmt;

/// The version of the export's schema, which changes whenever the form of an export does.
pub const VERSION: u64 = 3;

/// The export's [JSON Schema](https://json-schema.org/draft/2020-12/schema), describing every part of the form but the suite's own frames, handshakes and patterns.
pub const SCHEMA: &str = include_str!("../schema/export.json");

/// A suite's cases, ready to serialise.
pub struct Export<'a, P: Protocol> {
    /// The root object's entries, but for the server's URL, which comes after the first five, the counts, before the cases.
    root: Vec<(&'static str, CaseNode<'a, P>)>,
    server_url: Option<(&'static str, CaseNode<'a, P>)>,
    case_count: usize,
    fallback_count: usize,
}

impl<'a, P: Protocol> Export<'a, P> {
    /// The export of `cases`, encoding each case's frames in order with a fresh encoder from `encoder` for the case's role.
    pub fn new<E: Encoder<P>>(cases: &'a [Case<P>], encoder: impl Fn(Role) -> E) -> Self {
        let fallback_count = cases
            .iter()
            .filter(|case| matches!(case.body(), Body::Function(_)))
            .count();
        let root = vec![
            ("schema", Node::text("base-conformance/export")),
            ("version", Node::Unsigned(VERSION)),
            ("suite", Node::text(P::NAME)),
            ("case_count", Node::Unsigned(cases.len() as u64)),
            ("fallback_count", Node::Unsigned(fallback_count as u64)),
            (
                "cases",
                Node::Array(
                    cases
                        .iter()
                        .map(|case| node::case(case, &encoder))
                        .collect(),
                ),
            ),
        ];
        Self {
            root,
            server_url: None,
            case_count: cases.len(),
            fallback_count,
        }
    }

    /// Records `url` as the URL of the server under test for which the server cases' frames are encoded, where their bytes depend on it, as a WebSocket opening handshake's `Host` field does.
    pub fn server_url(mut self, url: impl Into<String>) -> Self {
        self.server_url = Some(("server_url", Node::text(url.into())));
        self
    }

    /// How many cases the export holds.
    pub fn case_count(&self) -> usize {
        self.case_count
    }

    /// How many of the cases are fallback cases, written as functions over the session, which the export holds with their metadata only.
    pub fn fallback_count(&self) -> usize {
        self.fallback_count
    }
}

impl<P: Protocol> Serialize for Export<'_, P>
where
    P::Frame: Serialize,
    P::Handshake: Serialize,
    P::Pattern: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (counts, cases) = self.root.split_at(5);
        serializer.collect_map(
            counts
                .iter()
                .chain(&self.server_url)
                .chain(cases)
                .map(|(key, value)| (key, value)),
        )
    }
}

impl<P: Protocol> fmt::Debug for Export<'_, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Export")
            .field("suite", &P::NAME)
            .field("case_count", &self.case_count)
            .field("fallback_count", &self.fallback_count)
            .finish()
    }
}

/// `{"literal": 5}`, or `{"captured": "size", "offset": 1}`.
impl Serialize for Integer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node: Node<'_, ()> = match self {
            Self::Literal(value) => Node::Map(vec![("literal", Node::Unsigned(*value))]),
            Self::Captured { name, offset } => Node::Map(vec![
                ("captured", Node::text(*name)),
                ("offset", Node::Signed(*offset)),
            ]),
        };
        node.serialize(serializer)
    }
}

/// `{"integer": 5}`, or `{"bytes": "00ff"}` in hexadecimal.
impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node: Node<'_, ()> = match self {
            Self::Integer(value) => Node::Map(vec![("integer", Node::Unsigned(*value))]),
            Self::Bytes(bytes) => Node::Map(vec![("bytes", node::hex(bytes))]),
        };
        node.serialize(serializer)
    }
}
