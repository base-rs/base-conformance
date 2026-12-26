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

    /// Checks the listed verdicts against a suite's cases, the cases of one role, as each role's test macro lists them: each entry needs a reason, names one of the cases, once, and that case must apply to the implementation. `cases` are each case's name in the suite's list with the function that builds it. Every case is built, one at a time and dropped once checked, so that every builder runs, as a suite's own coverage counts it, and a case whose identifier is not its name is found. Each case is then built twice in a test run, here and in its own test, which costs a suite whose cases are large to build that time once more.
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
        self.check_names(
            &names,
            |index| &metadata[index],
            problems,
            |case| Reason::new(format!("`{case}` names no case of the suite")),
            true,
        )
    }

    /// Checks the listed verdicts, the implementation's expectations as a `role`, against the suite's built `cases` of that role, as [`check`](Self::check) does with the cases it builds, saying when an entry names only a case of the other role. Whether each listed case applies to the implementation is checked only when the features are `declared` for that role, as they are for the role a run tests.
    #[cfg(feature = "runner")]
    pub(crate) fn check_cases<P: Protocol<Feature = F>>(
        &self,
        cases: &[crate::Case<P>],
        role: crate::Role,
        declared: bool,
    ) -> Result<(), Reason> {
        let named: Vec<&crate::Case<P>> = cases
            .iter()
            .filter(|case| case.metadata().role == role)
            .collect();
        let names: Vec<&str> = named.iter().map(|case| case.identifier()).collect();
        self.check_names(
            &names,
            |index| named[index].metadata(),
            Reason::new(format!(
                "the implementation's {role} expectations do not match the suite's {role} cases"
            )),
            |case| {
                let missing = Reason::new(format!("`{case}` names no {role} case of the suite"));
                match cases.iter().find(|other| other.identifier() == case) {
                    Some(other) => {
                        missing.with_observed(format!("only a {} case", other.metadata().role))
                    }
                    None => missing,
                }
            },
            declared,
        )
    }

    /// Checks the listed verdicts against the cases named `names`, whose metadata `metadata` gives by index, with the problems found nested under `problems`, the problems already found, and an entry naming no case described by `missing`. Each listed case must apply to the implementation when the features are `declared` for the cases' role.
    fn check_names<'m>(
        &self,
        names: &[&str],
        metadata: impl Fn(usize) -> &'m Metadata<F>,
        mut problems: Reason,
        missing: impl Fn(&str) -> Reason,
        declared: bool,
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
                None => problems.push(missing(case)),
                Some(_) if !declared => {}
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

#[cfg(test)]
mod tests {
    use super::Declaration;
    use crate::{ExpectedVerdict, Feature, FeatureCondition, Metadata, Origin, Reason, Role};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Upper;

    impl Feature for Upper {
        const ALL: &'static [Self] = &[Upper];

        fn name(&self) -> &'static str {
            "upper"
        }
    }

    #[test]
    fn holds_listed_cases_to_the_features_only_when_they_are_declared_for_the_cases_role() {
        let metadata = Metadata {
            identifier: "upper_case".into(),
            role: Role::Server,
            reference: None,
            origin: Origin::Specification,
            feature: Some(FeatureCondition::Requires(Upper)),
        };
        let declaration = Declaration::new(
            [],
            [
                ExpectedVerdict::failing("upper_case", "x"),
                ExpectedVerdict::failing("nothing", "x"),
            ],
        );
        let check = |declared| {
            declaration.check_names(
                &["upper_case"],
                |_| &metadata,
                Reason::new("the expectations"),
                |case| Reason::new(format!("`{case}` names no case")),
                declared,
            )
        };
        assert_eq!(
            check(false).unwrap_err().to_string(),
            "the expectations\n  `nothing` names no case"
        );
        assert!(
            check(true)
                .unwrap_err()
                .to_string()
                .contains("needs upper, which the implementation does not declare")
        );
    }
}
