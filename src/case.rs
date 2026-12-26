// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Protocol, Reason, Role, Session, Step, Verdict};
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// A conformance case: its metadata and what the test peer does and accepts, as data the interpreter runs.
///
/// Rust is the syntax: a case is built by constructors and builder methods, and while it is built it may use loops, helper functions and computed values, so that a family of upstream cases is one function generating a value per member. The result is data, which the same interpreter runs whether the implementation's own test started the target or the runner was given it.
///
/// ```
/// # use base_conformance::*;
/// # use std::fmt;
/// # #[derive(Debug)] struct Echo;
/// # #[derive(Debug)] struct Line(&'static str);
/// # impl fmt::Display for Line { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "the line {:?}", self.0) } }
/// # impl Pattern<Echo> for Line {
/// #     type State = ();
/// #     fn observe(&self, _: &mut (), _: &Event<Echo>, _: &Captures) -> Progress { Progress::Pending }
/// # }
/// # #[derive(Clone, Copy, Debug, PartialEq, Eq)] enum Feature {}
/// # impl base_conformance::Feature for Feature { const ALL: &'static [Self] = &[]; fn name(&self) -> &'static str { match *self {} } }
/// # impl Protocol for Echo {
/// #     const NAME: &'static str = "echo";
/// #     const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
/// #     type Feature = Feature;
/// #     type Handshake = ();
/// #     type Frame = &'static str;
/// #     type Observation = String;
/// #     type Report = ();
/// #     type Pattern = Line;
/// #     fn handshake(_: &(), _: Role, _: &[Feature]) -> Vec<Step<Echo>> { Vec::new() }
/// # }
/// fn echoes_a_line() -> Case<Echo> {
///     Case::server("echoes_a_line")
///         .reference(Section::new("Echo", "1"), Level::Must, "the server MUST echo each line")
///         .steps([
///             open(()),
///             send("hello"),
///             within(seconds(1), [on(Line("hello"), end(Verdict::Pass))]).or_continue(),
///             expect(Line("hello")).earns(Verdict::non_strict("echoed late")),
///         ])
/// }
/// assert!(matches!(echoes_a_line().body(), Body::Steps(steps) if steps.len() == 4));
/// ```
pub struct Case<P: Protocol> {
    metadata: Metadata<P::Feature>,
    body: Body<P>,
}

impl<P: Protocol> Case<P> {
    /// A case for the implementation in `role`, named `identifier`, unique in its suite and used as its test's name.
    pub fn new(identifier: impl Into<Cow<'static, str>>, role: Role) -> Self {
        Self {
            metadata: Metadata {
                identifier: identifier.into(),
                role,
                reference: None,
                origin: Origin::Specification,
                feature: None,
            },
            body: Body::Steps(Vec::new()),
        }
    }

    /// A case for a server under test.
    pub fn server(identifier: impl Into<Cow<'static, str>>) -> Self {
        Self::new(identifier, Role::Server)
    }

    /// A case for a client under test.
    pub fn client(identifier: impl Into<Cow<'static, str>>) -> Self {
        Self::new(identifier, Role::Client)
    }

    /// The requirement the case checks: its document and section, its level, and its text. A case with no reference is informational.
    pub fn reference(
        mut self,
        section: Section,
        level: Level,
        text: impl Into<Cow<'static, str>>,
    ) -> Self {
        self.metadata.reference = Some(Reference {
            section,
            level,
            text: text.into(),
        });
        self
    }

    /// Where the case comes from. The default is [`Origin::Specification`]: written from its reference's text.
    pub fn origin(mut self, origin: Origin) -> Self {
        self.metadata.origin = origin;
        self
    }

    /// The optional feature the case needs. It runs only when the implementation declares the feature, and is reported unimplemented otherwise.
    pub fn feature(mut self, feature: P::Feature) -> Self {
        self.metadata.feature = Some(FeatureCondition::Requires(feature));
        self
    }

    /// The feature the case checks is declined. It runs only when the implementation does not declare the feature.
    pub fn when_undeclared(mut self, feature: P::Feature) -> Self {
        self.metadata.feature = Some(FeatureCondition::Undeclared(feature));
        self
    }

