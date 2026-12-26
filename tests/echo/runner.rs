// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner library, as the echo suite's binary would use it: against servers and clients on loopback, writing reports, listing, exporting and comparing with an upstream's report.

use crate::protocol::{Echo, Feature, Frame, Hello, Pattern};
use crate::tcp::{self, Behaviour};
use base_conformance::runner::{ClientOutput, Runner, UpstreamVerdict};
use base_conformance::*;
use serde_json::Value as Json;
use std::io::{self, Write};
use std::path::PathBuf;

/// A client case for a feature the client does not declare, which the runner does not start the client for.
fn pings_in_upper_case() -> Case<Echo> {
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

/// Upstream's report: a line per case, its identifier and verdict.
fn read_upstream(report: &str) -> Result<Vec<UpstreamVerdict>, Reason> {
    report
        .lines()
        .map(|line| match line.split_once(' ') {
            Some((identifier, "pass")) => Ok(UpstreamVerdict::new(identifier, VerdictKind::Pass)),
            Some((identifier, "fail")) => Ok(UpstreamVerdict::new(identifier, VerdictKind::Fail)),
            _ => Err(Reason::new("upstream's report").with_observed(line)),
        })
        .collect()
}

fn runner() -> Runner<Echo> {
    let runner = Runner::new(cases)
        .client_report(report)
        .upstream("Echo suite", read_upstream);
    #[cfg(feature = "tls")]
    let runner = runner.tls_provider(crate::tls::provider());
    runner
}

/// A fresh directory for one test's files.
fn directory(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("runner")
        .join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn path(directory: &std::path::Path, name: &str) -> String {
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

fn records(path: &str) -> Vec<Json> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn record<'a>(records: &'a [Json], case: &str) -> &'a Json {
    records
        .iter()
        .find(|record| record["identifier"] == case)
        .unwrap()
}

#[test]
fn runs_a_server_and_writes_the_report() {
    let files = directory("server");
    let address = tcp::serve_each(Behaviour::default()).to_string();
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
    assert!(summary.starts_with("echo: 7 cases\npass: 6, non-strict: 0, informational: 0, unimplemented: 0, fail: 0, not applicable: 1\n0 unexpected\n"), "{summary}");
    let records = records(&report);
    assert_eq!(records.len(), 8);
    let header = &records[0];
    assert_eq!(header["record"], "run");
    assert_eq!(header["version"], 1);
    assert_eq!(
        header["target"],
        serde_json::json!({"role": "server", "address": address})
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
        path(&files.join("transcripts"), "echoes_a_line.txt")
    );
    assert!(
        std::fs::read_to_string(files.join("transcripts/echoes_a_line.txt"))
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
        junit.contains("<testsuite name=\"echo\" tests=\"7\" failures=\"0\" skipped=\"1\">"),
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
    let address = tcp::serve_each(Behaviour {
        declines_upper: true,
        ..Behaviour::default()
    })
    .to_string();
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
    let address = tcp::serve_each(Behaviour {
        truncates: true,
        ..Behaviour::default()
    })
    .to_string();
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
    std::fs::write(&expectations, r#"{"echoes_a_line": {"failing": "truncates its replies"}, "answers_size": {"non_strict": "not run"}}"#).unwrap();
    let address = tcp::serve_each(Behaviour {
        truncates: true,
        ..Behaviour::default()
    })
    .to_string();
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
    let address = tcp::serve_each(Behaviour::default()).to_string();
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
            .ends_with("array.json: expected an object of expected verdicts by case")
    );
    let expected = "expected {\"non_strict\": \"reason\"} or {\"failing\": \"reason\"}";
    assert_eq!(
        refusal("string.json", Some(r#"{"echoes_a_line": "x"}"#)),
        format!("`echoes_a_line`: {expected}, observed \"x\"")
    );
    assert_eq!(
        refusal("number.json", Some(r#"{"echoes_a_line": {"failing": 1}}"#)),
        format!("`echoes_a_line`: {expected}, observed {{\"failing\":1}}")
    );
    assert_eq!(
        refusal(
            "skipped.json",
            Some(r#"{"echoes_a_line": {"skipped": "x"}}"#)
        ),
        format!("`echoes_a_line`: {expected}, observed {{\"skipped\":\"x\"}}")
    );
    assert_eq!(
        refusal(
            "unimplemented.json",
            Some(r#"{"upper_case": {"unimplemented": "x"}}"#)
        ),
        "`upper_case` cannot be listed as unimplemented: an implementation says it does not support a feature by not declaring it"
    );
    assert_eq!(
        refusal("unknown.json", Some(r#"{"nothing": {"failing": "x"}}"#)),
        "the implementation's expectations do not match the suite\n  `nothing` names no case of the suite"
    );
}

#[test]
fn refuses_arguments_it_does_not_accept() {
    let usage =
        "the command: expected run, list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT";
    assert_eq!(error(&[]), usage);
    assert_eq!(error(&["frobnicate"]), usage);
    assert_eq!(
        error(&["run"]),
        "the target: expected either `--server ADDRESS`, a server under test, or `-- COMMAND...`, a client under test"
    );
    assert_eq!(
        error(&["run", "--server", "127.0.0.1:1", "--", "client"]),
        error(&["run"])
    );
    assert_eq!(error(&["run", "--"]), error(&["run"]));
    assert_eq!(error(&["run", "--server"]), "`--server` needs a value");
    assert!(error(&["run", "--server", "nowhere"]).starts_with("`--server nowhere`: observed "));
    assert!(error(&["run", "banana"]).starts_with(
        "unexpected argument `banana`: expected run (--server ADDRESS | -- COMMAND...)"
    ));
    assert!(
        error(&["run", "--bogus", "x"]).starts_with("unknown option `--bogus`: expected run (")
    );
    assert_eq!(
        error(&["run", "--client-time-limit", "soon", "--", "client"]),
        "`--client-time-limit soon`: expected a number of seconds"
    );
    assert_eq!(
        error(&["run", "--feature", "lower", "--", "client"]),
        "the feature `lower`: expected one of [\"upper\"]"
    );
    assert_eq!(
        error(&["run", "--case", "nothing", "--", "client"]),
        "`--case nothing` names no case of the suite"
    );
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
    let address = tcp::serve_each(Behaviour::default()).to_string();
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
            "writing the transcript to {file}/echoes_a_line.txt: observed "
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
const CLIENT: &str = "a=${1#*://}; a=${a%%/*}; exec 3<>/dev/tcp/${a%:*}/${a##*:}; printf 'HELLO\\nping\\n' >&3; read -r welcome <&3; read -r reply <&3; printf '%s\\n' \"$reply\"";

#[test]
fn runs_a_client_once_per_case_with_the_case_url() {
    let files = directory("client");
    let report = path(&files, "report.jsonl");
    let (result, summary) = execute(&[
        "run", "--report", &report, "--", "bash", "-c", CLIENT, "bash",
    ]);
    assert_eq!(result, Ok(true), "{summary}");
    let records = records(&report);
    assert_eq!(
        records[0]["target"],
        serde_json::json!({"role": "client", "command": ["bash", "-c", CLIENT, "bash"]})
    );
    assert_eq!(record(&records, "pings")["verdict"]["kind"], "pass");
    assert_eq!(
        record(&records, "pings_in_upper_case")["verdict"]["kind"],
        "unimplemented"
    );
    assert_eq!(records.len(), 3);
}

#[test]
fn stops_a_client_that_does_not_exit() {
    let files = directory("stopped");
    let report = path(&files, "report.jsonl");
    let (result, _) = execute(&[
        "run",
        "--report",
        &report,
        "--client-time-limit",
        "0.1",
        "--",
        "bash",
        "-c",
        "exec sleep 5",
    ]);
    assert_eq!(result, Ok(false));
    let pings = &records(&report)[1];
    assert!(
        pings["verdict"]["reason"]
            .to_string()
            .contains("the client finished without connecting"),
        "{pings}"
    );
    let missing = execute(&["run", "--report", &report, "--", "/nonexistent/client"]);
    assert_eq!(missing.0, Ok(false));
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
        listing.ends_with("\n4 cases, 1 of them functions over the session\n"),
        "{listing}"
    );
    let (result, export) = execute_with(&lister, &["export"]);
    assert_eq!(result, Ok(true));
    let export: Json = serde_json::from_str(&export).unwrap();
    assert_eq!(
        (&export["case_count"], &export["fallback_count"]),
        (&serde_json::json!(4), &serde_json::json!(1))
    );
}

#[test]
fn compares_with_upstream_by_origin() {
    let files = directory("compare");
    let report = path(&files, "report.jsonl");
    let address = tcp::serve_each(Behaviour::default()).to_string();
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
    let agreeing = upstream("agreeing.txt", "4.1 pass\n9.1 pass\n");
    assert_eq!(
        execute(&["compare", "Echo suite", &report, &agreeing]),
        (Ok(true), "0 disagreements with Echo suite\n".to_owned())
    );
    let disagreeing = upstream("disagreeing.txt", "4.1 fail\n9.9 pass\n");
    assert_eq!(
        execute(&["compare", "Echo suite", &report, &disagreeing]),
        (Ok(false), "3 disagreements with Echo suite\n4.1: pass here, fail upstream\n9.9: no verdict here, pass upstream\n9.1: pass here, no verdict upstream\n".to_owned())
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
        "2 disagreements with Echo suite\n4.1: pass here, no verdict upstream\n9.1: pass here, no verdict upstream\n"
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
    let garbled = upstream("garbled.jsonl", "{\n");
    assert!(
        error(&["compare", "Echo suite", &garbled, &missing])
            .starts_with("report line 1: observed ")
    );
    let unreported = upstream(
        "unreported.jsonl",
        r#"{"record": "case", "origin": {"kind": "upstream", "upstream": "Echo suite", "identifier": "4.1"}, "verdict": null}"#,
    );
    assert_eq!(
        execute(&["compare", "Echo suite", &unreported, &agreeing]).1,
        "2 disagreements with Echo suite\n4.1: no verdict here, pass upstream\n9.1: no verdict here, pass upstream\n"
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
        r#"{"record": "case", "origin": {"kind": "upstream", "upstream": "Echo suite", "identifier": "4.1"}, "verdict": {"kind": "great"}}"#,
    );
    assert_eq!(
        error(&["compare", "Echo suite", &unknown, &missing]),
        "report line 1: expected a verdict, observed great"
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
        let (_, certificate, report) = files("tls-server");
        let address = serve_each().to_string();
        let (result, summary) = execute(&[
            "run",
            "--server",
            &address,
            "--tls",
            "--trust-root",
            &certificate,
            "--server-name",
            "localhost",
            "--alpn",
            "echo",
            "--case",
            "echoes_a_line",
            "--report",
            &report,
        ]);
        assert_eq!(result, Ok(true), "{summary}");
        assert_eq!(records(&report)[0]["tls"], true);
        let untrusted = execute(&[
            "run",
            "--server",
            &address,
            "--tls",
            "--server-name",
            "localhost",
            "--case",
            "echoes_a_line",
            "--report",
            &report,
        ]);
        assert_eq!(untrusted.0, Ok(false));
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
    }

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
                        "127.0.0.1:1",
                        "--tls",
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
        assert!(
            server(&["--trust-root", &missing])
                .starts_with(&format!("the certificates in {missing}: observed "))
        );
        assert!(
            server(&["--server-name", "not a name"])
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
                    "127.0.0.1:1",
                    "--tls",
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
                "127.0.0.1:1",
                "--tls",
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
