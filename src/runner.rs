// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner as a library, from which each wire suite builds its own binary, such as `base-http-websocket-conformance`, as Autobahn and h2spec are each one tool for their protocol.
//!
//! A suite's binary is a [`Runner`] given the suite's cases:
//!
//! ```text
//! fn main() -> std::process::ExitCode {
//!     Runner::new(base_http_websocket_conformance::server_and_client_cases).main()
//! }
//! ```
//!
//! Its commands:
//!
//! - `run` runs every case of the target's role over the network, against the server named by `--server URL`, or a client started by the command after `--`, once per case with the case's URL as its last argument, as h2specd runs clients. A server's URL has one of the protocol's [schemes](crate::network::WireProtocol::SCHEMES), such as `ws://localhost:9001/` or `wss://example.com/chat`, which says whether it speaks TLS; the peer sends its authority and request target as the protocol does, and connects to the addresses its host resolves to, the first that accepts. A bare `HOST:PORT` is refused, as are userinfo and a fragment. Over TLS, the server is verified with the certificates of `--trust-root FILE`, as its URL's host, or as `--server-name NAME`, which is the name the peer indicates, and an address is indicated by no name, as RFC 6066 §3 says. A client under test speaks TLS with `--tls`, given `--certificate FILE` and `--key FILE`, and its URL then has the TLS scheme; `--alpn PROTOCOL` offers or accepts protocols for either, and an option of TLS for the other role, or for a target without TLS, is refused. The peer waits for the client to connect for `--client-connect-time-limit SECONDS`, 10 s by default, or until it finishes. A client may run as long as the peer takes over its case, and for `--client-time-limit SECONDS` after, the protocol's timeout by default; then it is stopped with every process it started, as it is when it finishes. A runner interrupted by Ctrl-C does not stop the client, which runs in a process group of its own. The implementation declares its features with `--feature` and lists the verdicts other than a pass it expects in a file given by `--expect`, by role; every run checks both roles' entries, and whether the target role's listed cases apply to the features declared to the run. A case is named by its role and identifier, so a server case and a client case may share an identifier, and `--case NAME` names a case of the target's role. It writes a JSON Lines report, whose records [`SCHEMA`] describes, one record per case after a first record that states the target, a server's URL with the addresses it resolved to, the declared features and whether the run was filtered by `--case`, in which case the report is partial and not evidence. It can write JUnit XML, as h2spec does, with a server's URL as a property, and keep each case's transcript, in a directory per role. It prints a summary by verdict, against the server's URL or a client, and fails when any verdict is not the one expected.
//! - `list` prints the suite's cases with their references, steps and accepted alternatives, without running them.
//! - `export` writes the cases in the language-independent form of [`export`](crate::export), encoding the server cases' frames for a server at `localhost` under the protocol's first scheme, such as `ws://localhost/`, which it records.
//! - `compare UPSTREAM REPORT UPSTREAM_REPORT` reads upstream's report with the suite's reader for it and lists every case on which the two disagree, mapping cases by origin.

mod client_output;
mod comparison;
mod configuration;
mod disagreement;
mod expectations;
mod listing;
mod report;
#[cfg(feature = "tls")]
mod tls;
mod upstream_verdict;

use crate::counted::Counted;
use crate::export::Export;
use crate::network::{ClientCase, ServerCase, ServerTarget, ServerUrl, WireProtocol};
use crate::{
    Applicability, Case, CaseRun, Completed, Declaration, Feature, Origin, Outcome, Prepare,
    Protocol, Reason, Role, Transcript, Verdict,
};
use configuration::{Configuration, Target};
use report::CaseResult;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;
use std::time::Instant;

pub use client_output::ClientOutput;
pub use disagreement::Disagreement;
pub use report::{SCHEMA, VERSION};
pub use upstream_verdict::UpstreamVerdict;

#[cfg(feature = "tls")]
use rustls::crypto::CryptoProvider;
#[cfg(feature = "tls")]
use std::sync::Arc;
#[cfg(feature = "tls")]
use tls::Tls;

