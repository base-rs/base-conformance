// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner library, as the echo suite's binary would use it: against servers and clients on loopback, writing reports, listing, exporting and comparing with an upstream's report.

use crate::protocol::{Echo, Feature, Frame, Hello, Pattern};
use crate::tcp::{self, Behaviour};
use base_conformance::runner::{self, ClientOutput, Runner, UpstreamVerdict};
use base_conformance::*;
use serde_json::Value as Json;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::PathBuf;

/// The URL of the echo server at `address`.
fn url(address: SocketAddr) -> String {
    format!("echo://{address}/")
}

/// A client case for a feature the client does not declare, which the runner does not start the client for.
pub fn pings_in_upper_case() -> Case<Echo> {
    Case::client("pings_in_upper_case")
        .reference(Section::new("Echo", "5"), Level::Must, "x")
        .feature(Feature::Upper)
        .steps([
            open(Hello { upper: true }),
            expect(Pattern::Line("PING")),
            send(Frame::Line("PONG")),
        ])
}

fn cases() -> Vec<Case<Echo>> {
    let mut cases = crate::suite::server_cases();
    cases.push(crate::export::fallback());
    cases.push(crate::wire::pings());
    cases.push(pings_in_upper_case());
    cases
}

fn report(output: ClientOutput) -> String {
    match output {
        ClientOutput::Finished(output) => String::from_utf8_lossy(&output).trim().to_owned(),
        ClientOutput::Stopped(_) => "stopped".to_owned(),
        ClientOutput::Failed(reason) => format!("failed: {reason}"),
    }
}

/// Upstream's report: a line per case, its identifier, its verdict, and what it accepts when the line says.
fn read_upstream(report: &str) -> Result<Vec<UpstreamVerdict>, Reason> {
    report
        .lines()
        .map(|line| {
            let mut parts = line.splitn(3, ' ');
            let (identifier, name, accepts) = (parts.next(), parts.next(), parts.next());
            let kind = [
                VerdictKind::Pass,
                VerdictKind::NonStrict,
                VerdictKind::Informational,
                VerdictKind::Unimplemented,
                VerdictKind::Fail,
            ]
            .into_iter()
            .find(|kind| Some(kind.name()) == name);
            match (identifier, kind) {
                (Some(identifier), Some(kind)) => {
                    let verdict = UpstreamVerdict::new(identifier, kind);
                    Ok(match accepts {
                        Some(accepts) => verdict.accepting(accepts),
                        None => verdict,
                    })
                }
                _ => Err(Reason::new("upstream's report").with_observed(line)),
            }
        })
        .collect()
}

/// What the cases ported from one upstream case accept: each expectation, as the listing writes it.
fn accepts(cases: &[&Case<Echo>]) -> String {
    let mut expectations = Vec::new();
    for case in cases {
        match case.body() {
            Body::Steps(steps) => expectations.extend(
                steps
                    .iter()
                    .filter(|step| matches!(step, Step::Expect(_)))
                    .map(ToString::to_string),
            ),
            Body::Function(_) => expectations.push("a function".to_owned()),
        }
    }
    expectations.join("; ")
}

fn runner() -> Runner<Echo> {
    let runner = Runner::new(cases)
        .client_report(report)
        .upstream("Echo suite", read_upstream)
        .upstream_accepts("Echo suite", accepts);
    #[cfg(feature = "tls")]
    let runner = runner.tls_provider(crate::tls::provider());
    runner
}

/// A fresh directory for one test's files.
pub fn directory(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runner")
        .join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

pub fn path(directory: &std::path::Path, name: &str) -> String {
    directory.join(name).display().to_string()
}

fn execute_with(runner: &Runner<Echo>, arguments: &[&str]) -> (Result<bool, Reason>, String) {
    let mut output = Vec::new();
    let result = runner.execute(
        arguments.iter().map(|&argument| argument.to_owned()),
        &mut output,
    );
    (result, String::from_utf8(output).unwrap())
}

fn execute(arguments: &[&str]) -> (Result<bool, Reason>, String) {
    execute_with(&runner(), arguments)
}

fn error(arguments: &[&str]) -> String {
    execute(arguments).0.unwrap_err().to_string()
}

/// The report's records, each checked against the report's schema.
pub fn records(path: &str) -> Vec<Json> {
    let mut compiler = boon::Compiler::new();
    let base = "https://raw.githubusercontent.com/base-rs/base-conformance/main/schema";
    for (name, schema) in [
        ("report.json", base_conformance::runner::SCHEMA),
        ("export.json", base_conformance::export::SCHEMA),
    ] {
        compiler
            .add_resource(
                &format!("{base}/{name}"),
                serde_json::from_str(schema).unwrap(),
            )
            .unwrap();
    }
    let mut schemas = boon::Schemas::new();
    let index = compiler
        .compile(&format!("{base}/report.json"), &mut schemas)
        .unwrap();
    let records: Vec<Json> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for record in &records {
        if let Err(error) = schemas.validate(record, index) {
            panic!("{record}: {error:#}");
        }
    }
    assert_eq!(records[0]["version"], base_conformance::runner::VERSION);
    records
}

#[test]
fn the_schema_refuses_a_record_of_another_form() {
    let files = directory("schema");
    let report = path(&files, "report.jsonl");
    std::fs::write(&report, "{\"record\": \"run\", \"version\": 2}\n").unwrap();
    assert!(
        std::panic::catch_unwind(|| records(&report))
            .unwrap_err()
            .downcast_ref::<String>()
            .unwrap()
            .contains("version")
    );
}

pub fn record<'a>(records: &'a [Json], case: &str) -> &'a Json {
    records
        .iter()
        .find(|record| record["identifier"] == case)
        .unwrap()
}

