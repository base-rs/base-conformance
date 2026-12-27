// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A run of clients the suite routes to its cases itself, as the echo suite would route them: on each connection, the client's first line says what it asks for.

use crate::protocol::{Echo, Frame, Hello, Pattern};
use crate::runner::{directory, path, pings_in_upper_case, record, records};
use base_conformance::network::ClientCase;
use base_conformance::runner::{CaseState, ClientRun, ROUTED_USAGE, Runner};
use base_conformance::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

/// A client case that the client under test passes by answering the peer's ping.
fn pinged(identifier: &'static str) -> Case<Echo> {
    Case::client(identifier)
        .reference(Section::new("Echo", "5"), Level::Must, "x")
        .steps([
            open(Hello::default()),
            expect(Pattern::Line("ping")),
            send(Frame::Line("pong")),
        ])
}

fn cases() -> Vec<Case<Echo>> {
    vec![
        // A server case, which a run of clients leaves out.
        crate::suite::cases::echoes_a_line(),
        pinged("pings"),
        pinged("pings_again"),
        pings_in_upper_case(),
        Case::client("panics")
            .reference(Section::new("Echo", "5"), Level::Must, "x")
            .function("panics", |_| panic!("the suite's mistake")),
    ]
}

fn runner() -> Runner<Echo> {
    let runner = Runner::new(cases);
    #[cfg(feature = "tls")]
    let runner = runner.tls_provider(crate::tls::provider());
    runner
}

fn arguments(arguments: &[&str]) -> Vec<String> {
    arguments
        .iter()
        .map(|&argument| argument.to_owned())
        .collect()
}

/// A run of clients routed by a listener on loopback.
fn start(options: &[&str]) -> (ClientRun<Echo>, TcpListener, String) {
    start_with(&runner(), options)
}

/// A run of `runner`'s clients routed by a listener on loopback.
fn start_with(runner: &Runner<Echo>, options: &[&str]) -> (ClientRun<Echo>, TcpListener, String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let authority = listener.local_addr().unwrap().to_string();
    let run = runner
        .clients(arguments(options), &authority, "native")
        .unwrap();
    (run, listener, authority)
}

/// Where the case `identifier` stands, as the suite answers it.
fn state(run: &ClientRun<Echo>, identifier: &str) -> String {
    match run.state(identifier) {
        CaseState::NotOffered => "404".to_owned(),
        CaseState::Pending => "pending".to_owned(),
        CaseState::Ran(verdict) => format!("409 {}", verdict.kind().name()),
    }
}

