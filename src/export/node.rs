// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The export's tree, built from a suite's cases without failing and serialised as one value, so that every error a serializer or a suite's value raises passes through serde's own collection methods.

use crate::{
    Alternative, Body, Captures, Case, Encoder, Expect, Expected, Feature, FeatureCondition,
    Metadata, Origin, Otherwise, Payload, Protocol, Reason, Reference, Role, Split, Step, Then,
    Verdict,
};
use serde::{Serialize, Serializer};
use std::borrow::Cow;
use std::fmt::Write;
use std::time::Duration;

/// One value of the export, or of a report record.
pub(crate) enum Node<'a, S> {
    Null,
    #[cfg_attr(not(feature = "runner"), allow(dead_code))]
    Bool(bool),
    Unsigned(u64),
    Signed(i64),
    Float(f64),
    Text(Cow<'a, str>),
    Array(Vec<Self>),
    Map(Vec<(&'static str, Self)>),
    /// A value of the suite's own vocabulary, which the suite serialises.
    Suite(S),
}

impl<S: Serialize> Serialize for Node<'_, S> {
    fn serialize<T: Serializer>(&self, serializer: T) -> Result<T::Ok, T::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Unsigned(value) => serializer.serialize_u64(*value),
            Self::Signed(value) => serializer.serialize_i64(*value),
            Self::Float(value) => serializer.serialize_f64(*value),
            Self::Text(text) => serializer.serialize_str(text),
            Self::Array(items) => serializer.collect_seq(items),
            Self::Map(entries) => {
                serializer.collect_map(entries.iter().map(|(key, value)| (key, value)))
            }
            Self::Suite(value) => value.serialize(serializer),
        }
    }
}

impl<'a, S> Node<'a, S> {
    pub(crate) fn text(text: impl Into<Cow<'a, str>>) -> Self {
        Self::Text(text.into())
    }

    fn optional(text: Option<&'a str>) -> Self {
        text.map_or(Self::Null, Self::text)
    }
}

/// A value of the suite's vocabulary in a case.
pub(crate) enum SuiteValue<'a, P: Protocol> {
    Frame(&'a P::Frame),
    Handshake(&'a P::Handshake),
    Pattern(&'a P::Pattern),
}

impl<P: Protocol> Serialize for SuiteValue<'_, P>
where
    P::Frame: Serialize,
    P::Handshake: Serialize,
    P::Pattern: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Frame(frame) => frame.serialize(serializer),
            Self::Handshake(handshake) => handshake.serialize(serializer),
            Self::Pattern(pattern) => pattern.serialize(serializer),
        }
    }
}

/// A case's node.
pub(crate) type CaseNode<'a, P> = Node<'a, SuiteValue<'a, P>>;

/// Bytes as lowercase hexadecimal.
pub(crate) fn hex<S>(bytes: &[u8]) -> Node<'static, S> {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Node::Text(text.into())
}

fn seconds<S>(duration: Duration) -> Node<'static, S> {
    Node::Float(duration.as_secs_f64())
}

pub(crate) fn role<S>(role: Role) -> Node<'static, S> {
    Node::text(role.name())
}

/// A nested reason: its subject, expected and observed values, upstream's grade, and the reasons nested in it.
pub(crate) fn reason<S>(reason: &Reason) -> Node<'_, S> {
    Node::Map(vec![
        ("subject", Node::text(reason.subject())),
        ("expected", Node::optional(reason.expected())),
        ("observed", Node::optional(reason.observed())),
        ("upstream_grade", Node::optional(reason.upstream_grade())),
        (
            "nested",
            Node::Array(reason.nested().iter().map(self::reason).collect()),
        ),
    ])
}

/// A verdict: its kind, and its reason unless it is a pass.
pub(crate) fn verdict<S>(verdict: &Verdict) -> Node<'_, S> {
    let mut entries = vec![("kind", Node::text(verdict.kind().name()))];
    if let Some(reason) = verdict.reason() {
        entries.push(("reason", self::reason(reason)));
    }
    Node::Map(entries)
}

fn reference<S>(reference: Option<&Reference>) -> Node<'_, S> {
    reference.map_or(Node::Null, |reference| {
        Node::Map(vec![
            ("document", Node::text(&*reference.section.document)),
            ("section", Node::text(&*reference.section.number)),
            (
                "level",
                Node::text(reference.level.name().to_ascii_lowercase()),
            ),
            ("text", Node::text(&*reference.text)),
        ])
    })
}

pub(crate) fn origin<S>(origin: &Origin) -> Node<'_, S> {
    Node::Map(match origin {
        Origin::Specification => vec![("kind", Node::text("specification"))],
        Origin::Upstream {
            upstream,
            identifier,
        } => vec![
            ("kind", Node::text("upstream")),
            ("upstream", Node::text(&**upstream)),
            ("identifier", Node::text(&**identifier)),
        ],
        Origin::Base { reason } => vec![
            ("kind", Node::text("base")),
            ("reason", Node::text(&**reason)),
        ],
    })
}

fn feature<S, F: Feature>(feature: Option<&FeatureCondition<F>>) -> Node<'static, S> {
    feature.map_or(Node::Null, |feature| {
        Node::Map(vec![match feature {
            FeatureCondition::Requires(feature) => ("requires", Node::text(feature.name())),
            FeatureCondition::Undeclared(feature) => ("undeclared", Node::text(feature.name())),
        }])
    })
}

/// The metadata of a case, as the entries of its record.
pub(crate) fn metadata<S, F: Feature>(metadata: &Metadata<F>) -> Vec<(&'static str, Node<'_, S>)> {
    vec![
        ("identifier", Node::text(&*metadata.identifier)),
        ("role", role(metadata.role)),
        ("reference", reference(metadata.reference.as_ref())),
        ("origin", origin(&metadata.origin)),
        ("feature", feature(metadata.feature.as_ref())),
    ]
}

