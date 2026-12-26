// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the macros' expansions call. Not part of the interface.

use crate::{Applicability, Case, CaseBuilder, CaseRun, Completed, Declaration, Prepare, Protocol};

/// Builds each of a generated suite's cases and checks the expectations against them, failing the generated `listed_verdicts` test with every problem found.
pub fn check<P: Protocol>(declaration: &Declaration<P::Feature>, cases: &[(&str, CaseBuilder<P>)]) {
    if let Err(problems) = declaration.check(cases) {
        panic!("{problems}");
    }
}

/// Runs one generated test.
pub fn test<P: Protocol, C: Prepare<P>>(
    declaration: Declaration<P::Feature>,
    name: &str,
    case: Case<P>,
    run: impl FnOnce(C) -> Completed<P>,
) {
    match evaluate(declaration, name, case, run) {
        Ok(note) => {
            if let Some(note) = note {
                println!("{note}");
            }
        }
        Err(failure) => panic!("{failure}"),
    }
}

/// Runs one generated test: a note to print when the case does not run, or why the test fails.
pub(crate) fn evaluate<P: Protocol, C: Prepare<P>>(
    declaration: Declaration<P::Feature>,
    name: &str,
    case: Case<P>,
    run: impl FnOnce(C) -> Completed<P>,
) -> Result<Option<String>, String> {
    let identifier = case.identifier();
    if identifier != name {
        return Err(format!(
            "the case of test `{name}` is named `{identifier}`; a case's identifier must be its test's name"
        ));
    }
    let (kind, reason) = match declaration.applicability(case.metadata()) {
        Applicability::Applicable => {
            let prepared = C::prepare(CaseRun::new(case, declaration.features().to_vec()))
                .map_err(|reason| format!("{name}: the case could not be prepared\n{reason}"))?;
            let outcome = run(prepared).into_outcome();
            return match declaration.grade(&outcome.identifier, &outcome.verdict) {
                Ok(()) => Ok(None),
                Err(failure) => Err(format!("{failure}\n\ntranscript:\n{}", outcome.transcript)),
            };
        }
        Applicability::Unimplemented(reason) => ("unimplemented", reason),
        Applicability::NotApplicable(reason) => ("not applicable", reason),
    };
    match declaration.expected(name) {
        Some(entry) => Err(format!(
            "`{name}` is listed as {}, but it does not run: {reason}",
            entry.verdict
        )),
        None => Ok(Some(format!("{name}: {kind}: {reason}"))),
    }
}