/// Serves the client under test until it stops connecting: `HELLO /cases/ID` runs the case when it is pending, whose handshake judges that line; `CASES` lists the cases the run offers, and `STATUS ID` says where a case stands. The errors it logged, as a suite logs them and goes on.
fn serve(run: &mut ClientRun<Echo>, listener: &TcpListener) -> Vec<String> {
    let mut log = Vec::new();
    while let Some(connection) = run.accept(listener).transpose() {
        let mut connection = match connection {
            Ok(connection) => connection,
            Err(reason) => {
                log.push(reason.to_string());
                continue;
            }
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        if let Err(reason) = connection.read_until(|read| read.contains(&b'\n'), 256, deadline) {
            log.push(reason.to_string());
            continue;
        }
        let read = connection.read();
        let end = read.iter().position(|&byte| byte == b'\n').unwrap();
        let line = String::from_utf8_lossy(&read[..end]).into_owned();
        let reply = if let Some(identifier) = line.strip_prefix("HELLO /cases/") {
            if run.state(identifier) == CaseState::Pending {
                run.run(identifier, connection).unwrap();
                continue;
            }
            state(run, identifier)
        } else if let Some(identifier) = line.strip_prefix("STATUS ") {
            state(run, identifier)
        } else if line == "CASES" {
            let cases: Vec<String> = run
                .cases()
                .map(|metadata| metadata.identifier.to_string())
                .collect();
            cases.join(" ")
        } else {
            "400".to_owned()
        };
        if let Err(reason) = connection.write_all(format!("{reply}\n").as_bytes(), deadline) {
            log.push(reason.to_string());
        }
        connection.close();
    }
    log
}

/// The lines the suite sends, until it closes the connection.
fn lines(stream: impl Read) -> Vec<String> {
    BufReader::new(stream)
        .lines()
        .map_while(Result::ok)
        .collect()
}

/// Sends `text`, and a newline, on a connection of its own, as the client under test: the lines the suite replies with.
fn ask(authority: &str, text: &str) -> Vec<String> {
    let mut stream = TcpStream::connect(authority).unwrap();
    // A suite that never accepts the connection gives no lines, rather than holding the test.
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(format!("{text}\n").as_bytes()).unwrap();
    lines(stream)
}

#[test]
fn routes_a_client_to_its_cases() {
    let files = directory("routed");
    let report = path(&files, "report.jsonl");
    let junit = path(&files, "report.xml");
    let transcripts = path(&files, "transcripts");
    let (mut run, listener, authority) = start(&[
        "--report",
        &report,
        "--junit",
        &junit,
        "--transcripts",
        &transcripts,
        "--client-connect-time-limit",
        "0.5",
    ]);
    assert_eq!(run.url(), format!("echo://{authority}"));
    assert_eq!(
        format!("{run:?}"),
        format!("ClientRun {{ url: \"echo://{authority}\", cases: 4, .. }}")
    );
    // The cases the run does not offer are recorded at once.
    let header = records(&report);
    assert_eq!(header.len(), 2);
    assert_eq!(
        header[0]["target"],
        serde_json::json!({"role": "client", "url": format!("echo://{authority}"), "routing": "native"})
    );
    assert_eq!(header[1]["identifier"], "pings_in_upper_case");
    assert_eq!(run.state("pings_in_upper_case"), CaseState::NotOffered);
    assert_eq!(run.state("echoes_a_line"), CaseState::NotOffered);
    assert_eq!(run.state("pings"), CaseState::Pending);
    assert!(!run.complete());
    let client = thread::spawn(move || {
        [
            ask(&authority, "CASES"),
            ask(&authority, "STATUS pings"),
            // The ping arrives with the request the suite routes by, so the case finds it already read.
            ask(&authority, "HELLO /cases/pings\nping"),
            ask(&authority, "STATUS pings"),
            ask(&authority, "HELLO /cases/pings"),
            ask(&authority, "HELLO /cases/nothing"),
            ask(&authority, "HELLO /cases/panics"),
            ask(&authority, "STATUS panics"),
            ask(&authority, "GOODBYE"),
        ]
    });
    let log = serve(&mut run, &listener);
    let replies = client.join().unwrap();
    assert_eq!(log, Vec::<String>::new());
    assert_eq!(
        replies,
        [
            vec!["pings pings_again panics"],
            vec!["pending"],
            vec!["WELCOME", "pong"],
            vec!["409 pass"],
            vec!["409 pass"],
            vec!["404"],
            vec![],
            vec!["409 fail"],
            vec!["400"],
        ]
    );
    assert_eq!(run.state("pings"), CaseState::Ran(&Verdict::Pass));
    assert!(!run.complete());
    let mut output = Vec::new();
    assert_eq!(run.finish(&mut output), Ok(false));
    let summary = String::from_utf8(output).unwrap();
    assert!(
        summary.starts_with(&format!("echo: 4 cases against a client connecting to echo://{}\npass: 1, non-strict: 0, informational: 0, unimplemented: 1, fail: 2, not applicable: 0\n2 unexpected\n", listener.local_addr().unwrap())),
        "{summary}"
    );
    assert!(
        summary.contains("pings_again: ")
            && summary.contains(
                "the client under test: expected a connection for the case, observed none before the run ended"
            ),
        "{summary}"
    );
    let records = records(&report);
    assert_eq!(records.len(), 5);
    assert_eq!(record(&records, "pings")["verdict"]["kind"], "pass");
    assert_eq!(
        record(&records, "pings_again")["verdict"]["reason"]["nested"][0]["subject"],
        "the client under test"
    );
    assert_eq!(
        record(&records, "panics")["verdict"]["reason"]["nested"][0]["observed"],
        "the suite's mistake"
    );
    // The transcript records what the suite read to route the connection.
    let transcript = std::fs::read_to_string(files.join("transcripts/client/pings.txt")).unwrap();
    assert!(transcript.contains("HELLO /cases/pings"), "{transcript}");
    let junit = std::fs::read_to_string(&junit).unwrap();
    assert!(
        junit.contains("failures=\"2\" skipped=\"1\"")
            && junit.contains(&format!(
                "<property name=\"url\" value=\"echo://{}\"/>",
                listener.local_addr().unwrap()
            )),
        "{junit}"
    );
}

#[test]
fn restarts_the_wait_after_each_connection() {
    let files = directory("routed-wait");
    let report = path(&files, "report.jsonl");
    let (mut run, listener, authority) = start(&[
        "--report",
        &report,
        "--case",
        "pings",
        "--case",
        "pings_again",
        "--client-connect-time-limit",
        "0.6",
    ]);
    let start = Instant::now();
    let client = thread::spawn(move || {
        // The client asks for longer than the wait in all, but never waits as long between connections.
        for _ in 0..4 {
            thread::sleep(Duration::from_millis(250));
            assert_eq!(ask(&authority, "CASES"), ["pings pings_again"]);
        }
        thread::sleep(Duration::from_millis(250));
        // A connection that closes before it asks is logged, and the wait goes on.
        drop(TcpStream::connect(&authority).unwrap());
        thread::sleep(Duration::from_millis(250));
        assert_eq!(
            ask(&authority, "HELLO /cases/pings\nping"),
            ["WELCOME", "pong"]
        );
        thread::sleep(Duration::from_millis(250));
        assert_eq!(
            ask(&authority, "HELLO /cases/pings_again\nping"),
            ["WELCOME", "pong"]
        );
    });
    let log = serve(&mut run, &listener);
    client.join().unwrap();
    assert!(start.elapsed() > Duration::from_millis(1500));
    assert_eq!(
        log,
        [
            "reading from the client under test, having read 0 bytes: expected what was awaited, observed the client closed the connection"
        ]
    );
    assert!(run.complete());
    let mut output = Vec::new();
    assert_eq!(run.finish(&mut output), Ok(true));
    let summary = String::from_utf8(output).unwrap();
    assert!(
        summary.ends_with(
            "partial: only the cases named by `--case` ran, so the report is not evidence\n"
        ),
        "{summary}"
    );
}

#[test]
fn restarts_the_wait_when_a_case_returns() {
    // The case runs longer than the wait, and the client connects again only after it ends.
    let slow = Runner::new(|| {
        vec![
            Case::client("pings_slowly")
                .reference(Section::new("Echo", "5"), Level::Must, "x")
                .steps([
                    open(Hello::default()),
                    wait(milliseconds(600)),
                    expect(Pattern::Line("ping")),
                    send(Frame::Line("pong")),
                ]),
        ]
    });
    let files = directory("routed-slow");
    let report = path(&files, "report.jsonl");
    let (mut run, listener, authority) = start_with(
        &slow,
        &["--report", &report, "--client-connect-time-limit", "0.4"],
    );
    let client = thread::spawn(move || {
        let pinged = ask(&authority, "HELLO /cases/pings_slowly\nping");
        thread::sleep(Duration::from_millis(200));
        (pinged, ask(&authority, "STATUS pings_slowly"))
    });
    let log = serve(&mut run, &listener);
    let (pinged, status) = client.join().unwrap();
    assert_eq!(log, Vec::<String>::new());
    assert_eq!(pinged, ["WELCOME", "pong"]);
    assert_eq!(status, ["409 pass"]);
}

#[test]
fn ends_the_wait_on_a_listener_that_keeps_failing() {
    let files = directory("routed-failing");
    let report = path(&files, "report.jsonl");
    let (run, _, _) = start(&["--report", &report, "--client-connect-time-limit", "0.2"]);
    // A listener that is not a socket fails each time it accepts, which restarts nothing.
    #[cfg(unix)]
    {
        let null = std::fs::File::open("/dev/null").unwrap();
        let null = TcpListener::from(std::os::fd::OwnedFd::from(null));
        let start = Instant::now();
        let mut errors = Vec::new();
        while let Some(connection) = run.accept(&null).transpose() {
            errors.push(connection.unwrap_err().to_string());
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        // Each failure is tried again no sooner than accepting polls, so the loop does not spin.
        assert!(
            !errors.is_empty() && errors.len() <= 200,
            "{}",
            errors.len()
        );
        assert!(
            errors[0].starts_with("accepting: observed "),
            "{}",
            errors[0]
        );
    }
}

#[test]
fn refuses_to_run_a_case_it_does_not_offer_or_has_run() {
    let files = directory("routed-refused");
    let report = path(&files, "report.jsonl");
    let (mut run, listener, authority) = start(&["--report", &report, "--case", "pings"]);
    let client = thread::spawn(move || {
        let pinged = ask(&authority, "HELLO /cases/pings\nping");
        let held: Vec<TcpStream> = (0..2)
            .map(|_| TcpStream::connect(&authority).unwrap())
            .collect();
        (pinged, held)
    });
    // The case reads the request it routes by itself, as nothing was read first.
    let first = run.accept(&listener).unwrap().unwrap();
    run.run("pings", first).unwrap();
    let (second, third) = (
        run.accept(&listener).unwrap().unwrap(),
        run.accept(&listener).unwrap().unwrap(),
    );
    let (pinged, _held) = client.join().unwrap();
    assert_eq!(pinged, ["WELCOME", "pong"]);
    assert_eq!(
        run.run("nothing", second).unwrap_err().to_string(),
        "running the client case `nothing`: expected a case the run offers"
    );
    assert_eq!(
        run.run("pings", third).unwrap_err().to_string(),
        "running the client case `pings`: expected a case that has not run, observed it has run"
    );
    assert!(run.complete());
    assert_eq!(run.finish(&mut Vec::new()), Ok(true));
}

#[test]
fn bounds_each_call_by_its_deadline() {
    let files = directory("routed-deadlines");
    let report = path(&files, "report.jsonl");
    let (run, listener, authority) = start(&["--report", &report]);
    let (written, unread) = std::sync::mpsc::channel::<()>();
    let client = thread::spawn(move || {
        // A byte at a time, often enough that no read waits long, but never a whole line.
        let mut trickle = TcpStream::connect(&authority).unwrap();
        for _ in 0..60 {
            trickle.write_all(b"x").unwrap();
            thread::sleep(Duration::from_millis(50));
        }
        // More than the suite reads at most, without a line.
        TcpStream::connect(&authority)
            .unwrap()
            .write_all(&[b'x'; 100])
            .unwrap();
        // A client that never reads.
        let silent = TcpStream::connect(&authority).unwrap();
        // A client that closes with what the suite sent unread, which resets the connection.
        let reset = TcpStream::connect(&authority).unwrap();
        unread.recv().unwrap();
        drop(reset);
        (trickle, silent)
    });
    let mut trickle = run.accept(&listener).unwrap().unwrap();
    let start = Instant::now();
    let reason = trickle
        .read_until(
            |read| read.contains(&b'\n'),
            1024,
            Instant::now() + Duration::from_millis(300),
        )
        .unwrap_err()
        .to_string();
    // Bytes arrive for 3 s: a read waiting for each would have read them all.
    assert!(start.elapsed() < Duration::from_millis(1500));
    assert!(
        reason.ends_with("bytes: expected what was awaited by the deadline, observed nothing more")
            && !trickle.read().is_empty(),
        "{reason}"
    );
    let mut long = run.accept(&listener).unwrap().unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    assert_eq!(
        long.read_until(|read| read.contains(&b'\n'), 10, deadline)
            .unwrap_err()
            .to_string(),
        "reading from the client under test, having read 10 bytes: expected what was awaited within 10 bytes, observed more"
    );
    let mut silent = run.accept(&listener).unwrap().unwrap();
    assert!(format!("{silent:?}").starts_with("Connection { read: 0, accepted: "));
    // A client that sends nothing leaves a read waiting until the deadline.
    assert_eq!(
        silent
            .read_until(
                |read| read.contains(&b'\n'),
                1024,
                Instant::now() + Duration::from_millis(100)
            )
            .unwrap_err()
            .to_string(),
        "reading from the client under test, having read 0 bytes: expected what was awaited by the deadline, observed nothing more"
    );
    let start = Instant::now();
    let reason = silent
        .write_all(
            &vec![b'x'; 64 * 1024 * 1024],
            Instant::now() + Duration::from_millis(300),
        )
        .unwrap_err()
        .to_string();
    assert!(start.elapsed() < Duration::from_millis(1500));
    assert!(
        reason.starts_with("writing 67108864 bytes to the client under test: expected the client to take them by the deadline, observed "),
        "{reason}"
    );
    let mut reset = run.accept(&listener).unwrap().unwrap();
    reset.write_all(b"unread\n", deadline).unwrap();
    written.send(()).unwrap();
    let reason = reset
        .read_until(|_| false, 1024, deadline)
        .unwrap_err()
        .to_string();
    assert!(
        reason.starts_with("reading from the client under test, having read 0 bytes: observed "),
        "{reason}"
    );
    let reason = reset
        .write_all(b"more\n", deadline)
        .unwrap_err()
        .to_string();
    assert!(
        reason.starts_with("writing 5 bytes to the client under test: observed "),
        "{reason}"
    );
    let _held = client.join().unwrap();
    // Once the deadline has passed, nothing more is read or written.
    let passed = Instant::now();
    assert!(
        trickle
            .write_all(b"late\n", passed)
            .unwrap_err()
            .to_string()
            .ends_with("observed 0 taken")
    );
}

#[test]
fn runs_a_case_on_a_connection_it_accepted() {
    let files = directory("routed-on");
    let report = path(&files, "report.jsonl");
    let (run, listener, authority) = start(&["--report", &report]);
    let client = thread::spawn(move || {
        // The request and the ping arrive apart, both before the case begins.
        let mut stream = TcpStream::connect(&authority).unwrap();
        stream.write_all(b"HELLO /cases/pings\n").unwrap();
        thread::sleep(Duration::from_millis(200));
        stream.write_all(b"ping\n").unwrap();
        [lines(stream), ask(&authority, "HELLO /cases/pings\nping")]
    });
    let mut connection = run.accept(&listener).unwrap().unwrap();
    connection
        .read_until(
            |read| read.ends_with(b"ping\n"),
            256,
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
    let outcome = ClientCase::on(CaseRun::new(pinged("pings"), Vec::new()), connection)
        .unwrap()
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
    // Each piece read before the case is recorded at the time it arrived, counted from the connection's acceptance.
    let received: Vec<(Duration, Vec<u8>)> = outcome
        .transcript
        .entries()
        .iter()
        .filter_map(|entry| match &entry.record {
            Record::Received(bytes) => Some((entry.at.unwrap(), bytes.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        received
            .iter()
            .map(|(_, bytes)| bytes.as_slice())
            .collect::<Vec<_>>(),
        [b"HELLO /cases/pings\n".as_slice(), b"ping\n"]
    );
    assert!(received[0].0 < Duration::from_millis(100), "{received:?}");
    assert!(
        received[1].0 - received[0].0 >= Duration::from_millis(150),
        "{received:?}"
    );
    let connection = run.accept(&listener).unwrap().unwrap();
    assert_eq!(
        ClientCase::on(
            CaseRun::new(crate::suite::cases::echoes_a_line(), Vec::new()),
            connection
        )
        .unwrap_err()
        .to_string(),
        "role: expected a client case, observed a server case"
    );
    let replies = client.join().unwrap();
    assert_eq!(replies[0], ["WELCOME", "pong"]);
}

#[test]
fn refuses_what_a_routed_run_cannot_do() {
    let files = directory("routed-arguments");
    let report = path(&files, "report.jsonl");
    let error = |options: &[&str], routing: &str| {
        runner()
            .clients(arguments(options), "localhost:9001", routing)
            .unwrap_err()
            .to_string()
    };
    for routing in ["Native", "", "na_tive", "1st"] {
        assert_eq!(
            error(&["--report", &report], routing),
            format!("the routing `{routing}`: expected a lower-case token, such as `native`")
        );
    }
    let error_at = |authority: &str| {
        runner()
            .clients(arguments(&["--report", &report]), authority, "native")
            .unwrap_err()
            .to_string()
    };
    for authority in ["", "ws://h:1", "h:1/x", "h:1?x", "h:1#x", "u@h:1", "h :1"] {
        assert_eq!(
            error_at(authority),
            format!(
                "the authority `{authority}`: expected a host and port, such as `localhost:9001`"
            )
        );
    }
    let targetless = "the target: expected none, as the suite routes the client under test, which connects to it";
    assert_eq!(
        error(&["--server", "echo://127.0.0.1:1/"], "native"),
        targetless
    );
    assert_eq!(error(&["--", "client"], "native"), targetless);
    assert_eq!(
        error(&["--client-time-limit", "1"], "native"),
        "`--client-time-limit`: expected a client the runner starts, with `-- COMMAND...`"
    );
    // The routed options are those a suite can give in its own usage.
    assert_eq!(
        error(&["stray"], "native"),
        format!("unexpected argument `stray`: expected {ROUTED_USAGE}")
    );
    // The target is refused before its host is resolved.
    assert_eq!(
        error(&["--server", "echo://nowhere.invalid/"], "native"),
        targetless
    );
    assert_eq!(error(&["--server", "nowhere"], "native"), targetless);
    assert!(
        error(&["--case", "echoes_a_line"], "native")
            .starts_with("`--case echoes_a_line`: expected a client case")
    );
    #[cfg(target_os = "linux")]
    assert!(
        error(&["--report", "/dev/full"], "native").starts_with("writing the report: observed ")
    );
    #[cfg(not(feature = "tls"))]
    assert_eq!(
        error(&["--tls", "--report", &report], "native"),
        "TLS: expected a runner built with the `tls` feature"
    );
}

/// A writer that refuses everything, as a closed output does.
struct Refusing;

impl Write for Refusing {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("refused"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn fails_when_it_cannot_write() {
    let files = directory("routed-unwritable");
    let report = path(&files, "report.jsonl");
    let missing = path(&files, "missing/report.xml");
    let (run, _, _) = start(&["--report", &report, "--junit", &missing]);
    assert!(
        run.finish(&mut Vec::new())
            .unwrap_err()
            .to_string()
            .starts_with("writing the JUnit report: observed ")
    );
    let (run, _, _) = start(&["--report", &report]);
    assert_eq!(
        run.finish(&mut Refusing).unwrap_err().to_string(),
        "writing the output: observed refused"
    );
    let file = path(&files, "file");
    std::fs::write(&file, "").unwrap();
    let (mut run, listener, authority) = start(&[
        "--report",
        &report,
        "--transcripts",
        &file,
        "--case",
        "pings",
    ]);
    let client = thread::spawn(move || ask(&authority, "HELLO /cases/pings\nping"));
    let connection = run.accept(&listener).unwrap().unwrap();
    assert!(
        run.run("pings", connection)
            .unwrap_err()
            .to_string()
            .starts_with("writing the transcript to ")
    );
    // The case ran, though its transcript could not be written.
    assert_eq!(run.state("pings"), CaseState::Ran(&Verdict::Pass));
    client.join().unwrap();
    // The failure ends the run: it runs no more, and does not finish as if it had succeeded.
    let connecting = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let connection = run.accept(&listener).unwrap().unwrap();
    assert!(
        run.run("pings_again", connection)
            .unwrap_err()
            .to_string()
            .starts_with("writing the transcript to ")
    );
    drop(connecting);
    assert!(
        run.finish(&mut Vec::new())
            .unwrap_err()
            .to_string()
            .starts_with("writing the transcript to ")
    );
}

#[cfg(feature = "tls")]
mod tls {
    use super::*;
    use crate::tls::{certificate, client_configuration};
    use rustls::pki_types::ServerName;
    use rustls::{ClientConnection, StreamOwned};

    #[test]
    fn routes_a_client_over_tls() {
        let files = directory("routed-tls");
        let report = path(&files, "report.jsonl");
        let certificate_path = path(&files, "certificate.pem");
        let key = path(&files, "key.pem");
        std::fs::write(&certificate_path, certificate().cert.pem()).unwrap();
        std::fs::write(&key, certificate().signing_key.serialize_pem()).unwrap();
        let (mut run, listener, authority) = start(&[
            "--tls",
            "--certificate",
            &certificate_path,
            "--key",
            &key,
            "--report",
            &report,
            "--case",
            "pings",
            "--client-connect-time-limit",
            "0.5",
        ]);
        assert_eq!(run.url(), format!("echos://{authority}"));
        let client = thread::spawn(move || {
            // A client without TLS fails its handshake, and the wait restarts: the client under test connects again only after the wait would otherwise have run out. It is sent TLS's alert, not served.
            thread::sleep(Duration::from_millis(300));
            assert_ne!(
                ask(&authority, "HELLO /cases/pings\nping"),
                ["WELCOME", "pong"]
            );
            thread::sleep(Duration::from_millis(300));
            let connection = ClientConnection::new(
                client_configuration(true),
                ServerName::try_from("localhost").unwrap(),
            )
            .unwrap();
            let socket = TcpStream::connect(&authority).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut stream = StreamOwned::new(connection, socket);
            stream.write_all(b"HELLO /cases/pings\nping\n").unwrap();
            lines(stream)
        });
        let log = serve(&mut run, &listener);
        assert_eq!(client.join().unwrap(), ["WELCOME", "pong"]);
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(log[0].contains("TLS"), "{log:?}");
        assert_eq!(run.finish(&mut Vec::new()), Ok(true));
        assert_eq!(records(&report)[0]["tls"], true);
    }

    #[test]
    fn bounds_a_write_over_tls_by_its_deadline_however_the_client_takes_it() {
        let files = directory("routed-tls-write");
        let report = path(&files, "report.jsonl");
        let certificate_path = path(&files, "certificate.pem");
        let key = path(&files, "key.pem");
        std::fs::write(&certificate_path, certificate().cert.pem()).unwrap();
        std::fs::write(&key, certificate().signing_key.serialize_pem()).unwrap();
        let (run, listener, authority) = start(&[
            "--tls",
            "--certificate",
            &certificate_path,
            "--key",
            &key,
            "--report",
            &report,
        ]);
        let (finished, done) = std::sync::mpsc::channel::<()>();
        let client = thread::spawn(move || {
            let mut connection = ClientConnection::new(
                client_configuration(true),
                ServerName::try_from("localhost").unwrap(),
            )
            .unwrap();
            let mut socket = TcpStream::connect(&authority).unwrap();
            while connection.is_handshaking() {
                connection.complete_io(&mut socket).unwrap();
            }
            // The client takes a little at a time, so that the suite's writes never stop moving, until the suite has given up writing.
            let mut buffer = [0; 4096];
            while done.try_recv().is_err() {
                if socket.read(&mut buffer).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let mut connection = run.accept(&listener).unwrap().unwrap();
        let start = Instant::now();
        let reason = connection
            .write_all(
                &vec![b'x'; 64 * 1024 * 1024],
                Instant::now() + Duration::from_millis(300),
            )
            .unwrap_err()
            .to_string();
        assert!(
            start.elapsed() < Duration::from_millis(1500),
            "{:?}",
            start.elapsed()
        );
        assert!(
            reason.contains("expected the client to take them by the deadline"),
            "{reason}"
        );
        finished.send(()).unwrap();
        client.join().unwrap();
        connection.close();
    }
}
