// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{
    Applicability, CaseBuilder, ExpectedVerdict, Feature, FeatureCondition, Metadata, Protocol,
    Reason, Verdict, VerdictKind,
};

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

    /// Checks the listed verdicts against a suite's cases: each entry needs a reason, names one case of the suite, once, and that case must apply to the implementation. `cases` are each case's name in the suite's list with the function that builds it. Every case is built, one at a time and dropped once checked, so that every builder runs, as a suite's own coverage counts it, and a case whose identifier is not its name is found. Each case is then built twice in a test run, here and in its own test, which costs a suite whose cases are large to build that time once more.
    ///
    /// # Errors
    ///
    /// Every problem found, nested.
    pub fn check<P: Protocol<Feature = F>>(
        &self,
        cases: &[(&str, CaseBuilder<P>)],
    ) -> Result<(), Reason> {
        let mut problems = Reason::new("the implementation's expectations do not match the suite");
        let mut names = Vec::with_capacity(cases.len());
        let mut metadata = Vec::with_capacity(cases.len());
        for &(name, build) in cases {
            let case = build();
            if case.identifier() != name {
                problems.push(Reason::new(format!(
                    "the suite's case `{name}` is named `{}`; a case's identifier must be its name in the suite's list",
                    case.identifier()
                )));
            }
            names.push(name);
            metadata.push(case.metadata().clone());
        }
        self.check_names(&names, |index| &metadata[index], problems)
    }

    /// Checks the listed verdicts against a suite's built cases, as [`check`](Self::check) does.
    #[cfg(feature = "runner")]
    pub(crate) fn check_cases<P: Protocol<Feature = F>>(
        &self,
        cases: &[crate::Case<P>],
    ) -> Result<(), Reason> {
        let names: Vec<&str> = cases.iter().map(crate::Case::identifier).collect();
        self.check_names(
            &names,
            |index| cases[index].metadata(),
            Reason::new("the implementation's expectations do not match the suite"),
        )
    }

    /// Checks the listed verdicts against the cases named `names`, whose metadata `metadata` gives by index, adding what is wrong to `problems`, the problems already found.
    fn check_names<'m>(
        &self,
        names: &[&str],
        metadata: impl Fn(usize) -> &'m Metadata<F>,
        mut problems: Reason,
    ) -> Result<(), Reason> {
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
                Some(index) => match self.applicability(metadata(index)) {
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
