// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{
    CaseBuilder, Feature, FeatureCondition, Metadata, Protocol, Reason, Verdict, VerdictKind,
};
use std::borrow::Cow;

/// What an implementation declares to a suite: the optional features it supports, and the verdicts other than a pass it expects, each with its reason.
///
/// Grading is strict. A test passes when its verdict is a pass or informational and the case is not listed, or when its verdict is the one listed. A non-strict verdict that is not listed fails, as h2spec's strict mode fails a missed `SHOULD`. A listed case that passes fails, saying the entry should be removed, so the list stays true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration<F> {
    features: Vec<F>,
    expected: Vec<ExpectedVerdict>,
}

impl<F: Feature> Declaration<F> {
    /// Declares `features` and the `expected` verdicts.
    pub fn new(
        features: impl IntoIterator<Item = F>,
        expected: impl IntoIterator<Item = ExpectedVerdict>,
    ) -> Self {
        Self {
            features: features.into_iter().collect(),
            expected: expected.into_iter().collect(),
        }
    }

    /// The declared features.
    pub fn features(&self) -> &[F] {
        &self.features
    }

    /// The listed verdicts.
    pub fn expected_verdicts(&self) -> &[ExpectedVerdict] {
        &self.expected
    }

    /// Whether `feature` is declared.
    pub fn declares(&self, feature: F) -> bool {
        self.features.contains(&feature)
    }

    /// The verdict listed for the case named `identifier`, if any.
    pub fn expected(&self, identifier: &str) -> Option<&ExpectedVerdict> {
        self.expected.iter().find(|entry| entry.case == identifier)
    }

    /// Whether the case described by `metadata` runs: cases of undeclared features are reported unimplemented and not run, and cases checking that a declared feature is declined do not apply.
    pub fn applicability(&self, metadata: &Metadata<F>) -> Applicability {
        match metadata.feature {
            None => Applicability::Applicable,
            Some(FeatureCondition::Requires(feature)) if self.declares(feature) => {
                Applicability::Applicable
            }
            Some(FeatureCondition::Requires(feature)) => {
                Applicability::Unimplemented(Reason::new(format!(
                    "needs {}, which the implementation does not declare",
                    feature.name()
                )))
            }
            Some(FeatureCondition::Undeclared(feature)) if self.declares(feature) => {
                Applicability::NotApplicable(Reason::new(format!(
                    "checks that {} is declined, and the implementation declares it",
                    feature.name()
                )))
            }
            Some(FeatureCondition::Undeclared(_)) => Applicability::Applicable,
        }
    }

    /// Grades the verdict of the case named `identifier` against what is declared.
    ///
    /// # Errors
    ///
    /// Why the case's test fails, beneath the verdict's own reason.
    pub fn grade(&self, identifier: &str, verdict: &Verdict) -> Result<(), Reason> {
        let kind = verdict.kind();
        let failure = match (self.expected(identifier), kind) {
            (None, VerdictKind::Pass | VerdictKind::Informational) => return Ok(()),
            (Some(entry), _) if entry.verdict == kind => return Ok(()),
            (None, _) => Reason::new(format!(
                "verdict {kind}, not listed in the implementation's expectations"
            )),
            (Some(entry), VerdictKind::Pass) => Reason::new(format!(
                "listed as {} ({}), but passes: remove the entry",
                entry.verdict, entry.reason
            )),
            (Some(entry), _) => Reason::new(format!(
                "verdict {kind}, but listed as {} ({})",
                entry.verdict, entry.reason
            )),
        };
        Err(match verdict.reason() {
            Some(reason) => failure.with_nested(reason.clone()),
            None => failure,
        })
    }

    /// Checks the listed verdicts against a suite's cases: each entry needs a reason, names one case of the suite, once, and that case must apply to the implementation. `cases` are every case's identifier with the function that builds it, so that only listed cases are built.
    ///
    /// # Errors
    ///
    /// Every problem found, nested.
    pub fn check<P: Protocol<Feature = F>>(
        &self,
        cases: &[(&str, CaseBuilder<P>)],
    ) -> Result<(), Reason> {
        let names: Vec<&str> = cases.iter().map(|(name, _)| *name).collect();
        self.check_names(&names, |index| cases[index].1().metadata().clone())
    }

