// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The wire driver over loopback, with a real echo server and client as the implementation under test.

use crate::protocol::{Echo, Feature, Frame, Hello, Pattern};
use crate::tcp::{self, Behaviour};
use base_conformance::network::{ClientCase, ServerCase, ServerTarget, ServerUrl, WireProtocol};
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
    assert!(reason(&outcome).contains(&format!(
        "connecting to echo://{address}/ at {address}: observed "
    )));
    // Without a connection the case cannot check what it states, so it fails whatever its level.
    let informational = prepare::<ServerCase<Echo>>(Case::server("unreached").steps([connect()]))
        .unwrap()
        .run(address)
        .into_outcome();
    assert_eq!(informational.verdict.kind(), VerdictKind::Fail);
}

#[test]
fn connects_to_the_first_address_that_accepts() {
    let unreachable = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let address = tcp::serve(Behaviour::default());
    let url = ServerUrl::parse("echo://localhost/", Echo::SCHEMES).unwrap();
    let target = ServerTarget::at(url.clone(), vec![unreachable, address]);
    assert_eq!(target.url(), Some(&url));
    assert_eq!(target.addresses(), [unreachable, address]);
    assert_eq!(target.address(), unreachable);
    let outcome = prepare::<ServerCase<Echo>>(crate::suite::cases::echoes_a_line())
        .unwrap()
        .run(target)
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
    let neither = ServerTarget::at(url.clone(), vec![unreachable, unreachable]);
    let outcome = prepare::<ServerCase<Echo>>(server("unreached").steps([connect()]))
        .unwrap()
        .run(neither)
        .into_outcome();
    assert!(
        reason(&outcome).contains(&format!(
            "connecting to echo://localhost/ at {unreachable} or {unreachable}: observed "
        )),
        "{}",
        reason(&outcome)
    );
    assert!(
        catch_unwind(|| ServerTarget::at(url.clone(), Vec::new()))
            .unwrap_err()
            .downcast_ref::<&str>()
            .is_some_and(|message| message.contains("needs an address"))
    );
}

#[test]
fn sends_the_authority_and_request_target_of_the_servers_url() {
    let sent = |target: ServerTarget| {
        let outcome = prepare::<ServerCase<Echo>>(
            server("targets").steps([open(Hello::default()), send(Frame::Target)]),
        )
        .unwrap()
        .run(target)
        .into_outcome();
        assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
        outcome.transcript.to_string()
    };
    let url = |text: &str| ServerUrl::parse(text, Echo::SCHEMES).unwrap();
    // A server named by its address alone is requested at `/`, with the address as the authority.
    let address = tcp::serve(Behaviour::default());
    let transcript = sent(ServerTarget::new(address));
    assert!(
        transcript.contains(&format!(": \"{address} /\\n\"")),
        "{transcript}"
    );
    // A server named by its URL is requested as the URL says, at the addresses its host resolves to.
    let address = tcp::serve(Behaviour::default());
    let named = format!("echo://localhost:{}/chat?room=1", address.port());
    let transcript = sent(ServerTarget::resolve(url(&named)).unwrap());
    assert!(
        transcript.contains(&format!(
            ": \"localhost:{} /chat?room=1\\n\"",
            address.port()
        )),
        "{transcript}"
    );
    // The scheme's default port is left out of the authority.
    let transcript = sent(ServerTarget::at(
        url("echo://example.com:7"),
        vec![tcp::serve(Behaviour::default())],
    ));
    assert!(
        transcript.contains(": \"example.com /\\n\""),
        "{transcript}"
    );
    assert!(ServerTarget::resolve(url("echo://nowhere.invalid/")).is_err());
}

