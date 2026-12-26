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
//! - `run` runs every case of the target's role over the network, against a server at `--server ADDRESS`, or a client started by the command after `--`, once per case with the case's URL as its last argument, as h2specd runs clients. The implementation declares its features with `--feature` and lists the verdicts other than a pass it expects in a file given by `--expect`. It writes a JSON Lines report, one record per case after a first record that states the target, the declared features and whether the run was filtered by `--case`, in which case the report is partial and not evidence. It can write JUnit XML, as h2spec does, and keep each case's transcript. It prints a summary by verdict, and fails when any verdict is not the one expected.
//! - `list` prints the suite's cases with their references, steps and accepted alternatives, without running them.
//! - `export` writes the cases in the language-independent form of [`export`](crate::export).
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

use crate::export::Export;
use crate::network::{ClientCase, ServerCase, ServerTarget, WireProtocol};
use crate::{
    Applicability, Case, CaseRun, Completed, Declaration, Feature, Prepare, Reason, Role, Verdict,
};
use configuration::{Configuration, Target};
use report::CaseResult;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::process::ExitCode;
use std::time::{Duration, Instant};

pub use client_output::ClientOutput;
pub use disagreement::Disagreement;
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

/// A suite's runner.
pub struct Runner<P: WireProtocol> {
    cases: fn() -> Vec<Case<P>>,
    client_report: Option<fn(ClientOutput) -> P::Report>,
    upstreams: Vec<(&'static str, UpstreamReader)>,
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
            Some("run") => self.run(&Configuration::parse(arguments)?)?,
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
        let mut text = serde_json::to_string_pretty(&Export::new(&cases, P::codec))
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
        let disagreements =
            comparison::compare(upstream, &read(report)?, &reader(&read(upstream_report)?)?)?;
        let mut text = format!("{} disagreements with {upstream}\n", disagreements.len());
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
        let declaration = Declaration::new(features, expected);
        let cases = (self.cases)();
        declaration.check_cases(&cases)?;
        if let Some(name) = configuration
            .cases
            .iter()
            .find(|&name| !cases.iter().any(|case| case.identifier() == name))
        {
            return Err(Reason::new(format!(
                "`--case {name}` names no case of the suite"
            )));
        }
        let role = match &configuration.target {
            Target::Server(_) => Role::Server,
            Target::Client(_) => Role::Client,
        };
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
        let mut report = report::header(P::NAME, configuration, &declared);
        let mut results = Vec::new();
        for case in cases.into_iter().filter(|case| {
            case.metadata().role == role
                && (configuration.cases.is_empty()
                    || configuration
                        .cases
                        .iter()
                        .any(|name| name == case.identifier()))
        }) {
            let result = self.run_case(
                case,
                &declaration,
                configuration,
                #[cfg(feature = "tls")]
                &tls,
            )?;
            report.push_str(&report::record(P::NAME, &result));
            results.push(result);
        }
        let partial = !configuration.cases.is_empty();
        let junit = configuration
            .junit
            .as_ref()
            .map(|path| (path, report::junit(P::NAME, &results)));
        fs::write(&configuration.report, report)
            .and_then(|()| junit.map_or(Ok(()), |(path, junit)| fs::write(path, junit)))
            .map_err(|error| Reason::new("writing the report").with_observed(error))?;
        let success = results.iter().all(|result| result.unexpected.is_none());
        Ok((report::summary(P::NAME, &results, partial), success))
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
                let outcome = self
                    .complete(
                        run,
                        configuration,
                        #[cfg(feature = "tls")]
                        tls,
                    )
                    .into_outcome();
                result.duration = Some(start.elapsed());
                result.unexpected = declaration.grade(&identifier, &outcome.verdict).err();
                let transcript = outcome.transcript.to_string();
                if let Some(directory) = &configuration.transcripts {
                    let path = directory.join(format!("{identifier}.txt"));
                    fs::create_dir_all(directory)
                        .and_then(|()| fs::write(&path, &transcript))
                        .map_err(|error| {
                            Reason::new(format!("writing the transcript to {}", path.display()))
                                .with_observed(error)
                        })?;
                    result.transcript_path = Some(path);
                }
                result.transcript = Some(transcript);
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
            Target::Server(address) => {
                #[allow(unused_mut)]
                let mut target = ServerTarget::new(*address);
                #[cfg(feature = "tls")]
                if let Some(tls) = &tls.client {
                    target = target.tls(tls.clone());
                }
                ServerCase::prepare(run)
                    .expect("the runner runs only the cases of the target's role")
                    .run(target)
            }
            Target::Client(command) => {
                #[allow(unused_mut)]
                let mut case = ClientCase::prepare(run)
                    .expect("the runner binds a port on loopback for each client case");
                #[cfg(feature = "tls")]
                if let Some(tls) = &tls.server {
                    case = case.tls(tls.clone());
                }
                let report = self
                    .client_report
                    .expect("a runner of clients reads their reports");
                let limit = configuration
                    .client_time_limit
                    .unwrap_or(P::TIMEOUT + Duration::from_secs(1));
                case.run(|url| report(ClientOutput::run(command, url, limit)))
            }
        }
    }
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
