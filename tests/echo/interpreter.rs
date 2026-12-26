// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The interpreter, run in process against correct and broken echo servers.

use crate::in_process::{EchoServer, Faults};
use crate::protocol::{Echo, Feature, Frame, Hello, Pattern};
use base_conformance::*;

fn run(case: Case<Echo>, features: &[Feature], mut server: impl Exchange<Echo>) -> Outcome<Echo> {
    CaseRun::new(case, features.to_vec())
        .run(&mut server)
        .into_outcome()
}

fn must(identifier: &'static str) -> Case<Echo> {
    Case::server(identifier).reference(
        Section::new("Echo", "2"),
        Level::Must,
        "the server MUST echo each line",
    )
}

fn reason(outcome: &Outcome<Echo>) -> String {
    outcome
        .verdict
        .reason()
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn echo(identifier: &'static str) -> Case<Echo> {
    must(identifier).steps([
        open(Hello::default()),
        send(Frame::Line("hello")),
        expect(Pattern::Line("hello")),
    ])
}

#[test]
fn fails_a_step_that_needs_the_connection_before_connecting() {
    for step in [
        send(Frame::Line("a")),
        close_sending(),
        expect(Pattern::AnyLine),
        expect_nothing_for(milliseconds(10)),
    ] {
        let outcome = run(
            must("early").steps([step]),
            &[],
            EchoServer::correct().connecting(),
        );
        assert!(
            reason(&outcome).ends_with(
                "\n    the connection: expected a step that connects first, observed not connected"
            ) && reason(&outcome).contains("\n  step 1: "),
            "{}",
            reason(&outcome)
        );
    }
    // Waiting and asking for a client's report need no connection.
    let outcome = run(
        must("connects").steps([
            wait(milliseconds(1)),
            open(Hello::default()),
            send(Frame::Line("a")),
            expect(Pattern::Line("a")),
        ]),
        &[],
        EchoServer::correct().connecting(),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
}

#[test]
#[should_panic(expected = "`receive` follows a step that connects")]
fn refuses_to_receive_in_a_function_before_connecting() {
    // Were nothing received, a case expecting nothing would pass without a connection.
    let case = must("receives").function("receives before connecting", |session| {
        let _ = session.receive(milliseconds(10));
        Verdict::Pass
    });
    let mut server = EchoServer::correct().connecting();
    let _ = CaseRun::new(case, Vec::new()).run(&mut server);
}

#[test]
fn passes_a_correct_echo() {
    let completed = CaseRun::new(echo("echo"), Vec::new()).run(&mut EchoServer::correct());
    assert_eq!(completed.outcome().verdict, Verdict::Pass);
    let outcome = completed.into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass);
    assert_eq!(outcome.identifier, "echo");
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("step 1\n"), "{transcript}");
    assert!(transcript.contains("handshake step 1\n"), "{transcript}");
    assert!(
        transcript.contains("sent 6 bytes: \"hello\\n\""),
        "{transcript}"
    );
    assert!(
        transcript.contains("observed Line(\"hello\")"),
        "{transcript}"
    );
}