#[cfg(feature = "tls")]
#[test]
fn fails_a_server_named_by_a_scheme_of_tls_without_it() {
    let outcome = prepare::<ServerCase<Echo>>(server("unreached").steps([connect()]))
        .unwrap()
        .run(ServerTarget::at(
            ServerUrl::parse("echos://localhost/", Echo::SCHEMES).unwrap(),
            vec![tcp::serve(Behaviour::default())],
        ))
        .into_outcome();
    assert!(
        reason(&outcome).contains(
            "connecting to echos://localhost/: expected TLS, given by `ServerTarget::tls`, as the scheme `echos` says, observed none"
        ),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn fails_a_declared_feature_declined_in_the_handshake_whatever_the_level() {
    // The handshake is the case's precondition: an implementation declining what it declares fails, though the case states only a `SHOULD`.
    let case = Case::server("should_upper")
        .reference(Section::new("Echo", "3"), Level::Should, "x")
        .feature(Feature::Upper)
        .steps([
            open(Hello { upper: true }),
            send(Frame::Line("a")),
            expect(Pattern::Line("A")),
        ]);
    let outcome = ServerCase::prepare(CaseRun::new(case, vec![Feature::Upper]))
        .unwrap()
        .run(tcp::serve(Behaviour {
            declines_upper: true,
            ..Behaviour::default()
        }))
        .into_outcome();
    assert_eq!(
        outcome.verdict.kind(),
        VerdictKind::Fail,
        "{}",
        outcome.transcript
    );
    assert!(
        reason(&outcome).contains("handshake step"),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn grades_a_case_no_requirement_applies_to_as_informational_however_it_ends() {
    let outcome = run(
        Case::server("records").steps([
            open(Hello::default()),
            send(Frame::Line("a")),
            within(seconds(1), [on(Pattern::Line("a"), end(Verdict::Pass))]),
        ]),
        Behaviour::default(),
    );
    assert_eq!(outcome.verdict.kind(), VerdictKind::Informational);
}

#[test]
fn gives_up_accepting_a_client_that_never_connects() {
    let case = prepare::<ClientCase<Echo>>(pings())
        .unwrap()
        .connect_time_limit(milliseconds(500));
    let outcome = case
        .run(|_| {
            std::thread::sleep(milliseconds(1000));
            "never connected".to_owned()
        })
        .into_outcome();
    assert!(
        reason(&outcome).contains("accepting: expected a connection from the client under test, observed no connection within 500 ms"),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn waits_for_a_client_to_connect_longer_than_the_protocols_timeout() {
    // A client may take longer to start than one expectation's time.
    let case = prepare::<ClientCase<Echo>>(pings()).unwrap();
    let outcome = case
        .run(|url| {
            std::thread::sleep(milliseconds(2500));
            tcp::client(url)
        })
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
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
fn fails_a_step_that_needs_the_connection_before_connecting() {
    for step in [
        send(Frame::Line("a")),
        close_sending(),
        expect(Pattern::AnyLine),
        expect_nothing_for(milliseconds(10)),
    ] {
        let outcome = run(server("early").steps([step]), Behaviour::default());
        assert_eq!(outcome.verdict.kind(), VerdictKind::Fail);
        assert!(
            reason(&outcome).ends_with(
                "the connection: expected a step that connects first, observed not connected"
            ),
            "{}",
            reason(&outcome)
        );
    }
}

#[test]
fn stops_waiting_once_the_transport_closes() {
    // A pattern that ignores what does not concern it, as a report does an event of the transport, stays pending at the close; nothing can follow it, so the window is not waited out.
    let start = std::time::Instant::now();
    let outcome = run(
        server("closed").steps([
            open(Hello::default()),
            send(Frame::Line("QUIT")),
            within(
                seconds(30),
                [on(Pattern::Reported("x"), end(Verdict::Pass))],
            ),
        ]),
        Behaviour::default(),
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
    assert!(
        reason(&outcome).ends_with(
            "within 30 s: expected the report \"x\", ending with pass, observed the transport closing before anything matched"
        ),
        "{}",
        reason(&outcome)
    );
    assert_eq!(
        outcome
            .transcript
            .to_string()
            .matches("the transport closed")
            .count(),
        1
    );
}

/// A case sending 16 MiB as lines the implementation echoes as each arrives, so that it writes while the peer is still writing, as Autobahn's section 9 has an implementation echo messages of up to 16 MiB: more than both sides' socket buffers hold.
pub fn echoes_a_large_transmission() -> Case<Echo> {
    let line: &'static str = Box::leak("x".repeat(1023).into_boxed_str());
    let count = 16 * 1024;
    let transmission = (0..count).fold(Transmission::new(), |transmission, _| {
        transmission.frame(Frame::Line(line))
    });
    server("large").steps([
        open(Hello::default()),
        transmit(transmission),
        expect(Pattern::Lines(vec![line; count])),
    ])
}

/// The size of what a transcript records as sent and as received.
pub fn sizes(transcript: &Transcript<Echo>) -> (usize, usize) {
    transcript
        .entries()
        .iter()
        .fold((0, 0), |(sent, received), entry| match &entry.record {
            Record::Sent(bytes) => (sent + bytes.len(), received),
            Record::Received(bytes) => (sent, received + bytes.len()),
            _ => (sent, received),
        })
}

#[test]
fn reads_while_it_writes_to_an_implementation_that_echoes() {
    let outcome = run(echoes_a_large_transmission(), Behaviour::default());
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", reason(&outcome));
    let total = 6 + 16 * 1024 * 1024;
    assert_eq!(sizes(&outcome.transcript), (total, 8 + 16 * 1024 * 1024));
}

#[test]
fn gives_up_writing_to_an_implementation_that_does_not_read() {
    let outcome = run(
        echoes_a_large_transmission(),
        Behaviour {
            stalls: true,
            ..Behaviour::default()
        },
    );
    let note = outcome
        .transcript
        .entries()
        .iter()
        .find_map(|entry| match &entry.record {
            Record::Note(note) if note.starts_with("writing") => Some(note.to_string()),
            _ => None,
        })
        .unwrap_or_default();
    assert!(
        note.contains("writing: expected the implementation to read within 2000 ms, observed "),
        "{note}"
    );
    // What the socket took before it stalled is recorded as sent.
    let (sent, _) = sizes(&outcome.transcript);
    let taken: usize = note
        .split("observed ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|taken| taken.parse().ok())
        .unwrap();
    assert_eq!(sent, 6 + taken);
    assert!(taken > 0 && taken < 16 * 1024 * 1024);
}

#[test]
fn holds_a_bounded_amount_of_what_an_implementation_sends_while_writing() {
    // The implementation sends without end and never reads: the peer stops reading once it holds its limit, and the write fails, rather than the peer reading all it is sent.
    let outcome = run(
        echoes_a_large_transmission(),
        Behaviour {
            floods: true,
            ..Behaviour::default()
        },
    );
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("writing: expected the implementation to read within 2000 ms"),
        "{}",
        reason(&outcome)
    );
    let received: usize = outcome
        .transcript
        .entries()
        .iter()
        .map(|entry| match &entry.record {
            Record::Received(bytes) => bytes.len(),
            _ => 0,
        })
        .sum();
    // The bound holds through the case, also while it expects what never decodes.
    assert!(received < 65 * 1024 * 1024, "{received}");
    let transcript = outcome.transcript.to_string();
    assert!(
        transcript.contains("the codec has not decoded, the peer reads no more"),
        "{}",
        reason(&outcome)
    );
}

#[test]
fn gives_up_writing_to_an_implementation_that_has_closed_its_side_and_does_not_read() {
    let outcome = run(
        echoes_a_large_transmission(),
        Behaviour {
            half_closes: true,
            ..Behaviour::default()
        },
    );
    let transcript = outcome.transcript.to_string();
    assert!(
        transcript.contains("note: writing: expected the implementation to read within 2000 ms"),
        "{}",
        reason(&outcome)
    );
    assert!(transcript.contains("observed the transport closed"));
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
    assert!(reason(&split).ends_with(
        "split: expected increasing offsets from 1 within the 3 bytes encoded, observed [5]"
    ));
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
    assert!(transcript.contains("sent 1 byte: \"h\""));
    assert!(transcript.contains("sent 3 bytes: \"el\\n\""));
    assert!(transcript.contains("sent 3 bytes: \"lo\\n\""));
}

#[test]
fn writes_a_transmission_in_pieces_of_a_size() {
    let outcome = run(
        server("chopped").steps([
            open(Hello::default()),
            transmit(
                Transmission::new()
                    .frame(Frame::Line("hel"))
                    .bytes("lo\n")
                    .split_every(3),
            ),
            expect(Pattern::Lines(vec!["hel", "lo"])),
        ]),
        Behaviour::default(),
    );
    assert_eq!(outcome.verdict, Verdict::Pass);
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("sent 3 bytes: \"hel\""), "{transcript}");
    assert!(
        transcript.contains("sent 3 bytes: \"\\nlo\""),
        "{transcript}"
    );
    assert!(transcript.contains("sent 1 byte: \"\\n\""), "{transcript}");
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
