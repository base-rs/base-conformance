// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The wire driver over loopback, with a real echo server and client as the implementation under test.

use crate::protocol::{Echo, Frame, Hello, Pattern};
use crate::tcp::{self, Behaviour};
use base_conformance::network::{ClientCase, ServerCase, ServerTarget};
use base_conformance::*;
use std::net::TcpListener;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The echo suite over TCP, against a fresh server for each case.
mod over_tcp {
    use super::*;

    fn run(case: ServerCase<Echo>) -> Completed<Echo> {
        case.run(tcp::serve(Behaviour::default()))
    }

    crate::echo_server_tests! { run: run, features: [Upper] }
}

fn server(identifier: &'static str) -> Case<Echo> {
    Case::server(identifier).reference(Section::new("Echo", "2"), Level::Must, "x")
}

pub fn pings() -> Case<Echo> {
    Case::client("pings")
        .reference(
            Section::new("Echo", "5"),
            Level::Must,
            "a client MUST report the reply to its ping",
        )
        .steps([
            open(Hello::default()),
            expect(Pattern::Line("ping")),
            send(Frame::Line("pong")),
            expect_report(Pattern::Reported("pong")),
        ])
}

fn prepare<C: Prepare<Echo>>(case: Case<Echo>) -> Result<C, Reason> {
    C::prepare(CaseRun::new(case, Vec::new()))
}

fn run(case: Case<Echo>, behaviour: Behaviour) -> Outcome<Echo> {
    prepare::<ServerCase<Echo>>(case)
        .unwrap()
        .run(tcp::serve(behaviour))
        .into_outcome()
}

fn reason(outcome: &Outcome<Echo>) -> String {
    outcome
        .verdict
        .reason()
        .map(ToString::to_string)
        .unwrap_or_default()
}

#[test]
fn runs_a_server_case_and_records_the_times() {
    let case = prepare::<ServerCase<Echo>>(server("echoes").steps([
        open(Hello::default()),
        wait(milliseconds(5)),
        send(Frame::Line("hello")),
        expect(Pattern::Line("hello")),
    ]))
    .unwrap();
    assert_eq!(case.case().identifier(), "echoes");
    let outcome = case
        .run(ServerTarget::new(tcp::serve(Behaviour::default())))
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass);
    let entries = outcome.transcript.entries();
    assert!(entries.iter().all(|entry| entry.at.is_some()));
    assert!(entries.windows(2).all(|pair| pair[0].at <= pair[1].at));
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("received 6 bytes: \"hello\\n\"")
    );
}

#[test]
fn refuses_a_case_of_the_other_role() {
    let server_case = prepare::<ServerCase<Echo>>(pings()).unwrap_err();
    assert_eq!(
        server_case.to_string(),
        "role: expected a server case, observed a client case"
    );
    let client_case = prepare::<ClientCase<Echo>>(server("served")).unwrap_err();
    assert_eq!(
        client_case.to_string(),
        "role: expected a client case, observed a server case"
    );
}

#[test]
fn fails_when_the_server_cannot_be_reached() {
    let address = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let outcome = prepare::<ServerCase<Echo>>(server("unreachable").steps([connect()]))
        .unwrap()
        .run(address)
        .into_outcome();
    assert!(reason(&outcome).contains(&format!("connecting to {address}: observed ")));
}

#[test]
fn connects_once() {
    let outcome = run(
        server("twice").steps([connect(), connect()]),
        Behaviour::default(),
    );
    assert!(reason(&outcome).ends_with("the case is already connected"));
}

#[test]
fn notes_sending_before_connecting() {
    let outcome = run(
        server("early").steps([
            send(Frame::Line("a")),
            close_sending(),
            expect_nothing_for(milliseconds(10)),
        ]),
        Behaviour::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Pass);
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("note: writing: observed not connected"));
    assert!(transcript.contains("note: closing the sending direction: observed not connected"));
}

#[test]
fn observes_a_reset_and_notes_what_fails_after_it() {
    let case = server("reset").steps([
        connect(),
        send(Frame::Line("hello")),
        expect_closed(),
        send(Frame::Line("again")),
        close_sending(),
    ]);
    let outcome = run(
        case,
        Behaviour {
            resets: true,
            ..Behaviour::default()
        },
    );
    assert_eq!(outcome.verdict, Verdict::Pass);
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("note: reading: "), "{transcript}");
    assert!(
        transcript.contains("observed the transport was reset"),
        "{transcript}"
    );
    assert!(
        transcript.contains("note: writing 6 bytes: observed "),
        "{transcript}"
    );
    assert!(
        transcript.contains("note: closing the sending direction: observed "),
        "{transcript}"
    );
}

