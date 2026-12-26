// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{FeatureCondition, Level, Origin, Reason, Reference, Role};
use std::borrow::Cow;

/// What a case says about itself, beside its steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metadata<F> {
    /// A name, unique among the suite's cases of the same role, used as the generated test's name.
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