/// The case's encoder, made when its first frame is encoded, and the reason encoding stopped, after which later frames are not encoded, since an encoder's state would no longer be the case's.
struct Encoding<E> {
    encoder: Option<E>,
    stopped: Option<String>,
}

impl<E> Encoding<E> {
    /// The frame's entries: the frame, and its bytes or the reason it was not encoded.
    fn encode<'a, P: Protocol>(
        &mut self,
        frame: &'a P::Frame,
        make: impl FnOnce() -> E,
    ) -> CaseNode<'a, P>
    where
        E: Encoder<P>,
    {
        let frame_entry = ("frame", Node::Suite(SuiteValue::Frame(frame)));
        if let Some(reason) = &self.stopped {
            return Node::Map(vec![
                frame_entry,
                (
                    "unencoded",
                    Node::text(format!("follows a frame that was not encoded: {reason}")),
                ),
            ]);
        }
        let mut output = Vec::new();
        match self
            .encoder
            .get_or_insert_with(make)
            .encode(frame, &Captures::new(), &mut output)
        {
            Ok(()) => Node::Map(vec![frame_entry, ("bytes", hex(&output))]),
            Err(reason) => {
                let reason = reason.to_string();
                self.stopped = Some(reason.clone());
                Node::Map(vec![frame_entry, ("unencoded", Node::text(reason))])
            }
        }
    }
}

/// A case: its metadata, and its steps or, for a fallback case, the reason the model cannot express it. Each frame is given with the bytes the case's encoder makes of it, or the reason it was not encoded, such as a capture it depends on.
pub(crate) fn case<'a, P: Protocol, E: Encoder<P>>(
    case: &'a Case<P>,
    encoder: &impl Fn(Role) -> E,
) -> CaseNode<'a, P> {
    let mut entries = metadata(case.metadata());
    match case.body() {
        Body::Steps(steps) => {
            let role = case.metadata().role;
            let mut encoding = Encoding {
                encoder: None,
                stopped: None,
            };
            let steps = steps
                .iter()
                .map(|step| self::step(step, &mut encoding, || encoder(role)))
                .collect();
            entries.push(("steps", Node::Array(steps)));
        }
        Body::Function(function) => entries.push((
            "fallback",
            Node::Map(vec![("reason", Node::text(function.reason()))]),
        )),
    }
    Node::Map(entries)
}

fn step<'a, P: Protocol, E: Encoder<P>>(
    step: &'a Step<P>,
    encoding: &mut Encoding<E>,
    make: impl Fn() -> E,
) -> CaseNode<'a, P> {
    let kind = |kind: &'static str| ("step", Node::text(kind));
    Node::Map(match step {
        Step::Connect => vec![kind("connect")],
        Step::Open(handshake) => vec![
            kind("open"),
            ("handshake", Node::Suite(SuiteValue::Handshake(handshake))),
        ],
        Step::Send(transmission) => {
            let payloads = transmission
                .payloads
                .iter()
                .map(|payload| match payload {
                    Payload::Frame(frame) => encoding.encode::<P>(frame, &make),
                    Payload::Bytes(bytes) => Node::Map(vec![("bytes", hex(bytes))]),
                })
                .collect();
            let split = match &transmission.split {
                Split::At(offsets) => Node::Map(vec![(
                    "at",
                    Node::Array(
                        offsets
                            .iter()
                            .map(|&offset| Node::Unsigned(offset as u64))
                            .collect(),
                    ),
                )]),
                Split::Every(size) => Node::Map(vec![("every", Node::Unsigned(size.get() as u64))]),
            };
            vec![
                kind("send"),
                ("payloads", Node::Array(payloads)),
                ("split", split),
            ]
        }
        Step::Wait(duration) => vec![kind("wait"), ("duration_seconds", seconds(*duration))],
        Step::CloseSending => vec![kind("close_sending")],
        Step::Expect(expect) => self::expect("expect", expect),
        Step::ExpectNothing(duration) => vec![
            kind("expect_nothing"),
            ("duration_seconds", seconds(*duration)),
        ],
        Step::Report(expect) => self::expect("report", expect),
    })
}

/// An expectation's entries, after the step's kind.
fn expect<'a, P: Protocol>(
    kind: &'static str,
    expect: &'a Expect<P>,
) -> Vec<(&'static str, CaseNode<'a, P>)> {
    let otherwise = match &expect.otherwise {
        Otherwise::Requirement => Node::text("requirement"),
        Otherwise::Continue => Node::text("continue"),
        Otherwise::End(verdict) => Node::Map(vec![("end", self::verdict(verdict))]),
    };
    vec![
        ("step", Node::text(kind)),
        ("window_seconds", expect.window.map_or(Node::Null, seconds)),
        (
            "alternatives",
            Node::Array(expect.alternatives.iter().map(alternative).collect()),
        ),
        ("otherwise", otherwise),
    ]
}

fn alternative<P: Protocol>(alternative: &Alternative<P>) -> CaseNode<'_, P> {
    let expected = match &alternative.expected {
        Expected::Pattern(pattern) => Node::Map(vec![
            ("pattern", Node::Suite(SuiteValue::Pattern(pattern))),
            ("description", Node::text(pattern.to_string())),
        ]),
        Expected::Closed => Node::text("closed"),
    };
    let (then, verdict) = match &alternative.then {
        Then::Continue(verdict) => ("continue", verdict),
        Then::End(verdict) => ("end", verdict),
    };
    Node::Map(vec![
        ("expected", expected),
        ("then", Node::text(then)),
        ("verdict", self::verdict(verdict)),
        ("capture", Node::optional(alternative.capture)),
    ])
}