#[test]
fn decodes_what_is_left_when_the_transport_closes() {
    let outcome = run(
        server("truncated").steps([connect(), expect(Pattern::AnyLine)]),
        Behaviour {
            truncates: true,
            ..Behaviour::default()
        },
    );
    assert!(
        reason(&outcome).ends_with("line: expected a line, observed \"partial\" without a newline")
    );
    let closed = run(
        server("closed").steps([connect(), expect_closed()]),
        Behaviour {
            truncates: true,
            ..Behaviour::default()
        },
    );
    assert_eq!(closed.verdict, Verdict::Pass);
    assert!(
        closed
            .transcript
            .to_string()
            .contains("observed the transport closed")
    );
}

#[test]
fn waits_no_longer_than_the_window() {
    let case = server("silent").steps([
        connect(),
        send(Frame::Line("hello")),
        within(milliseconds(50), [on(Pattern::Line("hello"), proceed())]),
    ]);
    let outcome = run(
        case,
        Behaviour {
            silent: true,
            ..Behaviour::default()
        },
    );
    assert!(
        reason(&outcome)
            .ends_with("within 50 ms: expected the line \"hello\", observed nothing that matched"),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn fails_a_case_that_cannot_be_encoded() {
    let split = run(
        server("split").steps([
            connect(),
            transmit(Transmission::new().frame(Frame::Line("ab")).split([5])),
        ]),
        Behaviour::default(),
    );
    assert!(
        reason(&split).ends_with(
            "split: expected increasing offsets within the 3 bytes encoded, observed [5]"
        )
    );
    let unordered = run(
        server("unordered").steps([
            connect(),
            transmit(Transmission::new().bytes("abcd").split([2, 1])),
        ]),
        Behaviour::default(),
    );
    assert!(reason(&unordered).ends_with("observed [2, 1]"));
    let missing = run(
        server("missing").steps([connect(), send(Frame::Filler(Integer::captured("size")))]),
        Behaviour::default(),
    );
    assert!(
        reason(&missing).ends_with("    encoding\n      capture `size` was not set"),
        "{}",
        reason(&missing)
    );
}

#[test]
fn writes_each_piece_of_a_split_transmission() {
    let outcome = run(
        server("pieces").steps([
            open(Hello::default()),
            transmit(
                Transmission::new()
                    .frame(Frame::Line("hel"))
                    .bytes("lo\n")
                    .split([1, 4]),
            ),
            expect(Pattern::Lines(vec!["hel", "lo"])),
        ]),
        Behaviour::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Pass);
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("sent 1 bytes: \"h\""));
    assert!(transcript.contains("sent 3 bytes: \"el\\n\""));
    assert!(transcript.contains("sent 3 bytes: \"lo\\n\""));
}

#[test]
fn a_server_case_has_no_client_report() {
    let outcome = run(
        server("unreported").steps([expect_report(Pattern::Reported("pong"))]),
        Behaviour::default(),
    );
    assert!(
        reason(&outcome).ends_with("expected the report \"pong\", observed nothing that matched"),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn runs_a_client_case_with_its_report() {
    let case = prepare::<ClientCase<Echo>>(pings()).unwrap();
    assert_eq!(case.case().identifier(), "pings");
    let url = case.url();
    assert_eq!(url, format!("echo://{}/pings", case.address()));
    let outcome = case.run(tcp::client).into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("observed the report \"pong\"")
    );
}

#[test]
fn waits_for_a_client_that_connects_late() {
    let case = prepare::<ClientCase<Echo>>(pings()).unwrap();
    let outcome = case
        .run(|url| {
            std::thread::sleep(milliseconds(20));
            tcp::client(url)
        })
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass);
}

#[test]
fn fails_a_client_that_never_connects() {
    let outcome = prepare::<ClientCase<Echo>>(pings())
        .unwrap()
        .run(|_| String::new())
        .into_outcome();
    assert!(reason(&outcome).ends_with("accepting: expected a connection from the client under test, observed the client finished without connecting"), "{}", reason(&outcome));
}

#[test]
fn propagates_a_panic_of_the_client() {
    let case = prepare::<ClientCase<Echo>>(pings()).unwrap();
    let panic = catch_unwind(AssertUnwindSafe(|| {
        case.run(|_| panic!("the client broke"))
    }))
    .unwrap_err();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"the client broke"));
}