    /// Checks the listed verdicts against a suite's built cases, as [`check`](Self::check) does.
    #[cfg(feature = "runner")]
    pub(crate) fn check_cases<P: Protocol<Feature = F>>(
        &self,
        cases: &[crate::Case<P>],
    ) -> Result<(), Reason> {
        let names: Vec<&str> = cases.iter().map(crate::Case::identifier).collect();
        self.check_names(&names, |index| cases[index].metadata().clone())
    }

    /// Checks the listed verdicts against the cases named `names`, whose metadata `metadata` gives by index, so that only listed cases are built.
    fn check_names(
        &self,
        names: &[&str],
        metadata: impl Fn(usize) -> Metadata<F>,
    ) -> Result<(), Reason> {
        let mut problems = Reason::new("the implementation's expectations do not match the suite");
        for (index, entry) in self.expected.iter().enumerate() {
            let case = &entry.case;
            if entry.reason.trim().is_empty() {
                problems.push(Reason::new(format!("`{case}` is listed without a reason")));
            }
            if self.expected[..index]
                .iter()
                .any(|earlier| earlier.case == *case)
            {
                problems.push(Reason::new(format!("`{case}` is listed more than once")));
            }
            match names.iter().position(|name| name == case) {
                None => problems.push(Reason::new(format!("`{case}` names no case of the suite"))),
                Some(index) => match self.applicability(&metadata(index)) {
                    Applicability::Applicable => {}
                    Applicability::Unimplemented(reason) | Applicability::NotApplicable(reason) => {
                        problems.push(
                            Reason::new(format!(
                                "`{case}` names a case that does not apply to the implementation"
                            ))
                            .with_nested(reason),
                        )
                    }
                },
            }
        }
        for (index, name) in names.iter().enumerate() {
            if names[..index].contains(name) {
                problems.push(Reason::new(format!(
                    "the suite names more than one case `{name}`"
                )));
            }
        }
        if problems.nested().is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}

/// A verdict other than a pass that an implementation expects for one case, with its reason.
///
/// A suite macro's `expect` entries are `name: non_strict("reason")` or `name: failing("reason")`:
///
/// ```
/// let entry = base_conformance::__expected_verdict!(answers_size: non_strict("answers SIZE? late"));
/// assert_eq!(entry, base_conformance::ExpectedVerdict::non_strict("answers_size", "answers SIZE? late"));
/// ```
///
/// An entry cannot mark a case unimplemented. An implementation says it does not support a feature by not declaring it, so the macro refuses the entry:
///
/// ```compile_fail
/// let entry = base_conformance::__expected_verdict!(upper_case: unimplemented("no upper case"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedVerdict {
    /// The case's identifier.
    pub case: Cow<'static, str>,
    /// The verdict expected: non-strict or fail.
    pub verdict: VerdictKind,
    /// Why, recorded where the deviation from strict grading is made.
    pub reason: Cow<'static, str>,
}

impl ExpectedVerdict {
    /// The case named `case` is expected to be non-strict, for `reason`.
    pub fn non_strict(
        case: impl Into<Cow<'static, str>>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            case: case.into(),
            verdict: VerdictKind::NonStrict,
            reason: reason.into(),
        }
    }

    /// The case named `case` is expected to fail, for `reason`.
    pub fn failing(
        case: impl Into<Cow<'static, str>>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            case: case.into(),
            verdict: VerdictKind::Fail,
            reason: reason.into(),
        }
    }
}

/// Whether a case runs for an implementation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applicability {
    /// The case runs.
    Applicable,
    /// The case needs a feature the implementation does not declare: it is not run, and is reported unimplemented.
    Unimplemented(Reason),
    /// The case checks that a feature is declined, and the implementation declares it: it is not run.
    NotApplicable(Reason),
}
