// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{
    Body, FeatureCondition, Function, Level, Metadata, Origin, Protocol, Reference, Role, Section,
    Session, Step, Verdict,
};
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
    /// A case for the implementation in `role`, named `identifier`, unique among the suite's cases of that role and used as its test's name. A server case and a client case may share an identifier, as the same upstream case run in both roles does: a case is named by its role and identifier.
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

    /// The case's name, unique among the suite's cases of its role.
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

/// A function building one case, as a suite's case list names it.
pub type CaseBuilder<P> = fn() -> Case<P>;