    /// What the test peer does and accepts, in order.
    pub fn steps(mut self, steps: impl IntoIterator<Item = Step<P>>) -> Self {
        self.body = Body::Steps(steps.into_iter().collect());
        self
    }

    /// The fallback, for a case that must react in ways the model cannot express: a function over the session, with `reason` saying why the model cannot express it. It runs and reports like any other case, but is exported with its metadata only, and listings count such cases.
    pub fn function(
        mut self,
        reason: impl Into<Cow<'static, str>>,
        function: impl Fn(&mut Session<'_, P>) -> Verdict + Send + Sync + 'static,
    ) -> Self {
        self.body = Body::Function(Function {
            reason: reason.into(),
            function: Arc::new(function),
        });
        self
    }

    /// The case's name, unique in its suite.
    pub fn identifier(&self) -> &str {
        &self.metadata.identifier
    }

    /// The case's metadata: identifier, role, reference, origin and feature.
    pub fn metadata(&self) -> &Metadata<P::Feature> {
        &self.metadata
    }

    /// The case's steps, or its fallback function.
    pub fn body(&self) -> &Body<P> {
        &self.body
    }
}

impl<P: Protocol> fmt::Debug for Case<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Case")
            .field("metadata", &self.metadata)
            .field("body", &self.body)
            .finish()
    }
}

/// What a case says about itself, beside its steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata<F> {
    /// A name, unique in its suite, used as the generated test's name.
    pub identifier: Cow<'static, str>,
    /// The role of the implementation under test.
    pub role: Role,
    /// The requirement the case checks; none for an informational case.
    pub reference: Option<Reference>,
    /// Where the case comes from.
    pub origin: Origin,
    /// The feature the case needs, or checks is declined, if any.
    pub feature: Option<FeatureCondition<F>>,
}

impl<F> Metadata<F> {
    /// The level of the requirement the case checks, and informational for a case with no reference.
    pub fn level(&self) -> Level {
        self.reference
            .as_ref()
            .map_or(Level::Informational, |reference| reference.level)
    }

    /// The case's name with its origin and reference, as the first line of its reason: `fragmented_ping (Autobahn 5.1, RFC 6455 §5.5)`.
    pub fn heading(&self) -> String {
        let origin = match &self.origin {
            Origin::Specification => None,
            origin => Some(origin.to_string()),
        };
        let section = self
            .reference
            .as_ref()
            .map(|reference| reference.section.to_string());
        match (origin, section) {
            (Some(origin), Some(section)) => format!("{} ({origin}, {section})", self.identifier),
            (Some(only), None) | (None, Some(only)) => format!("{} ({only})", self.identifier),
            (None, None) => self.identifier.to_string(),
        }
    }

    /// Wraps a step's reason beneath the case's heading, naming the upstream's own grade for a ported case.
    pub(crate) fn reason(&self, reason: Reason) -> Reason {
        let grade = match &self.origin {
            Origin::Upstream { upstream, .. } => reason
                .find_upstream_grade()
                .map(|grade| format!("{upstream}'s grade: {grade}")),
            _ => None,
        };
        let mut heading = Reason::new(self.heading()).with_nested(reason);
        if let Some(grade) = grade {
            heading.push(Reason::new(grade));
        }
        heading
    }
}

/// A case's steps, or its fallback function.
pub enum Body<P: Protocol> {
    /// What the test peer does and accepts, in order, as data.
    Steps(Vec<Step<P>>),
    /// A function over the session, for what the model cannot express.
    Function(Function<P>),
}

impl<P: Protocol> fmt::Debug for Body<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Steps(steps) => formatter.debug_tuple("Steps").field(steps).finish(),
            Self::Function(function) => formatter
                .debug_tuple("Function")
                .field(&function.reason)
                .finish(),
        }
    }
}

/// A fallback case's function over the session, and why the model cannot express it.
pub struct Function<P: Protocol> {
    reason: Cow<'static, str>,
    function: Arc<SessionFunction<P>>,
}