/// The commands' usage.
const USAGE: &str = "run, list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT";

/// A reader of upstream's report, from its contents.
pub type UpstreamReader = fn(&str) -> Result<Vec<UpstreamVerdict>, Reason>;

/// A description of what the cases ported from one upstream case accept, comparable with what upstream's report records, such as the close codes of Autobahn's `expectedClose`.
pub type AcceptsDescription<P> = fn(&[&Case<P>]) -> String;

/// A suite's runner.
pub struct Runner<P: WireProtocol> {
    cases: fn() -> Vec<Case<P>>,
    client_report: Option<fn(ClientOutput) -> P::Report>,
    upstreams: Vec<(&'static str, UpstreamReader)>,
    accepts: Vec<(&'static str, AcceptsDescription<P>)>,
    #[cfg(feature = "tls")]
    provider: Option<Arc<CryptoProvider>>,
}

impl<P: WireProtocol> Runner<P>
where
    P::Frame: Serialize,
    P::Handshake: Serialize,
    P::Pattern: Serialize,
{
    /// The runner of the cases `cases` builds, of both roles.
    pub fn new(cases: fn() -> Vec<Case<P>>) -> Self {
        Self {
            cases,
            client_report: None,
            upstreams: Vec::new(),
            accepts: Vec::new(),
            #[cfg(feature = "tls")]
            provider: None,
        }
    }

    /// Runs clients under test, turning what each wrote into the report the suite's report steps judge, such as the JSON object an HTTP client writes.
    pub fn client_report(mut self, report: fn(ClientOutput) -> P::Report) -> Self {
        self.client_report = Some(report);
        self
    }

    /// Compares with `upstream`'s reports, such as `Autobahn|Testsuite`, as ported cases name it in their origin, read by `reader`.
    pub fn upstream(mut self, upstream: &'static str, reader: UpstreamReader) -> Self {
        self.upstreams.push((upstream, reader));
        self
    }

    /// Compares what `upstream`'s cases accept, as its report records it, with what the cases ported from each accept, as `describe` gives it in the same terms, as the comparison with Autobahn does for `expectedClose`.
    pub fn upstream_accepts(
        mut self,
        upstream: &'static str,
        describe: AcceptsDescription<P>,
    ) -> Self {
        self.accepts.push((upstream, describe));
        self
    }

    /// Speaks TLS, when the configuration asks for it, with `provider`.
    #[cfg(feature = "tls")]
    pub fn tls_provider(mut self, provider: Arc<CryptoProvider>) -> Self {
        self.provider = Some(provider);
        self
    }

    /// Runs the command in the process's arguments: success when every verdict was the one expected, 1 when one was not, and 2 when the command could not run.
    pub fn main(&self) -> ExitCode {
        exit_code(self.execute(std::env::args().skip(1), &mut std::io::stdout()))
    }

    /// Runs the command `arguments` give, writing what it prints to `output`: whether every verdict was the one expected, and for `compare`, whether the reports agree.
    ///
    /// # Errors
    ///
    /// When the command cannot run, such as for arguments it does not accept.
    pub fn execute(
        &self,
        arguments: impl IntoIterator<Item = String>,
        output: &mut dyn Write,
    ) -> Result<bool, Reason> {
        let mut arguments = arguments.into_iter();
        let (text, success) = match arguments.next().as_deref() {
            Some("run") => self.run(&Configuration::parse(arguments, P::SCHEMES)?)?,
            Some("list") => (listing::list(&(self.cases)()), true),
            Some("export") => (self.export(), true),
            Some("compare") => self.compare(&arguments.collect::<Vec<_>>())?,
            _ => return Err(Reason::new("the command").with_expected(USAGE)),
        };
        output
            .write_all(text.as_bytes())
            .map_err(|error| Reason::new("writing the output").with_observed(error))?;
        Ok(success)
    }

    fn export(&self) -> String {
        let cases = (self.cases)();
        // The server cases' frames are encoded for a server at `localhost`, as the export records.
        let url = ServerUrl::parse(&format!("{}://localhost/", P::SCHEMES[0].name), P::SCHEMES)
            .expect("a protocol's first scheme names a server at `localhost`");
        let export = Export::new(&cases, |role| match role {
            Role::Server => P::server_codec(&url),
            Role::Client => P::client_codec(),
        })
        .server_url(url.to_string());
        let mut text = serde_json::to_string_pretty(&export)
            .expect("the suite's frames, handshakes and patterns serialise as JSON");
        text.push('\n');
        text
    }

    fn compare(&self, arguments: &[String]) -> Result<(String, bool), Reason> {
        let [upstream, report, upstream_report] = arguments else {
            return Err(Reason::new("compare").with_expected("UPSTREAM REPORT UPSTREAM_REPORT"));
        };
        let names: Vec<&str> = self.upstreams.iter().map(|(name, _)| *name).collect();
        let (_, reader) = self
            .upstreams
            .iter()
            .find(|(name, _)| name == upstream)
            .ok_or_else(|| {
                Reason::new(format!("the upstream `{upstream}`"))
                    .with_expected(format!("one of {names:?}"))
            })?;
        let read = |path: &String| {
            fs::read_to_string(path)
                .map_err(|error| Reason::new(format!("reading {path}")).with_observed(error))
        };
        let cases = (self.cases)();
        let describe = self
            .accepts
            .iter()
            .find(|(name, _)| name == upstream)
            .map(|&(_, describe)| {
                move |role: Role, identifier: &str| {
                    let ported: Vec<&Case<P>> = cases
                        .iter()
                        .filter(|case| {
                            case.metadata().role == role
                                && matches!(&case.metadata().origin, Origin::Upstream { upstream: name, identifier: ported } if *name == **upstream && ported == identifier)
                        })
                        .collect();
                    describe(&ported)
                }
            });
        let disagreements = comparison::compare(
            P::NAME,
            upstream,
            &read(report)?,
            &reader(&read(upstream_report)?)?,
            describe
                .as_ref()
                .map(|describe| describe as comparison::Describe<'_>),
        )?;
        let mut text = format!(
            "{} with {upstream}\n",
            Counted(disagreements.len(), "disagreement", "disagreements")
        );
        for disagreement in &disagreements {
            text.push_str(&format!("{disagreement}\n"));
        }
        Ok((text, disagreements.is_empty()))
    }

    fn run(&self, configuration: &Configuration) -> Result<(String, bool), Reason> {
        let names: Vec<&str> = P::Feature::ALL.iter().map(Feature::name).collect();
        let features = configuration
            .features
            .iter()
            .map(|name| {
                P::Feature::ALL
                    .iter()
                    .copied()
                    .find(|feature| feature.name() == name)
                    .ok_or_else(|| {
                        Reason::new(format!("the feature `{name}`"))
                            .with_expected(format!("one of {names:?}"))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let expected = configuration
            .expectations
            .as_deref()
            .map_or(Ok(Vec::new()), expectations::read)?;
        let cases = (self.cases)();
        check_identifiers(&cases)?;
        let role = match &configuration.target {
            Target::Server { .. } => Role::Server,
            Target::Client(_) => Role::Client,
        };
        // Both roles' expectations are checked, so that a mistake in either shows on any run, though only the target role's against the features declared to it.
        let mut declaration = Declaration::new(features.clone(), []);
        let mut problems = Vec::new();
        for (listed, entries) in expected {
            let listing = Declaration::new(features.clone(), entries);
            if let Err(reason) = listing.check_cases(&cases, listed, listed == role) {
                problems.push(reason);
            }
            if listed == role {
                declaration = listing;
            }
        }
        match problems.len() {
            0 => {}
            1 => return Err(problems.remove(0)),
            _ => {
                return Err(problems.into_iter().fold(
                    Reason::new("the implementation's expectations do not match the suite"),
                    Reason::with_nested,
                ));
            }
        }
        // A case is named by its role and identifier, and a run names the cases of its target's role.
        for name in &configuration.cases {
            let roles: Vec<Role> = cases
                .iter()
                .filter(|case| case.identifier() == name)
                .map(|case| case.metadata().role)
                .collect();
            match roles.first() {
                None => {
                    return Err(Reason::new(format!(
                        "`--case {name}` names no case of the suite"
                    )));
                }
                Some(other) if !roles.contains(&role) => {
                    return Err(Reason::new(format!("`--case {name}`"))
                        .with_expected(format!("a {role} case, as the target is a {role}"))
                        .with_observed(format!("only a {other} case")));
                }
                Some(_) => {}
            }
        }
        let cases: Vec<Case<P>> = cases
            .into_iter()
            .filter(|case| case.metadata().role == role)
            .collect();
        if role == Role::Client && self.client_report.is_none() {
            return Err(Reason::new("a client under test").with_expected(
                "a suite whose runner reads clients' reports, with `client_report`",
            ));
        }
        #[cfg(feature = "tls")]
        let tls = Tls::new(configuration, self.provider.as_ref())?;
        #[cfg(not(feature = "tls"))]
        if configuration.tls {
            return Err(Reason::new("TLS").with_expected("a runner built with the `tls` feature"));
        }
        let declared: Vec<&str> = declaration.features().iter().map(Feature::name).collect();
        // Each record is written as its case finishes, so that a run that stops partway keeps what it found.
        let mut report = fs::File::create(&configuration.report)
            .map_err(|error| Reason::new("writing the report").with_observed(error))?;
        let mut write = |text: String| {
            report
                .write_all(text.as_bytes())
                .map_err(|error| Reason::new("writing the report").with_observed(error))
        };
        // A failure to write the report stops the run, which returns it.
        let mut written = write(report::header(P::NAME, configuration, &declared));
        let mut results = Vec::new();
        for case in cases.into_iter().filter(|case| {
            configuration.cases.is_empty()
                || configuration
                    .cases
                    .iter()
                    .any(|name| name == case.identifier())
        }) {
            if written.is_err() {
                break;
            }
            let result = self.run_case(
                case,
                &declaration,
                configuration,
                #[cfg(feature = "tls")]
                &tls,
            )?;
            written = written.and_then(|()| write(report::record(P::NAME, &result)));
            results.push(result);
        }
        written?;
        let partial = !configuration.cases.is_empty();
        if let Some(path) = &configuration.junit {
            fs::write(
                path,
                report::junit(P::NAME, &configuration.target, &results),
            )
            .map_err(|error| Reason::new("writing the JUnit report").with_observed(error))?;
        }
        let success = results.iter().all(|result| result.unexpected.is_none());
        Ok((
            report::summary(P::NAME, &configuration.target, &results, partial),
            success,
        ))
    }

    fn run_case(
        &self,
        case: Case<P>,
        declaration: &Declaration<P::Feature>,
        configuration: &Configuration,
        #[cfg(feature = "tls")] tls: &Tls,
    ) -> Result<CaseResult<P::Feature>, Reason> {
        let metadata = case.metadata().clone();
        let identifier = metadata.identifier.to_string();
        let mut result = CaseResult {
            expected: declaration.expected(&identifier).cloned(),
            verdict: None,
            not_applicable: None,
            unexpected: None,
            duration: None,
            transcript: None,
            transcript_path: None,
            metadata,
        };
        match declaration.applicability(&result.metadata) {
            Applicability::NotApplicable(reason) => result.not_applicable = Some(reason),
            Applicability::Unimplemented(reason) => {
                result.verdict = Some(Verdict::Unimplemented(reason))
            }
            Applicability::Applicable => {
                let start = Instant::now();
                let run = CaseRun::new(case, declaration.features().to_vec());
                // A panic in the suite's code fails its case alone; the rest of the run goes on.
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    self.complete(
                        run,
                        configuration,
                        #[cfg(feature = "tls")]
                        tls,
                    )
                    .into_outcome()
                }))
                .unwrap_or_else(|panic| Outcome {
                    identifier: identifier.clone(),
                    verdict: Verdict::Fail(result.metadata.reason(
                        Reason::new("the case panicked").with_observed(panic_message(&*panic)),
                    )),
                    transcript: Transcript::new(),
                });
                result.duration = Some(start.elapsed());
                result.unexpected = declaration.grade(&identifier, &outcome.verdict).err();
                // The transcript is kept for the JUnit report only when it shows a failure.
                let kept = configuration.junit.is_some() && result.unexpected.is_some();
                if configuration.transcripts.is_some() || kept {
                    let transcript = outcome.transcript.to_string();
                    if let Some(directory) = &configuration.transcripts {
                        let directory = directory.join(result.metadata.role.name());
                        let path = directory.join(format!("{identifier}.txt"));
                        fs::create_dir_all(&directory)
                            .and_then(|()| fs::write(&path, &transcript))
                            .map_err(|error| {
                                Reason::new(format!("writing the transcript to {}", path.display()))
                                    .with_observed(error)
                            })?;
                        result.transcript_path = Some(path);
                    }
                    result.transcript = kept.then_some(transcript);
                }
                result.verdict = Some(outcome.verdict);
            }
        }
        Ok(result)
    }

    fn complete(
        &self,
        run: CaseRun<P>,
        configuration: &Configuration,
        #[cfg(feature = "tls")] tls: &Tls,
    ) -> Completed<P> {
        match &configuration.target {
            Target::Server { url, addresses } => {
                #[allow(unused_mut)]
                let mut target = ServerTarget::at(url.clone(), addresses.clone());
                #[cfg(feature = "tls")]
                if let Some(tls) = &tls.client {
                    target = target.tls(tls.clone());
                }
                ServerCase::prepare(run)
                    .expect("the runner runs only the cases of the target's role")
                    .run(target)
            }
            Target::Client(command) => {
                let mut case = ClientCase::prepare(run)
                    .expect("the runner binds a port on loopback for each client case");
                #[cfg(feature = "tls")]
                if let Some(tls) = &tls.server {
                    case = case.tls(tls.clone());
                }
                if let Some(limit) = configuration.client_connect_time_limit {
                    case = case.connect_time_limit(limit);
                }
                let report = self
                    .client_report
                    .expect("a runner of clients reads their reports");
                let limit = configuration.client_time_limit.unwrap_or(P::TIMEOUT);
                case.run_watched(|url, peer_finished| {
                    report(ClientOutput::run(command, url, peer_finished, limit))
                })
            }
        }
    }
}

/// Refuses cases whose identifiers could not name a test, nor so a transcript's file, and cases that share both role and identifier, as a case is named by the two. Cases of different roles may share an identifier, as Autobahn's cases do.
fn check_identifiers<P: Protocol>(cases: &[Case<P>]) -> Result<(), Reason> {
    let mut problems = Reason::new("the suite's case identifiers");
    let mut named = HashSet::with_capacity(cases.len());
    for case in cases {
        let identifier = case.identifier();
        let role = case.metadata().role;
        if !named.insert((role, identifier)) {
            problems.push(Reason::new(format!(
                "`{identifier}` names more than one {role} case"
            )));
        }
        let mut characters = identifier.chars();
        let valid = characters
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
            && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
            && identifier != "_";
        if !valid {
            problems.push(
                Reason::new(format!("`{identifier}`"))
                    .with_expected("a Rust identifier, as it names the case's test"),
            );
        }
    }
    if problems.nested().is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// What a panic said, when it said it as text.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic without a message")
}

/// The process's status for a command's result, printing why it could not run.
fn exit_code(result: Result<bool, Reason>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::exit_code;
    use crate::Reason;
    use std::process::ExitCode;

    #[test]
    fn exits_by_whether_every_verdict_was_expected() {
        assert_eq!(exit_code(Ok(true)), ExitCode::SUCCESS);
        assert_eq!(exit_code(Ok(false)), ExitCode::from(1));
        assert_eq!(
            exit_code(Err(Reason::new("the command"))),
            ExitCode::from(2)
        );
    }
}