#[test]
fn runs_a_server_and_writes_the_report() {
    let files = directory("server");
    let address = url(tcp::serve_each(Behaviour::default()));
    let (report, junit, transcripts) = (
        path(&files, "report.jsonl"),
        path(&files, "report.xml"),
        path(&files, "transcripts"),
    );
    let (result, summary) = execute(&[
        "run",
        "--server",
        &address,
        "--feature",
        "upper",
        "--report",
        &report,
        "--junit",
        &junit,
        "--transcripts",
        &transcripts,
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    assert!(summary.starts_with(&format!("echo: 7 cases against the server at {address}\npass: 5, non-strict: 0, informational: 1, unimplemented: 0, fail: 0, not applicable: 1\n0 unexpected\n")), "{summary}");
    let records = records(&report);
    assert_eq!(records.len(), 8);
    let header = &records[0];
    assert_eq!(header["record"], "run");
    assert_eq!(header["version"], 3);
    assert_eq!(
        header["target"],
        serde_json::json!({"role": "server", "url": address, "addresses": [address.trim_start_matches("echo://").trim_end_matches('/')]})
    );
    assert_eq!(
        (&header["tls"], &header["features"], &header["partial"]),
        (
            &Json::Bool(false),
            &serde_json::json!(["upper"]),
            &Json::Bool(false)
        )
    );
    let echoed = record(&records, "echoes_a_line");
    assert_eq!(
        (
            &echoed["record"],
            &echoed["suite"],
            &echoed["verdict"]["kind"]
        ),
        (
            &serde_json::json!("case"),
            &serde_json::json!("echo"),
            &serde_json::json!("pass")
        )
    );
    assert!(echoed["duration_seconds"].as_f64().unwrap() > 0.0);
    assert_eq!(
        echoed["transcript"],
        path(&files.join("transcripts/server"), "echoes_a_line.txt")
    );
    assert!(
        std::fs::read_to_string(files.join("transcripts/server/echoes_a_line.txt"))
            .unwrap()
            .contains("sent 6 bytes: \"HELLO\\n\"")
    );
    let declined = record(&records, "declines_upper");
    assert_eq!(declined["verdict"], Json::Null);
    assert_eq!(
        declined["not_applicable"]["subject"],
        "checks that upper is declined, and the implementation declares it"
    );
    assert_eq!(declined["duration_seconds"], Json::Null);
    let junit = std::fs::read_to_string(&junit).unwrap();
    assert!(
        junit.contains(&format!("<testsuite name=\"echo\" tests=\"7\" failures=\"0\" skipped=\"1\">\n    <properties>\n      <property name=\"url\" value=\"{address}\"/>\n    </properties>\n")),
        "{junit}"
    );
    assert!(
        junit.contains("<testcase name=\"echoes_a_line\" classname=\"echo.server\" time=\""),
        "{junit}"
    );
    assert!(junit.contains("<testcase name=\"declines_upper\" classname=\"echo.server\">\n      <skipped message=\"checks that upper is declined, and the implementation declares it\"/>"), "{junit}");
}

#[test]
fn reports_unimplemented_cases_without_running_them() {
    let files = directory("unimplemented");
    let report = path(&files, "report.jsonl");
    let junit = path(&files, "report.xml");
    let address = url(tcp::serve_each(Behaviour {
        declines_upper: true,
        ..Behaviour::default()
    }));
    let (result, summary) = execute(&[
        "run", "--server", &address, "--report", &report, "--junit", &junit,
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    let records = records(&report);
    let upper = record(&records, "upper_case");
    assert_eq!(upper["verdict"]["kind"], "unimplemented");
    assert_eq!(
        upper["verdict"]["reason"]["subject"],
        "needs upper, which the implementation does not declare"
    );
    assert_eq!(upper["transcript"], Json::Null);
    assert_eq!(
        record(&records, "declines_upper")["verdict"]["kind"],
        "pass"
    );
    assert!(
        std::fs::read_to_string(&junit).unwrap().contains(
            "<skipped message=\"needs upper, which the implementation does not declare\"/>"
        )
    );
}

#[test]
fn fails_an_unexpected_verdict_and_marks_a_filtered_run_partial() {
    let files = directory("unexpected");
    let (report, junit) = (path(&files, "report.jsonl"), path(&files, "report.xml"));
    let address = url(tcp::serve_each(Behaviour {
        truncates: true,
        ..Behaviour::default()
    }));
    let (result, summary) = execute(&[
        "run",
        "--server",
        &address,
        "--case",
        "echoes_a_line",
        "--report",
        &report,
        "--junit",
        &junit,
    ]);
    assert_eq!(result, Ok(false));
    assert!(
        summary.starts_with(&format!("echo: 1 case against the server at {address}\n")),
        "{summary}"
    );
    assert!(summary.contains("\n1 unexpected\n\nechoes_a_line: verdict fail, not listed in the implementation's expectations\n"), "{summary}");
    assert!(
        summary.ends_with(
            "partial: only the cases named by `--case` ran, so the report is not evidence\n"
        ),
        "{summary}"
    );
    let records = records(&report);
    assert_eq!(records.len(), 2);
    assert_eq!(
        (&records[0]["partial"], &records[0]["cases"]),
        (&Json::Bool(true), &serde_json::json!(["echoes_a_line"]))
    );
    assert_eq!(
        records[1]["unexpected"]["subject"],
        "verdict fail, not listed in the implementation's expectations"
    );
    let junit = std::fs::read_to_string(&junit).unwrap();
    assert!(junit.contains("failures=\"1\""));
    assert!(junit.contains("<failure message=\"verdict fail, not listed in the implementation&apos;s expectations\">") || junit.contains("<failure message=\"verdict fail, not listed in the implementation's expectations\">"), "{junit}");
    assert!(junit.contains("transcript:\n"), "{junit}");
    assert!(junit.contains("&quot;partial&quot;"), "{junit}");
}

#[test]
fn reads_the_expected_verdicts() {
    let files = directory("expected");
    let (report, expectations) = (path(&files, "report.jsonl"), path(&files, "expect.json"));
    std::fs::write(&expectations, r#"{"server": {"echoes_a_line": {"failing": "truncates its replies"}, "answers_size": {"non_strict": "not run"}}}"#).unwrap();
    let address = url(tcp::serve_each(Behaviour {
        truncates: true,
        ..Behaviour::default()
    }));
    let (result, summary) = execute(&[
        "run",
        "--server",
        &address,
        "--case",
        "echoes_a_line",
        "--expect",
        &expectations,
        "--report",
        &report,
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    assert_eq!(
        records(&report)[1]["expected"],
        serde_json::json!({"kind": "fail", "reason": "truncates its replies"})
    );
}

#[test]
fn refuses_expectations_that_are_not_well_formed() {
    let files = directory("expectations");
    let address = url(tcp::serve_each(Behaviour::default()));
    let refusal = |name: &str, contents: Option<&str>| {
        let expectations = path(&files, name);
        if let Some(contents) = contents {
            std::fs::write(&expectations, contents).unwrap();
        }
        error(&[
            "run",
            "--server",
            &address,
            "--expect",
            &expectations,
            "--report",
            &path(&files, "report.jsonl"),
        ])
    };
    assert!(refusal("missing.json", None).contains("missing.json: observed "));
    assert!(refusal("invalid.json", Some("{")).contains("invalid.json: observed EOF"));
    assert!(
        refusal("array.json", Some("[]"))
            .contains("array.json: observed invalid type: sequence, expected an object of expected verdicts by role")
    );
    assert_eq!(
        refusal(
            "twice.json",
            Some(
                r#"{"server": {"echoes_a_line": {"failing": "x"}, "echoes_a_line": {"non_strict": "y"}}}"#
            )
        ),
        "`echoes_a_line` is listed more than once for a server"
    );
    assert_eq!(
        refusal(
            "roles.json",
            Some(r#"{"server": {}, "client": {}, "server": {}}"#)
        ),
        "`server` is listed more than once in the expectations"
    );
    assert_eq!(
        refusal("role.json", Some(r#"{"peer": {}}"#)),
        "`peer` in the expectations: expected `server` or `client`"
    );
    assert!(
        refusal("unkeyed.json", Some(r#"{"server": "x"}"#))
            .contains("unkeyed.json: observed invalid type: string \"x\", expected an object of expected verdicts by case")
    );
    let expected = "expected {\"non_strict\": \"reason\"} or {\"failing\": \"reason\"}";
    assert_eq!(
        refusal("string.json", Some(r#"{"server": {"echoes_a_line": "x"}}"#)),
        format!("`echoes_a_line`: {expected}, observed \"x\"")
    );
    assert_eq!(
        refusal(
            "number.json",
            Some(r#"{"server": {"echoes_a_line": {"failing": 1}}}"#)
        ),
        format!("`echoes_a_line`: {expected}, observed {{\"failing\":1}}")
    );
    assert_eq!(
        refusal(
            "skipped.json",
            Some(r#"{"server": {"echoes_a_line": {"skipped": "x"}}}"#)
        ),
        format!("`echoes_a_line`: {expected}, observed {{\"skipped\":\"x\"}}")
    );
    assert_eq!(
        refusal(
            "unimplemented.json",
            Some(r#"{"server": {"upper_case": {"unimplemented": "x"}}}"#)
        ),
        "`upper_case` cannot be listed as unimplemented: an implementation says it does not support a feature by not declaring it"
    );
    assert_eq!(
        refusal(
            "unknown.json",
            Some(r#"{"server": {"nothing": {"failing": "x"}}}"#)
        ),
        "the implementation's server expectations do not match the suite's server cases\n  `nothing` names no server case of the suite"
    );
    // A role's expectations name its cases, not the other role's, and a run checks both roles'.
    assert_eq!(
        refusal(
            "client.json",
            Some(r#"{"server": {"pings": {"failing": "x"}}}"#)
        ),
        "the implementation's server expectations do not match the suite's server cases\n  `pings` names no server case of the suite: observed only a client case"
    );
    assert_eq!(
        refusal(
            "server.json",
            Some(r#"{"client": {"echoes_a_line": {"failing": "x"}}}"#)
        ),
        "the implementation's client expectations do not match the suite's client cases\n  `echoes_a_line` names no client case of the suite: observed only a server case"
    );
    // A client run checks the server's entries too, and gives every role's problems at once.
    let both = path(&files, "both.json");
    std::fs::write(
        &both,
        r#"{"server": {"pings": {"failing": "x"}}, "client": {"pings": {"failing": ""}}}"#,
    )
    .unwrap();
    assert_eq!(
        error(&[
            "run",
            "--expect",
            &both,
            "--report",
            &path(&files, "report.jsonl"),
            "--",
            "client"
        ]),
        "the implementation's expectations do not match the suite\n  the implementation's server expectations do not match the suite's server cases\n    `pings` names no server case of the suite: observed only a client case\n  the implementation's client expectations do not match the suite's client cases\n    `pings` is listed without a reason"
    );
}

#[test]
fn refuses_arguments_it_does_not_accept() {
    let usage =
        "the command: expected run, list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT";
    assert_eq!(error(&[]), usage);
    assert_eq!(error(&["frobnicate"]), usage);
    assert_eq!(
        format!("the command: expected {}", runner::usage(&[])),
        usage
    );
    // A suite gives its own commands after `run`.
    assert_eq!(
        runner::usage(&["clients [--listen HOST:PORT]", "frobnicate"]),
        "run, clients [--listen HOST:PORT], frobnicate, list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT"
    );
    assert_eq!(
        error(&["run"]),
        "the target: expected either `--server URL`, a server under test, or `-- COMMAND...`, a client under test"
    );
    assert_eq!(
        error(&["run", "--server", "echo://127.0.0.1:1/", "--", "client"]),
        error(&["run"])
    );
    // A target refused is refused before its host is resolved.
    assert_eq!(
        error(&["run", "--server", "echo://nowhere.invalid/", "--", "client"]),
        error(&["run"])
    );
    assert_eq!(
        error(&["run", "--server", "echos://nowhere.invalid/", "--tls"]),
        "`--tls` with `--server`: expected the server's URL alone, whose scheme says whether it speaks TLS"
    );
    assert_eq!(error(&["run", "--"]), error(&["run"]));
    assert_eq!(error(&["run", "--server"]), "`--server` needs a value");
    // A server is named by a URL of the protocol's schemes, not by `HOST:PORT`.
    assert_eq!(
        error(&["run", "--server", "127.0.0.1:9001"]),
        "the URL `127.0.0.1:9001`: expected `SCHEME://HOST[:PORT][PATH][?QUERY]`, of the scheme `echo` or `echos`, observed no `://`"
    );
    assert_eq!(
        error(&["run", "--server", "ws://127.0.0.1:9001/"]),
        "the URL `ws://127.0.0.1:9001/`: expected the scheme `echo` or `echos`, observed `ws`"
    );
    assert!(
        error(&["run", "--server", "echo://nowhere.invalid/"])
            .starts_with("resolving the host `nowhere.invalid`: observed ")
    );
    assert!(
        error(&["run", "banana"])
            .starts_with("unexpected argument `banana`: expected run (--server URL")
    );
    assert!(
        error(&["run", "--bogus", "x"]).starts_with("unknown option `--bogus`: expected run (")
    );
    assert_eq!(
        error(&["run", "--client-time-limit", "soon", "--", "client"]),
        "`--client-time-limit soon`: expected a number of seconds"
    );
    // A limit too long for the clock to reach is no limit.
    let files = directory("unlimited");
    let report = path(&files, "report.jsonl");
    let (result, summary) = execute(&[
        "run",
        "--report",
        &report,
        "--client-time-limit",
        "1e19",
        "--client-connect-time-limit",
        "1e19",
        "--",
        "bash",
        "-c",
        CLIENT,
        "bash",
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    assert_eq!(
        error(&["run", "--client-connect-time-limit", "-1", "--", "client"]),
        "`--client-connect-time-limit -1`: expected a number of seconds"
    );
    assert_eq!(
        error(&["run", "--feature", "lower", "--", "client"]),
        "the feature `lower`: expected one of [\"upper\"]"
    );
    assert_eq!(
        error(&["run", "--case", "nothing", "--", "client"]),
        "`--case nothing` names no case of the suite"
    );
    assert_eq!(
        error(&["run", "--case", "echoes_a_line", "--", "client"]),
        "`--case echoes_a_line`: expected a client case, as the target is a client, observed only a server case"
    );
    assert_eq!(
        error(&[
            "run",
            "--feature",
            "upper",
            "--feature=upper",
            "--",
            "client"
        ]),
        "`--feature` is given more than once: observed upper"
    );
    assert_eq!(
        error(&["run", "--report", "a", "--report", "b", "--", "client"]),
        "`--report` is given more than once: observed b"
    );
    assert_eq!(
        error(&[
            "run",
            "--server=echo://127.0.0.1:1/",
            "--server",
            "echo://127.0.0.1:2/"
        ]),
        "`--server` is given more than once: observed echo://127.0.0.1:2/"
    );
    #[cfg(not(feature = "tls"))]
    assert!(!error(&["run", "banana"]).contains("--tls"));
    let without_clients = Runner::new(cases);
    assert_eq!(
        execute_with(&without_clients, &["run", "--", "client"])
            .0
            .unwrap_err()
            .to_string(),
        "a client under test: expected a suite whose runner reads clients' reports, with `client_report`"
    );
}

#[test]
fn fails_when_it_cannot_write() {
    let files = directory("unwritable");
    let address = url(tcp::serve_each(Behaviour::default()));
    let missing = path(&files, "missing/report.jsonl");
    assert!(
        error(&[
            "run",
            "--server",
            &address,
            "--case",
            "echoes_a_line",
            "--report",
            &missing
        ])
        .starts_with("writing the report: observed ")
    );
    assert!(
        error(&[
            "run",
            "--server",
            &address,
            "--case",
            "echoes_a_line",
            "--report",
            &path(&files, "report.jsonl"),
            "--junit",
            &missing
        ])
        .starts_with("writing the JUnit report: observed ")
    );
    #[cfg(target_os = "linux")]
    assert!(
        error(&[
            "run",
            "--server",
            &address,
            "--case",
            "echoes_a_line",
            "--report",
            "/dev/full"
        ])
        .starts_with("writing the report: observed ")
    );
    let file = path(&files, "file");
    std::fs::write(&file, "").unwrap();
    let transcripts = error(&[
        "run",
        "--server",
        &address,
        "--case",
        "echoes_a_line",
        "--report",
        &path(&files, "report.jsonl"),
        "--transcripts",
        &file,
    ]);
    assert!(
        transcripts.starts_with(&format!(
            "writing the transcript to {file}/server/echoes_a_line.txt: observed "
        )),
        "{transcripts}"
    );

    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let result = runner().execute(["list".to_owned()], &mut Broken);
    assert_eq!(
        result.unwrap_err().to_string(),
        "writing the output: observed closed"
    );
}

/// The client under test: a shell script greeting the peer at the URL it is given, pinging it, and writing the reply.
/// Connects to the case's URL, given as the script's first argument, on descriptor 3.
const CONNECT: &str = "a=${1#*://}; a=${a%%/*}; exec 3<>/dev/tcp/${a%:*}/${a##*:}";

const CLIENT: &str = "a=${1#*://}; a=${a%%/*}; exec 3<>/dev/tcp/${a%:*}/${a##*:}; printf 'HELLO\\nping\\n' >&3; read -r welcome <&3; read -r reply <&3; printf '%s\\n' \"$reply\"";

#[test]
fn runs_a_client_once_per_case_with_the_case_url() {
    let files = directory("client");
    let report = path(&files, "report.jsonl");
    let junit = path(&files, "report.xml");
    let (result, summary) = execute(&[
        "run", "--report", &report, "--junit", &junit, "--", "bash", "-c", CLIENT, "bash",
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    assert!(
        summary.starts_with("echo: 2 cases against a client\n"),
        "{summary}"
    );
    let records = records(&report);
    assert_eq!(
        records[0]["target"],
        serde_json::json!({"role": "client", "command": ["bash", "-c", CLIENT, "bash"]})
    );
    // A client has no URL to record.
    let junit = std::fs::read_to_string(&junit).unwrap();
    assert!(!junit.contains("<properties>"), "{junit}");
    assert_eq!(record(&records, "pings")["verdict"]["kind"], "pass");
    assert_eq!(
        record(&records, "pings_in_upper_case")["verdict"]["kind"],
        "unimplemented"
    );
    assert_eq!(records.len(), 3);
}

#[test]
fn starts_the_client_only_for_the_cases_that_apply_with_their_urls() {
    let files = directory("client-urls");
    let report = path(&files, "report.jsonl");
    let started = path(&files, "started.txt");
    let client = format!("printf '%s\\n' \"$1\" >> {started}; {CLIENT}");
    let (result, summary) = execute(&[
        "run", "--report", &report, "--", "bash", "-c", &client, "bash",
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    // The case of the undeclared feature does not start the client.
    let urls = std::fs::read_to_string(&started).unwrap();
    let (scheme, rest) = urls.trim().split_once("://").unwrap();
    let (address, case) = rest.split_once('/').unwrap();
    assert_eq!(urls.lines().count(), 1, "{urls}");
    assert_eq!((scheme, case), ("echo", "pings"));
    assert!(
        address
            .parse::<std::net::SocketAddr>()
            .unwrap()
            .ip()
            .is_loopback()
    );
}

#[test]
fn lets_a_client_run_as_long_as_its_case_takes() {
    // The peer waits longer than the protocol's timeout before it answers, as a case with a real wait does: the client is not stopped meanwhile.
    let slow = Runner::new(|| {
        vec![
            Case::client("pings_slowly")
                .reference(Section::new("Echo", "5"), Level::Must, "x")
                .steps([
                    open(Hello::default()),
                    wait(milliseconds(3500)),
                    expect(Pattern::Line("ping")),
                    send(Frame::Line("pong")),
                    expect_report(Pattern::Reported("pong")),
                ]),
        ]
    })
    .client_report(report);
    let files = directory("slow");
    let report = path(&files, "report.jsonl");
    let (result, summary) = execute_with(
        &slow,
        &[
            "run", "--report", &report, "--", "bash", "-c", CLIENT, "bash",
        ],
    );
    assert_eq!(result, Ok(true), "{summary}");
}

#[test]
fn stops_a_client_that_writes_more_than_the_runner_keeps() {
    let files = directory("flood");
    let report = path(&files, "report.jsonl");
    let start = std::time::Instant::now();
    let (result, _) = execute(&[
        "run",
        "--report",
        &report,
        "--case",
        "pings",
        "--",
        "bash",
        "-c",
        "exec cat /dev/zero",
    ]);
    assert_eq!(result, Ok(false));
    // Without the limit, the client would run until the peer gave up waiting for its connection, 10 s, and for the time limit after, 2 s more.
    assert!(start.elapsed() < std::time::Duration::from_millis(1500));
}

#[test]
fn stops_a_client_that_does_not_exit() {
    let files = directory("stopped");
    let report = path(&files, "report.jsonl");
    let start = std::time::Instant::now();
    // The shell waits for a child of its own, which holds its standard output: the limit stops both.
    let (result, _) = execute(&[
        "run",
        "--report",
        &report,
        "--client-time-limit",
        "0.1",
        "--client-connect-time-limit",
        "0.5",
        "--",
        "bash",
        "-c",
        "sleep 30; true",
    ]);
    // The peer waits half a second for the client to connect, and the client a tenth of a second more.
    assert!(start.elapsed() < std::time::Duration::from_secs(3));
    assert_eq!(result, Ok(false));
    let pings = &records(&report)[1];
    // The limit runs once the peer has given up waiting for the client to connect.
    assert!(
        pings["verdict"]["reason"]
            .to_string()
            .contains("no connection within 500 ms"),
        "{pings}"
    );
    let missing = execute(&["run", "--report", &report, "--", "/nonexistent/client"]);
    assert_eq!(missing.0, Ok(false));
    // A client that closes its standard output but goes on running has not finished either.
    let start = std::time::Instant::now();
    let (result, _) = execute(&[
        "run",
        "--report",
        &report,
        "--client-time-limit",
        "0.2",
        "--case",
        "pings",
        "--",
        "bash",
        "-c",
        &format!("{CONNECT}; exec >&-; sleep 30"),
        "bash",
    ]);
    // The client connects and sends nothing, so the case fails after its 2 s expectation.
    assert!(start.elapsed() < std::time::Duration::from_secs(4));
    assert_eq!(result, Ok(false));
}

#[cfg(target_os = "linux")]
#[test]
fn stops_what_a_client_leaves_running() {
    let files = directory("left-running");
    let report = path(&files, "report.jsonl");
    let pid = path(&files, "pid");
    // The client connects and exits at once, leaving a process of its own behind, which holds the connection: one that holds its standard output open, so that the client has not finished, and one that does not, so that it has.
    for output in ["", ">/dev/null"] {
        let client = format!("{CONNECT}; sleep 30 {output} & echo $! > {pid}");
        let start = std::time::Instant::now();
        let (result, _) = execute(&[
            "run",
            "--report",
            &report,
            "--client-time-limit",
            "0.2",
            "--case",
            "pings",
            "--",
            "bash",
            "-c",
            &client,
            "bash",
        ]);
        assert!(start.elapsed() < std::time::Duration::from_secs(4));
        assert_eq!(result, Ok(false));
        let pid = std::fs::read_to_string(&pid).unwrap();
        let status = format!("/proc/{}/stat", pid.trim());
        // Stopped, the process is gone once its new parent has waited for it.
        let gone = (0..200).any(|_| {
            let state = std::fs::read_to_string(&status).unwrap_or_default();
            let stopped = state.is_empty() || state.contains(") Z ");
            if !stopped {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            stopped
        });
        assert!(gone, "{pid} is still running, left by `{client}`");
    }
}

#[test]
fn reports_what_a_client_wrote() {
    assert_eq!(
        report(ClientOutput::Stopped(b"partial".to_vec())),
        "stopped"
    );
    assert_eq!(
        report(ClientOutput::Failed("no such file".to_owned())),
        "failed: no such file"
    );
}

#[test]
fn lists_and_exports_the_cases() {
    let listing_cases = || {
        vec![
            crate::export::every_step(),
            crate::export::fallback(),
            crate::suite::cases::upper_case(),
            crate::suite::cases::echoes_a_line(),
            Case::server("targets").steps([send(Frame::Target)]),
        ]
    };
    let lister = Runner::new(listing_cases);
    let (result, listing) = execute_with(&lister, &["list"]);
    assert_eq!(result, Ok(true));
    assert!(listing.starts_with("every_step (Base, Echo §5)\n  client case, when upper is not declared\n  SHOULD: a client SHOULD do everything\n  1. connect\n  2. open with Hello { upper: true }\n"), "{listing}");
    assert!(listing.contains("  6. expect within 1500 ms, one of: the line \"a\", earning non-strict; the transport closing, ending with fail, otherwise continuing\n"), "{listing}");
    assert!(
        listing.contains("  7. expect any line, otherwise ending with informational\n"),
        "{listing}"
    );
    assert!(listing.contains("reacts (Echo suite 9.1)\n  server case, needing upper\n  a function over the session: reacts to each line as it arrives\n"), "{listing}");
    assert!(
        listing.contains("upper_case (Echo §3)\n  server case, needing upper\n"),
        "{listing}"
    );
    assert!(
        listing.contains("echoes_a_line (Echo §2)\n  server case\n"),
        "{listing}"
    );
    assert!(
        listing.ends_with("\n5 cases, 1 written as a function over the session\n"),
        "{listing}"
    );
    let (result, export) = execute_with(&lister, &["export"]);
    assert_eq!(result, Ok(true));
    let export: Json = serde_json::from_str(&export).unwrap();
    assert_eq!(
        (&export["case_count"], &export["fallback_count"]),
        (&serde_json::json!(5), &serde_json::json!(1))
    );
    // A server case's frames are encoded for a server at `localhost` under the protocol's first scheme, as the export records.
    assert_eq!(export["server_url"], "echo://localhost/");
    assert_eq!(
        export["cases"][4]["steps"][0]["payloads"][0]["bytes"],
        "6c6f63616c686f7374202f0a"
    );
}

#[test]
fn compares_with_upstream_by_origin() {
    let files = directory("compare");
    let report = path(&files, "report.jsonl");
    let address = url(tcp::serve_each(Behaviour::default()));
    assert_eq!(
        execute(&[
            "run",
            "--server",
            &address,
            "--feature",
            "upper",
            "--report",
            &report
        ])
        .0,
        Ok(true)
    );
    let upstream = |name: &str, contents: &str| {
        let path = path(&files, name);
        std::fs::write(&path, contents).unwrap();
        path
    };
    let agreeing = upstream("agreeing.txt", "4.1 pass\n9.1 informational\n");
    assert_eq!(
        execute(&["compare", "Echo suite", &report, &agreeing]),
        (Ok(true), "0 disagreements with Echo suite\n".to_owned())
    );
    let disagreeing = upstream("disagreeing.txt", "4.1 fail\n9.9 pass\n");
    assert_eq!(
        execute(&["compare", "Echo suite", &report, &disagreeing]),
        (Ok(false), "3 disagreements with Echo suite\n4.1: pass here, fail upstream\n9.9: no verdict here, pass upstream\n9.1: informational here, no verdict upstream\n".to_owned())
    );
    let partial = path(&files, "partial.jsonl");
    assert_eq!(
        execute(&[
            "run",
            "--server",
            &address,
            "--case",
            "closes_on_quit",
            "--report",
            &partial
        ])
        .0,
        Ok(true)
    );
    let missing = upstream("missing.txt", "");
    assert_eq!(
        execute(&["compare", "Echo suite", &report, &missing]).1,
        "2 disagreements with Echo suite\n4.1: pass here, no verdict upstream\n9.1: informational here, no verdict upstream\n"
    );
    assert_eq!(
        error(&["compare", "Echo suite", &partial, &missing]),
        "the report is partial: only the cases named by `--case` ran, so it is not evidence to compare"
    );
    assert_eq!(
        error(&["compare", "Echo suite"]),
        "compare: expected UPSTREAM REPORT UPSTREAM_REPORT"
    );
    assert_eq!(
        error(&["compare", "Autobahn", &report, &missing]),
        "the upstream `Autobahn`: expected one of [\"Echo suite\"]"
    );
    assert!(
        error(&[
            "compare",
            "Echo suite",
            &path(&files, "nothing.jsonl"),
            &missing
        ])
        .starts_with("reading ")
    );
    assert_eq!(
        error(&[
            "compare",
            "Echo suite",
            &report,
            &upstream("garbled.txt", "4.1\n")
        ]),
        "upstream's report: observed 4.1"
    );
    let header = r#"{"record": "run", "version": 3, "suite": "echo", "target": {"role": "server", "url": "echo://x/", "addresses": ["127.0.0.1:7"]}, "partial": false}"#;
    let garbled = upstream("garbled.jsonl", &format!("{header}\n{{\n"));
    assert!(
        error(&["compare", "Echo suite", &garbled, &missing])
            .starts_with("report line 2: observed ")
    );
    let unreported = upstream(
        "unreported.jsonl",
        &format!(
            "{header}\n{}",
            r#"{"record": "case", "origin": {"kind": "upstream", "upstream": "Echo suite", "identifier": "4.1"}, "verdict": null}"#
        ),
    );
    assert_eq!(
        execute(&["compare", "Echo suite", &unreported, &agreeing]).1,
        "2 disagreements with Echo suite\n4.1: no verdict here, pass upstream\n9.1: no verdict here, informational upstream\n"
    );
    assert!(
        error(&[
            "compare",
            "Echo suite",
            &report,
            &path(&files, "nothing.txt")
        ])
        .starts_with("reading ")
    );
    let unknown = upstream(
        "unknown.jsonl",
        &format!(
            "{header}\n{}",
            r#"{"record": "case", "origin": {"kind": "upstream", "upstream": "Echo suite", "identifier": "4.1"}, "verdict": {"kind": "great"}}"#
        ),
    );
    assert_eq!(
        error(&["compare", "Echo suite", &unknown, &missing]),
        "report line 2: expected a verdict, observed great"
    );
    let expected = "the report's header: expected a `run` record of the suite `echo`, version 3, against a server or a client";
    assert_eq!(
        error(&[
            "compare",
            "Echo suite",
            &upstream("empty.jsonl", ""),
            &missing
        ]),
        format!("{expected}, observed an empty report")
    );
    for (name, header) in [
        ("headless.jsonl", r#"{"record": "case"}"#),
        (
            "targetless.jsonl",
            r#"{"record": "run", "version": 3, "suite": "echo"}"#,
        ),
        (
            "other.jsonl",
            r#"{"record": "run", "version": 3, "suite": "Other", "target": {"role": "client"}}"#,
        ),
        (
            "earlier.jsonl",
            r#"{"record": "run", "version": 1, "suite": "echo", "target": {"role": "server"}}"#,
        ),
    ] {
        assert!(
            error(&["compare", "Echo suite", &upstream(name, header), &missing])
                .starts_with(&format!("{expected}, observed {{")),
            "{name}"
        );
    }
}

/// A case ported from upstream's 4.1 as one of three, as a split port is, which fails against the echo server.
fn split_port() -> Case<Echo> {
    Case::server("closes_on_quit_with_a_farewell")
        .reference(Section::new("Echo", "4"), Level::Must, "x")
        .origin(Origin::upstream("Echo suite", "4.1"))
        .steps([
            open(Hello::default()),
            send(Frame::Line("QUIT")),
            expect(Pattern::Line("BYE")),
        ])
}

/// Another of the three, which passes.
fn split_port_after_a_line() -> Case<Echo> {
    Case::server("closes_on_quit_after_a_line")
        .reference(Section::new("Echo", "4"), Level::Must, "x")
        .origin(Origin::upstream("Echo suite", "4.1"))
        .steps([
            open(Hello::default()),
            send(Frame::Line("a")),
            expect(Pattern::Line("a")),
            send(Frame::Line("QUIT")),
            expect_closed(),
        ])
}

fn ported_cases() -> Vec<Case<Echo>> {
    vec![
        crate::suite::cases::closes_on_quit(),
        split_port(),
        split_port_after_a_line(),
        crate::export::fallback(),
        // A client case ported from the same upstream case, as Autobahn's cases are ported for both roles: a run against a server neither runs it nor describes it.
        crate::wire::pings().origin(Origin::upstream("Echo suite", "4.1")),
    ]
}

#[test]
fn compares_every_case_ported_from_an_upstream_case() {
    let files = directory("compare-ported");
    let report = path(&files, "report.jsonl");
    let ported = Runner::new(ported_cases)
        .upstream("Echo suite", read_upstream)
        .upstream_accepts("Echo suite", accepts);
    let address = url(tcp::serve_each(Behaviour::default()));
    // Without upper declared, the case ported from 9.1 is unimplemented.
    assert_eq!(
        execute_with(&ported, &["run", "--server", &address, "--report", &report]).0,
        Ok(false)
    );
    let compare = |name: &str, contents: &str| {
        let upstream = path(&files, name);
        std::fs::write(&upstream, contents).unwrap();
        execute_with(&ported, &["compare", "Echo suite", &report, &upstream])
    };
    let three = accepts(&[
        &crate::suite::cases::closes_on_quit(),
        &split_port(),
        &split_port_after_a_line(),
    ]);
    // The verdict of an upstream case ported as several is the worst of theirs.
    assert_eq!(
        compare("passing.txt", "4.1 pass\n9.1 unimplemented\n"),
        (
            Ok(false),
            "1 disagreement with Echo suite\n4.1: fail here, pass upstream\n".to_owned()
        )
    );
    assert_eq!(
        compare(
            "agreeing.txt",
            &format!("4.1 fail {three}\n9.1 unimplemented a function\n")
        ),
        (Ok(true), "0 disagreements with Echo suite\n".to_owned())
    );
    // What upstream's case accepts differs from what the ported cases accept, as when Autobahn's accepted close codes change.
    assert_eq!(
        compare(
            "accepting.txt",
            "4.1 fail expect the line \"BYE\"\n9.1 pass\n"
        ),
        (
            Ok(false),
            format!(
                "2 disagreements with Echo suite\n4.1: accepts {three} here, expect the line \"BYE\" upstream\n9.1: unimplemented here, pass upstream\n"
            )
        )
    );
    assert_eq!(
        compare("both.txt", "4.1 pass other\n9.1 unimplemented\n"),
        (
            Ok(false),
            format!(
                "1 disagreement with Echo suite\n4.1: fail here, pass upstream; accepts {three} here, other upstream\n"
            )
        )
    );
}

/// The echo suite's cases, with a client case sharing a server case's identifier, as a suite running an upstream case in both roles has.
fn shared() -> Vec<Case<Echo>> {
    let mut cases = crate::suite::server_cases();
    cases.push(
        Case::client("echoes_a_line")
            .reference(Section::new("Echo", "5"), Level::Must, "x")
            .steps([
                open(Hello::default()),
                expect(Pattern::Line("ping")),
                send(Frame::Line("pong")),
                expect_report(Pattern::Reported("pong")),
            ]),
    );
    cases
}

#[test]
fn names_a_case_by_its_role_and_identifier() {
    let runner = Runner::new(shared).client_report(report);
    let files = directory("shared");
    let (report, expectations) = (path(&files, "report.jsonl"), path(&files, "expect.json"));
    let transcripts = path(&files, "transcripts");
    // One file gives both roles' expectations, and each run grades its role's case by its role's.
    std::fs::write(
        &expectations,
        r#"{"server": {"echoes_a_line": {"failing": "truncates its replies"}}, "client": {}}"#,
    )
    .unwrap();
    let address = url(tcp::serve_each(Behaviour {
        truncates: true,
        ..Behaviour::default()
    }));
    let (result, summary) = execute_with(
        &runner,
        &[
            "run",
            "--server",
            &address,
            "--case",
            "echoes_a_line",
            "--expect",
            &expectations,
            "--report",
            &report,
            "--transcripts",
            &transcripts,
        ],
    );
    assert_eq!(result, Ok(true), "{summary}");
    assert!(
        summary.starts_with(&format!("echo: 1 case against the server at {address}\n")),
        "{summary}"
    );
    let server = records(&report);
    assert_eq!(server.len(), 2);
    assert_eq!(
        (&server[1]["role"], &server[1]["verdict"]["kind"]),
        (&Json::from("server"), &Json::from("fail"))
    );
    let (result, summary) = execute_with(
        &runner,
        &[
            "run",
            "--case",
            "echoes_a_line",
            "--expect",
            &expectations,
            "--report",
            &report,
            "--transcripts",
            &transcripts,
            "--",
            "bash",
            "-c",
            CLIENT,
            "bash",
        ],
    );
    assert_eq!(result, Ok(true), "{summary}");
    let client = records(&report);
    assert_eq!(client.len(), 2);
    assert_eq!(
        (&client[1]["role"], &client[1]["verdict"]["kind"]),
        (&Json::from("client"), &Json::from("pass"))
    );
    // The other role's entries are not held to the features declared to this run: a server may declare a feature its client does not.
    std::fs::write(
        &expectations,
        r#"{"server": {"upper_case": {"non_strict": "answers late"}}, "client": {}}"#,
    )
    .unwrap();
    let (result, summary) = execute_with(
        &runner,
        &[
            "run",
            "--case",
            "echoes_a_line",
            "--expect",
            &expectations,
            "--report",
            &report,
            "--",
            "bash",
            "-c",
            CLIENT,
            "bash",
        ],
    );
    assert_eq!(result, Ok(true), "{summary}");
    // The target role's entries are.
    assert_eq!(
        execute_with(
            &runner,
            &[
                "run",
                "--server",
                &address,
                "--expect",
                &expectations,
                "--report",
                &report,
            ],
        )
        .0
        .unwrap_err()
        .to_string(),
        "the implementation's server expectations do not match the suite's server cases\n  `upper_case` names a case that does not apply to the implementation\n    needs upper, which the implementation does not declare"
    );
    // Each role's transcript is kept apart.
    for (role, records) in [("server", &server), ("client", &client)] {
        let kept = files
            .join("transcripts")
            .join(role)
            .join("echoes_a_line.txt");
        assert_eq!(records[1]["transcript"], kept.display().to_string());
        assert!(kept.is_file(), "{}", kept.display());
    }
    let twice = Runner::new(|| {
        vec![
            Case::server("twice"),
            Case::client("twice"),
            Case::server("twice"),
        ]
    });
    assert_eq!(
        execute_with(&twice, &["run", "--server", "echo://127.0.0.1:1/"])
            .0
            .unwrap_err()
            .to_string(),
        "the suite's case identifiers\n  `twice` names more than one server case"
    );
}

#[test]
fn refuses_identifiers_that_cannot_name_a_test() {
    let unnamed = Runner::new(|| {
        vec![
            Case::server("dir/slash"),
            Case::server("_"),
            Case::server("1st"),
        ]
    });
    assert_eq!(
        execute_with(&unnamed, &["run", "--server", "echo://127.0.0.1:1/"])
            .0
            .unwrap_err()
            .to_string(),
        "the suite's case identifiers\n  `dir/slash`: expected a Rust identifier, as it names the case's test\n  `_`: expected a Rust identifier, as it names the case's test\n  `1st`: expected a Rust identifier, as it names the case's test"
    );
}

/// A fallback case whose function panics, as a mistake in a suite's code would.
fn panics() -> Case<Echo> {
    Case::server("panics")
        .reference(Section::new("Echo", "2"), Level::Must, "x")
        .function("panics", |_| panic!("the suite's mistake"))
}

#[test]
fn fails_a_case_that_panics_and_runs_the_rest() {
    let files = directory("panics");
    let report = path(&files, "report.jsonl");
    let panicking = Runner::new(|| vec![panics(), crate::suite::cases::echoes_a_line()]);
    let address = url(tcp::serve_each(Behaviour::default()));
    let (result, summary) = execute_with(
        &panicking,
        &["run", "--server", &address, "--report", &report],
    );
    assert_eq!(result, Ok(false), "{summary}");
    let records = records(&report);
    assert_eq!(
        record(&records, "panics")["verdict"]["reason"]["nested"][0],
        serde_json::json!({"subject": "the case panicked", "expected": null, "observed": "the suite's mistake", "upstream_grade": null, "nested": []})
    );
    assert_eq!(record(&records, "echoes_a_line")["verdict"]["kind"], "pass");
    let formatted = Runner::new(|| {
        vec![Case::server("panics").function("panics", |_| {
            std::panic::panic_any(format!("{} formatted", "a"))
        })]
    });
    let (_, summary) = execute_with(
        &formatted,
        &["run", "--server", &address, "--report", &report],
    );
    assert!(summary.contains("observed a formatted"), "{summary}");
    let silent = Runner::new(|| {
        vec![Case::server("panics").function("panics", |_| std::panic::panic_any(1))]
    });
    let (_, summary) = execute_with(&silent, &["run", "--server", &address, "--report", &report]);
    assert!(
        summary.contains("observed a panic without a message"),
        "{summary}"
    );
}

#[test]
fn exits_with_the_status_of_the_command() {
    // The test harness's own arguments are not a command.
    assert_eq!(runner().main(), std::process::ExitCode::from(2));
}

#[cfg(feature = "tls")]
mod tls {
    use super::*;
    use crate::tls::{certificate, provider, serve_each};
    use std::sync::Arc;

    fn files(name: &str) -> (PathBuf, String, String) {
        let files = directory(name);
        let certificate = certificate();
        std::fs::write(files.join("certificate.pem"), certificate.cert.pem()).unwrap();
        std::fs::write(
            files.join("key.pem"),
            certificate.signing_key.serialize_pem(),
        )
        .unwrap();
        let report = path(&files, "report.jsonl");
        (files.clone(), path(&files, "certificate.pem"), report)
    }

    #[test]
    fn runs_a_server_over_tls() {
        let (files, certificate, report) = files("tls-server");
        let (address, names) = serve_each();
        let at = |host: &str| format!("echos://{host}:{}/", address.port());
        let run = |url: &str, trust_root: &str, options: &[&str]| {
            execute(
                &[
                    &[
                        "run",
                        "--server",
                        url,
                        "--trust-root",
                        trust_root,
                        "--case",
                        "echoes_a_line",
                        "--report",
                        &report,
                    ],
                    options,
                ]
                .concat(),
            )
        };
        // The scheme says the server speaks TLS, and `--server-name` gives the name to verify and indicate.
        let (result, summary) = run(
            &at("127.0.0.1"),
            &certificate,
            &["--server-name", "localhost", "--alpn", "echo"],
        );
        assert_eq!(result, Ok(true), "{summary}");
        assert_eq!(names.recv().unwrap().as_deref(), Some("localhost"));
        let header = &records(&report)[0];
        assert_eq!(header["tls"], true);
        assert_eq!(
            header["target"],
            serde_json::json!({"role": "server", "url": at("127.0.0.1"), "addresses": [address.to_string()]})
        );
        // Named by its host, the server is verified as that name, which is indicated, as h2spec does.
        let (result, summary) = run(&at("localhost"), &certificate, &[]);
        assert_eq!(result, Ok(true), "{summary}");
        assert_eq!(names.recv().unwrap().as_deref(), Some("localhost"));
        // Named by its address, the server is verified as that address, and no name is indicated, as RFC 6066 §3 says, so a certificate for `localhost` alone is refused.
        let (result, _) = run(&at("127.0.0.1"), &certificate, &[]);
        assert_eq!(result, Ok(false));
        assert_eq!(names.recv().unwrap(), None);
        let reason = records(&report)[1]["verdict"]["reason"].to_string();
        assert!(reason.contains("the TLS handshake"), "{reason}");
        let other = path(&files, "other.pem");
        std::fs::write(
            &other,
            rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])
                .unwrap()
                .cert
                .pem(),
        )
        .unwrap();
        let untrusted = run(&at("localhost"), &other, &[]);
        assert_eq!(untrusted.0, Ok(false));
        let reason = records(&report)[1]["verdict"]["reason"].to_string();
        assert!(reason.contains("the TLS handshake"), "{reason}");
    }

    #[test]
    fn refuses_options_of_tls_for_a_target_without_it() {
        let (_, certificate, report) = files("tls-without");
        assert_eq!(
            error(&[
                "run",
                "--server",
                "echos://127.0.0.1:1/",
                "--tls",
                "--report",
                &report
            ]),
            "`--tls` with `--server`: expected the server's URL alone, whose scheme says whether it speaks TLS"
        );
        let without = |option: &str| {
            format!(
                "`{option}`: expected a target that speaks TLS: a server whose URL's scheme says it does, or a client run with `--tls`"
            )
        };
        for option in ["--server-name", "--trust-root", "--alpn"] {
            assert_eq!(
                error(&[
                    "run",
                    "--server",
                    "echo://127.0.0.1:1/",
                    option,
                    &certificate,
                    "--report",
                    &report
                ]),
                without(option)
            );
        }
        for option in ["--certificate", "--key"] {
            assert_eq!(
                error(&[
                    "run",
                    option,
                    &certificate,
                    "--report",
                    &report,
                    "--",
                    "client"
                ]),
                without(option)
            );
        }
        // An option of the other role says so first, whether the target speaks TLS or not.
        assert_eq!(
            error(&[
                "run",
                "--server",
                "echo://127.0.0.1:1/",
                "--certificate",
                &certificate,
                "--report",
                &report
            ]),
            "`--certificate`: expected a client under test, for which it is given"
        );
        // Nor are a role's options of TLS given to the other.
        for option in ["--certificate", "--key"] {
            assert_eq!(
                error(&[
                    "run",
                    "--server",
                    "echos://127.0.0.1:1/",
                    option,
                    &certificate,
                    "--report",
                    &report
                ]),
                format!("`{option}`: expected a client under test, for which it is given")
            );
        }
        for option in ["--server-name", "--trust-root"] {
            assert_eq!(
                error(&[
                    "run",
                    "--tls",
                    option,
                    &certificate,
                    "--report",
                    &report,
                    "--",
                    "client"
                ]),
                format!("`{option}`: expected a server under test, for which it is given")
            );
        }
        assert_eq!(
            error(&["run", "--alpn", "echo", "--report", &report, "--", "client"]),
            "`--alpn`: expected a target that speaks TLS: a server whose URL's scheme says it does, or a client run with `--tls`"
        );
    }

    #[test]
    fn accepts_a_client_over_tls() {
        let (files, certificate, report) = files("tls-client");
        let key = path(&files, "key.pem");
        let (result, _) = execute(&[
            "run",
            "--tls",
            "--certificate",
            &certificate,
            "--key",
            &key,
            "--report",
            &report,
            "--",
            "bash",
            "-c",
            CLIENT,
            "bash",
        ]);
        assert_eq!(result, Ok(false));
        let reason = record(&records(&report), "pings")["verdict"]["reason"].to_string();
        assert!(reason.contains("TLS"), "{reason}");
        // A client that speaks TLS, trusting the runner's certificate, passes.
        let (result, summary) = execute(&[
            "run",
            "--tls",
            "--certificate",
            &certificate,
            "--key",
            &key,
            "--report",
            &report,
            "--",
            "python3",
            "-I",
            "-c",
            TLS_CLIENT,
            &certificate,
        ]);
        assert_eq!(result, Ok(true), "{summary}");
        assert_eq!(
            record(&records(&report), "pings")["verdict"]["kind"],
            "pass"
        );
    }

    /// A client under test over TLS: a Python script greeting the peer at the URL it is given last, with the TLS scheme, trusting the certificate it is given first, pinging the peer, and writing the reply.
    const TLS_CLIENT: &str = "import socket, ssl, sys, urllib.parse\nurl = urllib.parse.urlsplit(sys.argv[-1])\nassert url.scheme == 'echos', url\ncontext = ssl.create_default_context(cafile=sys.argv[1])\nconnection = context.wrap_socket(socket.create_connection((url.hostname, url.port)), server_hostname='localhost')\nconnection.sendall(b'HELLO\\nping\\n')\nlines = connection.makefile('rb')\nlines.readline()\nprint(lines.readline().decode().strip())\n";

    #[test]
    fn refuses_tls_it_cannot_set_up() {
        let (files, certificate, report) = files("tls-refused");
        let key = path(&files, "key.pem");
        let missing = path(&files, "missing.pem");
        let garbage = path(&files, "garbage.pem");
        std::fs::write(
            &garbage,
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
        )
        .unwrap();
        let server = |options: &[&str]| {
            error(
                &[
                    &[
                        "run",
                        "--server",
                        "echos://127.0.0.1:1/",
                        "--report",
                        &report,
                    ],
                    options,
                ]
                .concat(),
            )
        };
        let client = |options: &[&str]| {
            error(
                &[
                    &["run", "--tls", "--report", &report],
                    options,
                    &["--", "client"],
                ]
                .concat(),
            )
        };
        let empty = path(&files, "empty.pem");
        std::fs::write(&empty, "").unwrap();
        assert_eq!(
            server(&[]),
            "TLS for a server under test: expected `--trust-root FILE`, the certificates to trust"
        );
        assert!(
            server(&["--trust-root", &missing])
                .starts_with(&format!("the certificates in {missing}: observed "))
        );
        assert_eq!(
            server(&["--trust-root", &empty]),
            format!("the certificates in {empty}: expected a certificate to trust, observed none")
        );
        assert!(
            server(&["--trust-root", &certificate, "--server-name", "not a name"])
                .starts_with("the server name `not a name`: observed ")
        );
        assert_eq!(
            client(&[]),
            "TLS for a client under test: expected `--certificate FILE` and `--key FILE`"
        );
        assert!(
            client(&["--certificate", &missing, "--key", &key])
                .starts_with(&format!("the certificates in {missing}: observed "))
        );
        assert!(
            client(&["--certificate", &certificate, "--key", &missing])
                .starts_with(&format!("the key in {missing}: observed "))
        );
        assert!(
            client(&["--certificate", &certificate, "--key", &garbage])
                .starts_with("TLS: observed ")
        );
        let without_provider = Runner::new(cases).client_report(report_of);
        assert_eq!(
            execute_with(
                &without_provider,
                &[
                    "run",
                    "--server",
                    "echos://127.0.0.1:1/",
                    "--report",
                    &report
                ]
            )
            .0
            .unwrap_err()
            .to_string(),
            "TLS: expected a cryptographic provider, which the suite's runner gives with `tls_provider`"
        );
        let empty = Arc::new(rustls::crypto::CryptoProvider {
            cipher_suites: Vec::new(),
            ..Arc::unwrap_or_clone(provider())
        });
        let without_suites = Runner::new(cases)
            .client_report(report_of)
            .tls_provider(empty);
        let refused = |arguments: &[&str]| {
            execute_with(&without_suites, arguments)
                .0
                .unwrap_err()
                .to_string()
        };
        assert!(
            refused(&[
                "run",
                "--server",
                "echos://127.0.0.1:1/",
                "--trust-root",
                &certificate,
                "--report",
                &report
            ])
            .starts_with("TLS: observed ")
        );
        assert!(
            refused(&[
                "run",
                "--tls",
                "--certificate",
                &certificate,
                "--key",
                &key,
                "--report",
                &report,
                "--",
                "client"
            ])
            .starts_with("TLS: observed ")
        );
    }

    fn report_of(output: ClientOutput) -> String {
        report(output)
    }
}