impl<P: Protocol> Function<P> {
    /// Why the case model cannot express this case.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub(crate) fn call(&self, session: &mut Session<'_, P>) -> Verdict {
        (self.function)(session)
    }
}

/// A fallback case's function over the session.
type SessionFunction<P> = dyn Fn(&mut Session<'_, P>) -> Verdict + Send + Sync;

/// A function building one case, as a suite's case list names it.
pub type CaseBuilder<P> = fn() -> Case<P>;

/// The requirement a case checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The document and section, such as RFC 6455 section 5.5.
    pub section: Section,
    /// The requirement's level.
    pub level: Level,
    /// The requirement's text.
    pub text: Cow<'static, str>,
}

/// A section of a document, such as RFC 6455 section 5.5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The document, such as `RFC 6455`.
    pub document: Cow<'static, str>,
    /// The section's number, such as `5.5`.
    pub number: Cow<'static, str>,
}

impl Section {
    /// Section `number` of `document`.
    pub fn new(
        document: impl Into<Cow<'static, str>>,
        number: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            document: document.into(),
            number: number.into(),
        }
    }
}

impl fmt::Display for Section {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} §{}", self.document, self.number)
    }
}

/// A requirement's level, as RFC 2119 defines them, and informational for behaviour no requirement states.
///
/// An expectation that is not met ends the case with its level's verdict: fail for `MUST`, non-strict for `SHOULD`, and informational for `MAY` and for informational cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// `MUST`, `MUST NOT`, `REQUIRED`, `SHALL` or `SHALL NOT`.
    Must,
    /// `SHOULD`, `SHOULD NOT` or `RECOMMENDED`.
    Should,
    /// `MAY` or `OPTIONAL`.
    May,
    /// No requirement states the behaviour, such as a close reason's echo; the case records it.
    Informational,
}

impl Level {
    /// `MUST`, `SHOULD`, `MAY` or `informational`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Must => "MUST",
            Self::Should => "SHOULD",
            Self::May => "MAY",
            Self::Informational => "informational",
        }
    }

    /// The verdict for an unmet expectation of a requirement at this level.
    pub fn unmet(self, reason: Reason) -> Verdict {
        match self {
            Self::Must => Verdict::Fail(reason),
            Self::Should => Verdict::NonStrict(reason),
            Self::May | Self::Informational => Verdict::Informational(reason),
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Where a case comes from. Every case names its upstream, or carries the reason Base adds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Written from its reference's text, where no upstream suite has the case. The requirement is the specification's; only its encoding as a case is Base's.
    Specification,
    /// Ported from an upstream suite or corpus, such as Autobahn 5.1, h2spec `http2/6.9.2/1`, or hpack-test-case `nghttp2/story_00`.
    Upstream {
        /// The upstream, such as `Autobahn`, `h2spec` or `hpack-test-case`.
        upstream: Cow<'static, str>,
        /// The upstream's identifier for the case.
        identifier: Cow<'static, str>,
    },
    /// Beyond upstream: added by Base, for the reason given.
    Base {
        /// Why the case is needed where upstream is silent.
        reason: Cow<'static, str>,
    },
}

impl Origin {
    /// Ported from `upstream`, where it is named `identifier`.
    pub fn upstream(
        upstream: impl Into<Cow<'static, str>>,
        identifier: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::Upstream {
            upstream: upstream.into(),
            identifier: identifier.into(),
        }
    }

    /// Added by Base beyond upstream, for `reason`.
    pub fn base(reason: impl Into<Cow<'static, str>>) -> Self {
        Self::Base {
            reason: reason.into(),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Specification => formatter.write_str("specification"),
            Self::Upstream {
                upstream,
                identifier,
            } => write!(formatter, "{upstream} {identifier}"),
            Self::Base { .. } => formatter.write_str("Base"),
        }
    }
}

/// The feature a case needs, or checks is declined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureCondition<F> {
    /// The case runs only when the implementation declares the feature.
    Requires(F),
    /// The case checks the feature is declined, and runs only when the implementation does not declare it.
    Undeclared(F),
}