#[test]
fn fails_a_wrong_echo_with_a_nested_reason() {
    let case = echo("wrong_echo").origin(Origin::upstream("Echo suite", "2.1"));
    let outcome = run(
        case,
        &[],
        EchoServer::new(
            true,
            Faults {
                reverses: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(outcome.verdict.kind(), VerdictKind::Fail);
    assert_eq!(
        reason(&outcome),
        "wrong_echo (Echo suite 2.1, Echo §2)\n  step 3: expect the line \"hello\"\n    line: expected \"hello\", observed \"olleh\"\n  Echo suite's grade: WRONG LINE"
    );
}

#[test]
fn names_no_upstream_grade_for_cases_of_other_origins() {
    let case = echo("wrong_echo").origin(Origin::base("the self-tests need a case of Base's own"));
    let outcome = run(
        case,
        &[],
        EchoServer::new(
            true,
            Faults {
                reverses: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "wrong_echo (Base, Echo §2)\n  step 3: expect the line \"hello\"\n    line: expected \"hello\", observed \"olleh\""
    );
}

#[test]
fn grades_an_unmet_expectation_by_its_level() {
    let faults = Faults {
        reverses: true,
        ..Faults::default()
    };
    let should = Case::server("should")
        .reference(
            Section::new("Echo", "2"),
            Level::Should,
            "the server SHOULD echo",
        )
        .steps([
            open(Hello::default()),
            send(Frame::Line("ab")),
            expect(Pattern::Line("ab")),
        ]);
    assert_eq!(
        run(should, &[], EchoServer::new(true, faults))
            .verdict
            .kind(),
        VerdictKind::NonStrict
    );
    let may = Case::server("may")
        .reference(Section::new("Echo", "2"), Level::May, "the server MAY echo")
        .steps([
            open(Hello::default()),
            send(Frame::Line("ab")),
            expect(Pattern::Line("ab")),
        ]);
    assert_eq!(
        run(may, &[], EchoServer::new(true, faults)).verdict.kind(),
        VerdictKind::Informational
    );
}

#[test]
fn records_informational_cases() {
    let case = Case::server("recorded").steps([
        open(Hello::default()),
        send(Frame::Line("a")),
        expect(Pattern::AnyLine),
    ]);
    let outcome = run(case, &[], EchoServer::correct());
    assert_eq!(
        reason(&outcome),
        "recorded\n  no requirement applies; the behaviour is recorded in the transcript"
    );
    let reversed = Case::server("recorded").steps([
        open(Hello::default()),
        send(Frame::Line("ab")),
        expect(Pattern::Line("ab")),
    ]);
    let outcome = run(
        reversed,
        &[],
        EchoServer::new(
            true,
            Faults {
                reverses: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(outcome.verdict.kind(), VerdictKind::Informational);
}

#[test]
fn ends_with_the_verdict_of_a_matched_alternative() {
    let case = must("first_alternative").steps([
        open(Hello::default()),
        send(Frame::Line("hello")),
        within(
            seconds(1),
            [
                on(Pattern::Line("other"), end(Verdict::fail("not this"))),
                on(Pattern::Line("hello"), end(Verdict::Pass)),
            ],
        ),
        expect(Pattern::Line("never reached")),
    ]);
    assert_eq!(run(case, &[], EchoServer::correct()).verdict, Verdict::Pass);
}

#[test]
fn continues_and_earns_the_worst_verdict() {
    let case = must("earned").steps([
        open(Hello::default()),
        send(Frame::Line("a")),
        within(
            seconds(1),
            [on(
                Pattern::Line("a"),
                earn(Verdict::informational("recorded")),
            )],
        ),
        send(Frame::Line("b")),
        expect(Pattern::Line("b")).earns(Verdict::non_strict("the second line was echoed late")),
        send(Frame::Line("c")),
        within(seconds(1), [on(Pattern::Line("c"), proceed())]),
    ]);
    let outcome = run(case, &[], EchoServer::correct());
    assert_eq!(outcome.verdict.kind(), VerdictKind::NonStrict);
    assert_eq!(
        reason(&outcome),
        "earned (Echo §2)\n  step 5: expect the line \"b\", earning non-strict\n    the second line was echoed late"
    );
}

#[test]
fn an_ending_alternative_keeps_a_worse_verdict_earned_before() {
    let case = must("earned_then_ended").steps([
        open(Hello::default()),
        send(Frame::Line("a")),
        expect(Pattern::Line("a")).earns(Verdict::non_strict("earned")),
        send(Frame::Line("b")),
        within(seconds(1), [on(Pattern::Line("b"), end(Verdict::Pass))]),
    ]);
    assert_eq!(
        run(case, &[], EchoServer::correct()).verdict.kind(),
        VerdictKind::NonStrict
    );
}

#[test]
fn continues_or_ends_when_nothing_matches_in_time() {
    let silent = Faults {
        silent: true,
        ..Faults::default()
    };
    let continued = must("continued").steps([
        connect(),
        send(Frame::Line("a")),
        within(
            seconds(1),
            [on(Pattern::Line("a"), end(Verdict::fail("unexpected")))],
        )
        .or_continue(),
    ]);
    assert_eq!(
        run(continued, &[], EchoServer::new(true, silent)).verdict,
        Verdict::Pass
    );
    let ended = must("ended").steps([
        connect(),
        send(Frame::Line("a")),
        expect(Pattern::Line("a")).or_end(Verdict::non_strict("silent")),
    ]);
    assert_eq!(
        run(ended, &[], EchoServer::new(true, silent))
            .verdict
            .kind(),
        VerdictKind::NonStrict
    );
    let timed_out = must("timed_out").steps([
        connect(),
        send(Frame::Line("a")),
        within(
            milliseconds(500),
            [on(Pattern::Line("a"), proceed()), on_closed(proceed())],
        ),
    ]);
    let outcome = run(timed_out, &[], EchoServer::new(true, silent));
    assert_eq!(
        reason(&outcome),
        "timed_out (Echo §2)\n  step 3: expect within 500 ms, one of: the line \"a\"; the transport closing\n    within 500 ms: expected one of: the line \"a\"; the transport closing, observed nothing that matched"
    );
    let default_window = must("default_window").steps([connect(), expect(Pattern::Line("a"))]);
    assert_eq!(
        reason(&run(default_window, &[], EchoServer::new(true, silent))),
        "default_window (Echo §2)\n  step 2: expect the line \"a\"\n    within 2 s: expected the line \"a\", observed nothing that matched"
    );
}

#[test]
fn fails_when_every_alternative_mismatches() {
    let case = must("mismatched").steps([
        connect(),
        send(Frame::Line("a")),
        within(
            seconds(1),
            [
                on(Pattern::Line("b"), proceed()),
                on(Pattern::Size, proceed()),
            ],
        ),
    ]);
    assert_eq!(
        reason(&run(case, &[], EchoServer::correct())),
        "mismatched (Echo §2)\n  step 3: expect within 1 s, one of: the line \"b\"; a size\n    no alternative matched\n      line: expected \"b\", observed \"a\"\n      size: expected SIZE n, observed \"a\""
    );
}

#[test]
fn reports_mismatched_alternatives_and_detail_when_time_runs_out() {
    let case = must("partly").steps([
        connect(),
        send(Frame::Line("a")),
        within(
            seconds(1),
            [
                on(Pattern::Line("b"), proceed()),
                on(Pattern::Lines(vec!["a", "z"]), proceed()),
            ],
        ),
    ]);
    assert_eq!(
        reason(&run(case, &[], EchoServer::correct())),
        "partly (Echo §2)\n  step 3: expect within 1 s, one of: the line \"b\"; the lines [\"a\", \"z\"]\n    within 1 s: expected one of: the line \"b\"; the lines [\"a\", \"z\"], observed nothing that matched\n      line: expected \"b\", observed \"a\""
    );
}

#[test]
fn keeps_waiting_on_the_alternatives_that_have_not_mismatched() {
    let case = must("later").steps([
        connect(),
        send(Frame::Line("a")),
        send(Frame::Line("c")),
        within(
            seconds(1),
            [
                on(Pattern::Line("b"), proceed()),
                on(Pattern::Lines(vec!["a", "c"]), proceed()),
            ],
        ),
    ]);
    assert_eq!(run(case, &[], EchoServer::correct()).verdict, Verdict::Pass);
}

#[test]
fn matches_patterns_across_several_events() {
    let case = must("lines").steps([
        connect(),
        transmit(
            Transmission::new()
                .frame(Frame::Line("a"))
                .bytes(*b"b\n")
                .split([1]),
        ),
        expect(Pattern::Lines(vec!["a", "b"])),
    ]);
    let outcome = run(case, &[], EchoServer::correct());
    assert_eq!(outcome.verdict, Verdict::Pass);
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("sent 4 bytes: \"a\\nb\\n\"")
    );
}

#[test]
fn captures_values_for_later_frames_and_expectations() {
    let case = must("captured").steps([
        connect(),
        send(Frame::Line("SIZE?")),
        capture("size", Pattern::Size),
        send(Frame::Filler(Integer::captured("size").plus(1))),
        expect(Pattern::LineOfLength(Integer::captured("size").plus(1))),
    ]);
    assert_eq!(run(case, &[], EchoServer::correct()).verdict, Verdict::Pass);
}

#[test]
fn fails_a_capture_whose_pattern_yields_nothing() {
    let case = must("nothing_captured").steps([
        connect(),
        send(Frame::Line("a")),
        capture("line", Pattern::AnyLine),
    ]);
    assert_eq!(
        reason(&run(case, &[], EchoServer::correct())),
        "nothing_captured (Echo §2)\n  step 3: expect any line, captured as `line`\n    capture `line`: expected a value from any line, observed none"
    );
}

#[test]
fn fails_a_frame_that_cannot_be_encoded() {
    let case = Case::server("not_encoded")
        .reference(Section::new("Echo", "2"), Level::May, "x")
        .steps([connect(), send(Frame::Filler(Integer::captured("size")))]);
    let outcome = run(case, &[], EchoServer::correct());
    assert_eq!(outcome.verdict.kind(), VerdictKind::Fail);
    assert_eq!(
        reason(&outcome),
        "not_encoded (Echo §2)\n  step 2: send Filler(Captured { name: \"size\", offset: 0 })\n    encoding\n      capture `size` was not set"
    );
}

#[test]
fn expects_nothing_for_a_duration() {
    let quiet = must("quiet").steps([
        connect(),
        send(Frame::Line("a")),
        expect(Pattern::Line("a")),
        expect_nothing_for(seconds(1)),
    ]);
    assert_eq!(
        run(quiet, &[], EchoServer::correct()).verdict,
        Verdict::Pass
    );
    let chatty = must("chatty").steps([connect(), expect_nothing_for(seconds(1))]);
    let outcome = run(
        chatty,
        &[],
        EchoServer::new(
            true,
            Faults {
                chatters: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "chatty (Echo §2)\n  step 2: expect nothing for 1 s\n    for 1 s: expected nothing, observed Line(\"CHATTER\")"
    );
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("observed Line(\"CHATTER\")")
    );
    let closing = must("closing").steps([
        connect(),
        send(Frame::Line("QUIT")),
        expect_nothing_for(seconds(1)),
    ]);
    assert!(
        reason(&run(closing, &[], EchoServer::correct()))
            .ends_with("for 1 s: expected nothing, observed the transport closed")
    );
}

#[test]
fn waits_for_the_transport_to_close_ignoring_other_events() {
    let case = must("closed").steps([
        connect(),
        send(Frame::Line("a")),
        close_sending(),
        expect_closed(),
        wait(milliseconds(10)),
    ]);
    let outcome = run(case, &[], EchoServer::correct());
    assert_eq!(outcome.verdict, Verdict::Pass);
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("observed the transport closed")
    );
    let hung_up = must("hung_up").steps([
        connect(),
        send(Frame::Line("a")),
        expect(Pattern::Line("a")),
        send(Frame::Line("b")),
        expect(Pattern::Line("b")),
    ]);
    let outcome = run(
        hung_up,
        &[],
        EchoServer::new(
            true,
            Faults {
                hangs_up: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "hung_up (Echo §2)\n  step 5: expect the line \"b\"\n    line: expected a line, observed the transport closed"
    );
}

#[test]
fn ends_with_the_requirement_verdict_when_the_transport_cannot_open() {
    let outcome = run(
        echo("refused"),
        &[],
        EchoServer::new(
            true,
            Faults {
                refuses: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "refused (Echo §2)\n  step 1: open with Hello { upper: false }\n    connect\n      connection refused"
    );
}

#[test]
fn notes_failed_writes_and_closes_and_continues() {
    let case = must("broken_writes").steps([
        connect(),
        send(Frame::Line("a")),
        expect(Pattern::Line("a")),
        send(Frame::Line("b")),
        close_sending(),
        expect_nothing_for(seconds(1)),
    ]);
    let outcome = run(
        case,
        &[],
        EchoServer::new(
            true,
            Faults {
                breaks_writes: true,
                breaks_close: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(outcome.verdict, Verdict::Pass);
    let transcript = outcome.transcript.to_string();
    assert!(
        transcript.contains("note: write: observed broken pipe"),
        "{transcript}"
    );
    assert!(
        transcript.contains("note: shutdown: observed not connected"),
        "{transcript}"
    );
}

#[test]
fn expects_the_client_report() {
    let case = Case::client("reported")
        .reference(
            Section::new("Echo", "3"),
            Level::Must,
            "the client MUST report what it received",
        )
        .steps([expect_report(Pattern::Reported("hello"))]);
    let outcome = run(case, &[], EchoServer::correct().with_report("hello"));
    assert_eq!(outcome.verdict, Verdict::Pass);
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("observed the report \"hello\"")
    );
    let wrong = Case::client("reported")
        .reference(Section::new("Echo", "3"), Level::Must, "x")
        .steps([expect_report(Pattern::Reported("hello"))]);
    assert_eq!(
        reason(&run(wrong, &[], EchoServer::correct().with_report("bye"))),
        "reported (Echo §3)\n  step 1: expect a report of the report \"hello\"\n    report: expected \"hello\", observed \"bye\""
    );
    let missing = Case::client("reported")
        .reference(Section::new("Echo", "3"), Level::Must, "x")
        .steps([expect_report(Pattern::Reported("hello")).or_continue()]);
    assert_eq!(
        run(missing, &[], EchoServer::correct()).verdict,
        Verdict::Pass
    );
    let ignored = must("ignored").steps([
        connect(),
        send(Frame::Line("QUIT")),
        within(seconds(1), [on(Pattern::Reported("x"), proceed())]).or_continue(),
    ]);
    assert_eq!(
        run(ignored, &[], EchoServer::correct()).verdict,
        Verdict::Pass
    );
}

#[test]
fn negotiates_declared_features_in_the_handshake() {
    let upper = must("upper").feature(Feature::Upper).steps([
        open(Hello { upper: true }),
        send(Frame::Line("abc")),
        expect(Pattern::Line("ABC")),
    ]);
    assert_eq!(
        run(upper, &[Feature::Upper], EchoServer::correct()).verdict,
        Verdict::Pass
    );
    let declined = must("upper")
        .feature(Feature::Upper)
        .steps([open(Hello { upper: true })]);
    let outcome = run(
        declined,
        &[Feature::Upper],
        EchoServer::new(
            true,
            Faults {
                declines_upper: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "upper (Echo §2)\n  step 1: open with Hello { upper: true }\n    handshake step 2: expect a welcome in upper case\n      handshake: expected upper case, which the implementation declares, observed it declined"
    );
    let accepted = must("declined")
        .when_undeclared(Feature::Upper)
        .steps([open(Hello { upper: true })]);
    let outcome = run(
        accepted,
        &[],
        EchoServer::new(
            false,
            Faults {
                accepts_upper: true,
                ..Faults::default()
            },
        ),
    );
    assert_eq!(
        reason(&outcome),
        "declined (Echo §2)\n  step 1: open with Hello { upper: true }\n    handshake step 2: expect a welcome\n      handshake: expected a welcome, observed \"WELCOME upper\""
    );
}

#[test]
fn runs_a_fallback_function_over_the_session() {
    let case = must("fallback").function("the reply decides what to send next", |session| {
        assert_eq!(session.role(), Role::Server);
        assert!(session.features().is_empty());
        if let Flow::End(verdict) =
            session.run_steps("step", &[connect(), send(Frame::Line("SIZE?"))])
        {
            return verdict;
        }
        let size = match session.receive(seconds(1)) {
            Some(Event::Observed(crate::protocol::Observation::Line(line))) => line.len() as u64,
            other => return Verdict::fail(format!("no reply: {other:?}")),
        };
        session.captures_mut().set("size", Value::Integer(size));
        assert_eq!(session.captures().get("size"), Some(&Value::Integer(6)));
        match session.run(&send(Frame::Filler(Integer::captured("size")))) {
            Flow::Continue(_) => {}
            Flow::End(verdict) => return verdict,
        }
        assert!(session.transcript().entries().len() > 3);
        match session.receive(seconds(1)) {
            Some(Event::Observed(crate::protocol::Observation::Line(line))) if line.len() == 6 => {
                Verdict::Pass
            }
            other => Verdict::fail(format!("unexpected: {other:?}")),
        }
    });
    assert!(
        matches!(case.body(), Body::Function(function) if function.reason() == "the reply decides what to send next")
    );
    assert_eq!(run(case, &[], EchoServer::correct()).verdict, Verdict::Pass);
    let failing = must("fallback").function("x", |session| match session.receive(seconds(1)) {
        None => Verdict::fail("silent"),
        Some(_) => Verdict::Pass,
    });
    assert_eq!(
        reason(&run(
            failing,
            &[],
            EchoServer::new(
                true,
                Faults {
                    silent: true,
                    ..Faults::default()
                }
            )
        )),
        "fallback (Echo §2)\n  silent"
    );
}

#[test]
fn describes_steps() {
    let steps: Vec<Step<Echo>> = vec![
        connect(),
        open(Hello::default()),
        send(Frame::Line("a")),
        send_bytes(*b"raw"),
        transmit(
            Transmission::new()
                .frame(Frame::Line("a"))
                .bytes(*b"b")
                .split([1, 2]),
        ),
        wait(milliseconds(1500)),
        wait(std::time::Duration::from_micros(10)),
        close_sending(),
        expect(Pattern::Line("a")),
        capture("size", Pattern::Size),
        expect_closed(),
        expect_nothing_for(seconds(1)),
        within(
            seconds(1),
            [
                on(Pattern::Size, end(Verdict::fail("x"))),
                on_closed(proceed()),
            ],
        ),
        expect_report(Pattern::Reported("r")),
    ];
    let descriptions: Vec<String> = steps.iter().map(ToString::to_string).collect();
    assert_eq!(
        descriptions,
        [
            "connect",
            "open with Hello { upper: false }",
            "send Line(\"a\")",
            "send \"raw\"",
            "send Line(\"a\"), \"b\", split at [1, 2]",
            "wait 1500 ms",
            "wait 10µs",
            "close the sending direction",
            "expect the line \"a\"",
            "expect a size, captured as `size`",
            "expect the transport closing",
            "expect nothing for 1 s",
            "expect within 1 s, one of: a size, ending with fail; the transport closing",
            "expect a report of the report \"r\"",
        ]
    );
    let debug = format!("{steps:?}");
    for name in [
        "Connect",
        "Open(",
        "Send(Transmission { payloads: [Frame(Line(\"a\"))]",
        "Bytes([114, 97, 119])",
        "Wait(",
        "CloseSending",
        "Expect(Expect { window: None",
        "Pattern(the line \"a\")",
        "capture: Some(\"size\")",
        "Closed",
        "ExpectNothing(",
        "Report(",
    ] {
        assert!(debug.contains(name), "{name} in {debug}");
    }
    assert_eq!(
        Transmission::<Echo>::new()
            .bytes(*b"abc")
            .split_every(2)
            .to_string(),
        "\"abc\", split in 2-byte pieces"
    );
    assert_eq!(
        format!("{:?}", Transmission::<Echo>::default()),
        "Transmission { payloads: [], split: At([]) }"
    );
}

#[test]
fn describes_cases() {
    let case = echo("described")
        .origin(Origin::upstream("Echo suite", "1"))
        .feature(Feature::Upper);
    let debug = format!("{case:?}");
    assert!(debug.contains("identifier: \"described\""), "{debug}");
    assert!(debug.contains("Steps(["), "{debug}");
    let fallback = must("fallback").function("why", |_| Verdict::Pass);
    assert!(format!("{fallback:?}").contains("Function(\"why\")"));
    let metadata = case.metadata();
    assert_eq!(metadata.level(), Level::Must);
    assert_eq!(metadata.heading(), "described (Echo suite 1, Echo §2)");
    assert_eq!(Case::<Echo>::client("bare").metadata().heading(), "bare");
    assert_eq!(
        Case::<Echo>::client("bare")
            .origin(Origin::base("x"))
            .metadata()
            .heading(),
        "bare (Base)"
    );
    assert_eq!(Origin::Specification.to_string(), "specification");
    assert_eq!(
        [Level::Must, Level::Should, Level::May, Level::Informational]
            .map(|level| level.to_string()),
        ["MUST", "SHOULD", "MAY", "informational"]
    );
    let run = CaseRun::new(echo("described"), vec![Feature::Upper]);
    assert_eq!(run.case().identifier(), "described");
    assert_eq!(run.features(), [Feature::Upper]);
    assert!(format!("{run:?}").starts_with("CaseRun { case: Case"));
}

#[test]
fn transcripts_display_times_and_records() {
    let mut transcript = Transcript::<Echo>::default();
    transcript.push(
        Some(std::time::Duration::from_millis(1500)),
        Record::Received(b"x\n".to_vec()),
    );
    transcript.push(None, Record::Observed(Event::Closed(Closure::Reset)));
    transcript.push(None, Record::Note("n".into()));
    assert_eq!(
        transcript.to_string(),
        "  1.500000 s  received 2 bytes: \"x\\n\"\n              observed the transport was reset\n              note: n"
    );
    let debug = format!("{transcript:?}");
    assert!(
        debug.contains("Received([120, 10])")
            && debug.contains("Closed(Reset)")
            && debug.contains("Note(\"n\")"),
        "{debug}"
    );
    let steps = Transcript::<Echo>::new();
    assert!(steps.entries().is_empty());
    let mut marked = Transcript::<Echo>::new();
    marked.push(
        None,
        Record::Step {
            label: "step",
            number: 1,
        },
    );
    marked.push(None, Record::Sent(Vec::new()));
    assert!(format!("{marked:?}").contains("Step { label: \"step\", number: 1 }"));
}

#[test]
#[should_panic(expected = "`or_continue` applies to expectations, not to wait 1 s")]
fn refuses_or_continue_on_other_steps() {
    let _ = wait::<Echo>(seconds(1)).or_continue();
}

#[test]
#[should_panic(expected = "`earns` applies to expectations whose alternatives continue the case")]
fn refuses_earning_on_ending_alternatives() {
    let _ = within::<Echo>(seconds(1), [on(Pattern::Size, end(Verdict::Pass))])
        .earns(Verdict::non_strict("x"));
}

/// An exchange that relies on the trait's defaults: it keeps no time and has no client report.
struct Defaults;

impl Exchange<Echo> for Defaults {
    fn connect(&mut self, _: &mut Transcript<Echo>) -> Result<(), Reason> {
        Ok(())
    }

    fn send(
        &mut self,
        _: &Transmission<Echo>,
        _: &Captures,
        _: &mut Transcript<Echo>,
    ) -> Result<(), SendError> {
        Ok(())
    }

    fn close_sending(&mut self, _: &mut Transcript<Echo>) -> Result<(), Reason> {
        Ok(())
    }

    fn wait(&mut self, _: std::time::Duration) {}

    fn deadline(&self, _: std::time::Duration) -> Deadline {
        Deadline::none()
    }

    fn receive(&mut self, _: &Deadline, _: &mut Transcript<Echo>) -> Option<Event<Echo>> {
        None
    }
}

#[test]
fn an_exchange_without_a_client_report_reports_nothing() {
    let case = Case::client("unreported")
        .reference(Section::new("Echo", "3"), Level::Must, "x")
        .steps([expect_report(Pattern::Reported("hello"))]);
    let outcome = CaseRun::new(case, Vec::new())
        .run(&mut Defaults)
        .into_outcome();
    assert!(
        reason(&outcome)
            .ends_with("within 2 s: expected the report \"hello\", observed nothing that matched")
    );
    assert!(
        outcome
            .transcript
            .entries()
            .iter()
            .all(|entry| entry.at.is_none())
    );
}
