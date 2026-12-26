// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Strict grading against an implementation's declaration, through what the generated tests call.

use crate::in_process::{EchoServer, Faults};
use crate::protocol::{Echo, Feature};
use crate::suite::cases;
use base_conformance::__private::{check, test};
use base_conformance::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn failure(run: impl FnOnce()) -> String {
    let payload = catch_unwind(AssertUnwindSafe(run)).expect_err("the test should fail");
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => (*payload.downcast::<&str>().expect("a panic message")).to_owned(),
    }
}

fn correct(case: CaseRun<Echo>) -> Completed<Echo> {
    case.run(&mut EchoServer::correct())
}

fn reversing(case: CaseRun<Echo>) -> Completed<Echo> {
    case.run(&mut EchoServer::new(
        true,
        Faults {
            reverses: true,
            ..Faults::default()
        },
    ))
}

fn declaration(features: &[Feature], expected: Vec<ExpectedVerdict>) -> Declaration<Feature> {
    Declaration::new(features.iter().copied(), expected)
}

#[test]
fn requires_the_case_to_be_named_as_its_test() {
    let message = failure(|| {
        test(
            declaration(&[], vec![]),
            "other",
            cases::echoes_a_line(),
            correct,
        )
    });
    assert_eq!(
        message,
        "the case of test `other` is named `echoes_a_line`; a case's identifier must be its test's name"
    );
}

#[test]
fn fails_a_listed_case_that_passes() {
    let message = failure(|| {
        test(
            declaration(
                &[],
                vec![ExpectedVerdict::failing(
                    "echoes_a_line",
                    "once reversed lines",
                )],
            ),
            "echoes_a_line",
            cases::echoes_a_line(),
            correct,
        )
    });
    assert!(
        message.starts_with(
            "listed as fail (once reversed lines), but passes: remove the entry\n\ntranscript:\n"
        ),
        "{message}"
    );
}

#[test]
fn fails_an_unlisted_non_strict_verdict() {
    let message = failure(|| {
        test(
            declaration(&[], vec![]),
            "answers_size",
            cases::answers_size(),
            reversing,
        )
    });
    assert!(
		message.starts_with("verdict non-strict, not listed in the implementation's expectations\n  answers_size (Echo §2.1)\n    step 3: expect a size, captured as `size`\n      size: expected SIZE n, observed \"5 EZIS\"\n\ntranscript:\n"),
		"{message}"
	);
}

#[test]
fn fails_a_verdict_other_than_the_one_listed() {
    let message = failure(|| {
        test(
            declaration(
                &[],
                vec![ExpectedVerdict::non_strict("echoes_a_line", "echoes late")],
            ),
            "echoes_a_line",
            cases::echoes_a_line(),
            reversing,
        )
    });
    assert!(
        message.starts_with(
            "verdict fail, but listed as non-strict (echoes late)\n  echoes_a_line (Echo §2)"
        ),
        "{message}"
    );
}

#[test]
fn passes_listed_and_informational_verdicts() {
    test(
        declaration(
            &[],
            vec![ExpectedVerdict::failing(
                "echoes_a_line",
                "reverses each line",
            )],
        ),
        "echoes_a_line",
        cases::echoes_a_line(),
        reversing,
    );
    let informational =
        || Case::server("recorded").steps([send(crate::protocol::Frame::Line("a"))]);
    test(
        declaration(&[], vec![]),
        "recorded",
        informational(),
        correct,
    );
}

#[test]
fn does_not_run_cases_that_do_not_apply() {
    let never =
        |_: CaseRun<Echo>| -> Completed<Echo> { panic!("a case that does not apply must not run") };
    test(
        declaration(&[], vec![]),
        "upper_case",
        cases::upper_case(),
        never,
    );
    test(
        declaration(&[Feature::Upper], vec![]),
        "declines_upper",
        cases::declines_upper(),
        never,
    );
    let message = failure(|| {
        test(
            declaration(&[], vec![ExpectedVerdict::failing("upper_case", "x")]),
            "upper_case",
            cases::upper_case(),
            never,
        )
    });
    assert_eq!(
        message,
        "`upper_case` is listed as fail, but it does not run: needs upper, which the implementation does not declare"
    );
}

struct Unprepared;

impl Prepare<Echo> for Unprepared {
    fn prepare(_run: CaseRun<Echo>) -> Result<Self, Reason> {
        Err(Reason::new("no listener"))
    }
}

#[test]
fn fails_a_case_that_cannot_be_prepared() {
    let message = failure(|| {
        test(
            declaration(&[], vec![]),
            "echoes_a_line",
            cases::echoes_a_line(),
            |_: Unprepared| -> Completed<Echo> { unreachable!() },
        )
    });
    assert_eq!(
        message,
        "echoes_a_line: the case could not be prepared\nno listener"
    );
}

#[test]
fn checks_listed_verdicts_against_the_suite() {
    let cases: &[(&str, CaseBuilder<Echo>)] = &[
        ("echoes_a_line", cases::echoes_a_line),
        ("upper_case", cases::upper_case),
        ("declines_upper", cases::declines_upper),
    ];
    let declaration = declaration(
        &[Feature::Upper],
        vec![
            ExpectedVerdict::failing("echoes_a_line", " "),
            ExpectedVerdict::non_strict("echoes_a_line", "twice"),
            ExpectedVerdict::failing("missing", "x"),
            ExpectedVerdict::failing("declines_upper", "x"),
            ExpectedVerdict::failing("upper_case", "fine"),
        ],
    );
    assert_eq!(declaration.expected_verdicts().len(), 5);
    assert_eq!(declaration.features(), [Feature::Upper]);
    assert_eq!(
        declaration.check(cases).unwrap_err().to_string(),
        "the implementation's expectations do not match the suite\n  `echoes_a_line` is listed without a reason\n  `echoes_a_line` is listed more than once\n  `missing` names no case of the suite\n  `declines_upper` names a case that does not apply to the implementation\n    checks that upper is declined, and the implementation declares it"
    );
    let duplicated = Declaration::<Feature>::new([], []);
    let twice: &[(&str, CaseBuilder<Echo>)] = &[
        ("echoes_a_line", cases::echoes_a_line),
        ("echoes_a_line", cases::echoes_a_line),
    ];
    assert_eq!(
        duplicated.check(twice).unwrap_err().to_string(),
        "the implementation's expectations do not match the suite\n  the suite names more than one case `echoes_a_line`"
    );
    let message = failure(|| check(&duplicated, twice));
    assert!(message.ends_with("the suite names more than one case `echoes_a_line`"));
    check(&duplicated, &twice[..1]);
    let misnamed: &[(&str, CaseBuilder<Echo>)] = &[("echoes", cases::echoes_a_line)];
    assert_eq!(
        duplicated.check(misnamed).unwrap_err().to_string(),
        "the implementation's expectations do not match the suite\n  the suite's case `echoes` is named `echoes_a_line`; a case's identifier must be its name in the suite's list"
    );
    // Every case is built, listed or not.
    let unbuildable: &[(&str, CaseBuilder<Echo>)] = &[
        ("echoes_a_line", cases::echoes_a_line),
        ("unbuildable", || panic!("the case does not build")),
    ];
    assert_eq!(
        failure(|| check(&duplicated, unbuildable)),
        "the case does not build"
    );
    let unimplemented = Declaration::new([], [ExpectedVerdict::failing("upper_case", "x")]);
    assert!(
        unimplemented
            .check(cases)
            .unwrap_err()
            .to_string()
            .contains("needs upper, which the implementation does not declare")
    );
}
