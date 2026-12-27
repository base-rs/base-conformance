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
//! - A suite whose client under test connects to one listener for each case, as Autobahn's `fuzzingserver` drives a client, routes it itself, with [`Runner::clients`] in place of `run`: the suite accepts each connection with [`ClientRun::accept`], reads the request it routes by, and either answers it itself, by the case's [`CaseState`], or runs the case on the connection with [`ClientRun::run`], one case at a time, while the runner keeps the report, JUnit and transcripts as `run` does. The run waits for each connection for `--client-connect-time-limit`, from the start of the run and again from the end of each connection, and when none arrives the suite ends it with [`ClientRun::finish`], which fails each case not run. Its report's first record holds the listener's URL and the routing, and the suite's binary exits with [`exit_code`].
//! - `list` prints the suite's cases with their references, steps and accepted alternatives, without running them.
//! - `export` writes the cases in the language-independent form of [`export`](crate::export), encoding the server cases' frames for a server at `localhost` under the protocol's first scheme, such as `ws://localhost/`, which it records.
//! - `compare UPSTREAM REPORT UPSTREAM_REPORT` reads upstream's report with the suite's reader for it and lists every case on which the two disagree, mapping cases by origin.

mod case_state;
mod client_output;
mod client_run;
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
    Applicability, Case, CaseRun, Completed, Declaration, Feature, Metadata, Origin, Outcome,
    Prepare, Protocol, Reason, Role, Transcript, Verdict,
};
use configuration::{Configuration, Target};
use report::{CaseResult, ReportFile};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;
use std::time::Instant;

pub use case_state::CaseState;
pub use client_output::ClientOutput;
pub use client_run::ClientRun;
pub use configuration::ROUTED_USAGE;
pub use disagreement::Disagreement;
pub use report::{SCHEMA, VERSION};
pub use upstream_verdict::UpstreamVerdict;

#[cfg(feature = "tls")]
use rustls::crypto::CryptoProvider;
#[cfg(feature = "tls")]
use std::sync::Arc;
#[cfg(feature = "tls")]
use tls::Tls;

/// The commands' usage, with a suite's own `commands` after `run`, such as the usage of a `clients` command that gives [`ROUTED_USAGE`] after its own options: `run, list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT` without them, as [`Runner::execute`] refuses a command it does not know.
pub fn usage(commands: &[&str]) -> String {
    let mut usage = String::from("run, ");
    for command in commands {
        usage.push_str(command);
        usage.push_str(", ");
    }
    usage.push_str("list, export, or compare UPSTREAM REPORT UPSTREAM_REPORT");
    usage
}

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
            Some("run") => self.run(&Configuration::parse(arguments, P::SCHEMES, None)?)?,
            Some("list") => (listing::list(&(self.cases)()), true),
            Some("export") => (self.export(), true),
            Some("compare") => self.compare(&arguments.collect::<Vec<_>>())?,
            _ => return Err(Reason::new("the command").with_expected(usage(&[]))),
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

    /// Starts a run of clients under test that the suite routes to its cases itself, as Autobahn's fuzzing server does: the suite listens at `authority`, such as `localhost:9001`, and reads what the client asks for on each connection it accepts, either answering it itself or running the case it names on the connection. `routing` names how the suite routes, such as `native`, in lower case, as the report records it.
    ///
    /// `arguments` are those of `run`, but for the target: `--feature`, `--expect`, `--report`, `--junit`, `--transcripts`, `--case`, `--client-connect-time-limit`, and with the `tls` feature `--tls`, `--certificate`, `--key` and `--alpn`. The run writes the report's first record, and the records of the cases that do not apply or are unimplemented, which it does not offer, at once.
    ///
    /// ```text
    /// let mut run = runner.clients(arguments, "localhost:9001", "native")?;
    /// let listener = TcpListener::bind("localhost:9001")?;
    /// while let Some(connection) = run.accept(&listener).transpose() {
    ///     let mut connection = match connection {
    ///         Ok(connection) => connection,
    ///         // A connection that fails to arrive restarts the wait for the next.
    ///         Err(reason) => { log(reason); continue; }
    ///     };
    ///     let deadline = Instant::now() + Duration::from_secs(2);
    ///     if let Err(reason) = connection.read_until(has_head, 8192, deadline) {
    ///         log(reason);
    ///         continue;
    ///     }
    ///     match route(connection.read()) {
    ///         Route::Case(id) if run.state(&id) == CaseState::Pending => run.run(&id, connection)?,
    ///         // A reply of the suite's own, such as 404 for `CaseState::NotOffered`, or 409 when the case ran.
    ///         other => if let Err(reason) = connection.write_all(&reply(&run, other), deadline) { log(reason) },
    ///     }
    ///     // The native routing ends the run once every case has run.
    ///     if run.complete() { break; }
    /// }
    /// let success = run.finish(&mut std::io::stdout())?;
    /// ```
    ///
    /// # Errors
    ///
    /// When the arguments are not those of such a run, the expectations do not match the suite, `routing` is not a lower-case token, `authority` is not an authority alone, or the report cannot be written.
    pub fn clients(
        &self,
        arguments: impl IntoIterator<Item = String>,
        authority: &str,
        routing: &str,
    ) -> Result<ClientRun<P>, Reason> {
        let mut characters = routing.chars();
        let token = characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && characters.all(|character| {
                character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
            });
        if !token {
            return Err(Reason::new(format!("the routing `{routing}`"))
                .with_expected("a lower-case token, such as `native`"));
        }
        // The authority is the URL's, to which the suite adds its routes' paths.
        if authority.is_empty()
            || authority.contains(|character: char| {
                matches!(character, '/' | '?' | '#' | '@') || character.is_whitespace()
            })
        {
            return Err(Reason::new(format!("the authority `{authority}`"))
                .with_expected("a host and port, such as `localhost:9001`"));
        }
        let configuration =
            Configuration::parse(arguments, P::SCHEMES, Some((authority, routing)))?;
        let prepared = self.prepare(&configuration)?;
        ClientRun::new(configuration, prepared)
    }

    /// What a run of `configuration` needs before its first case: the target role's cases it runs, by the declaration, with the target's TLS, and the report, whose first record it writes.
    fn prepare(&self, configuration: &Configuration) -> Result<Prepared<P>, Reason> {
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
            Target::Client { .. } => Role::Client,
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
            .filter(|case| {
                case.metadata().role == role
                    && (configuration.cases.is_empty()
                        || configuration
                            .cases
                            .iter()
                            .any(|name| name == case.identifier()))
            })
            .collect();
        if configuration.target.routed().is_none()
            && role == Role::Client
            && self.client_report.is_none()
        {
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
        let mut report = ReportFile::create(&configuration.report)?;
        report.write(&report::header(P::NAME, configuration, &declared));
        Ok(Prepared {
            declaration,
            cases,
            #[cfg(feature = "tls")]
            tls,
            report,
        })
    }

    fn run(&self, configuration: &Configuration) -> Result<(String, bool), Reason> {
        let Prepared {
            declaration,
            cases,
            #[cfg(feature = "tls")]
            tls,
            mut report,
        } = self.prepare(configuration)?;
        let mut results = Vec::with_capacity(cases.len());
        for case in cases {
            if report.failed() {
                break;
            }
            let (mut result, runs) = unrun(case.metadata().clone(), &declaration);
            if runs {
                let run = CaseRun::new(case, declaration.features().to_vec());
                judge(&mut result, &declaration, configuration, || {
                    self.complete(
                        run,
                        configuration,
                        #[cfg(feature = "tls")]
                        &tls,
                    )
                    .into_outcome()
                })?;
            }
            report.write(&report::record(P::NAME, &result));
            results.push(result);
        }
        report
            .check()
            .and_then(|()| conclude(P::NAME, configuration, &results))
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
            Target::Client { command, .. } => {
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

/// What a run needs before its first case, as [`Runner::prepare`] gives it, with the report's first record written.
struct Prepared<P: Protocol> {
    declaration: Declaration<P::Feature>,
    /// The cases of the target's role the run names, in the suite's order.
    cases: Vec<Case<P>>,
    #[cfg(feature = "tls")]
    tls: Tls,
    report: ReportFile,
}

/// The result of the case `metadata` describes before it runs, by `declaration`, and whether it runs, as it applies and is implemented.
fn unrun<F: Feature>(metadata: Metadata<F>, declaration: &Declaration<F>) -> (CaseResult<F>, bool) {
    let mut result = CaseResult {
        expected: declaration.expected(&metadata.identifier).cloned(),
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
            result.verdict = Some(Verdict::Unimplemented(reason));
        }
        Applicability::Applicable => return (result, true),
    }
    (result, false)
}

/// Runs a case with `run`, recording in `result` its verdict, graded by `declaration`, how long it ran, and its transcript, as `configuration` keeps it. A panic in the suite's code fails its case alone.
///
/// # Errors
///
/// When the transcript cannot be written.
fn judge<P: Protocol>(
    result: &mut CaseResult<P::Feature>,
    declaration: &Declaration<P::Feature>,
    configuration: &Configuration,
    run: impl FnOnce() -> Outcome<P>,
) -> Result<(), Reason> {
    let start = Instant::now();
    let identifier = result.metadata.identifier.to_string();
    let outcome = panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| Outcome {
        identifier: identifier.clone(),
        verdict: Verdict::Fail(
            result
                .metadata
                .reason(Reason::new("the case panicked").with_observed(panic_message(&*panic))),
        ),
        transcript: Transcript::new(),
    });
    result.duration = Some(start.elapsed());
    result.unexpected = declaration.grade(&identifier, &outcome.verdict).err();
    // The verdict is kept before the transcript is written, so that a case whose transcript cannot be written still shows as run.
    result.verdict = Some(outcome.verdict);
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
    Ok(())
}

/// Ends a run of `suite`'s cases with `results`: writes the JUnit report, if `configuration` asks for it, and gives the summary, and whether every verdict was the one expected.
///
/// # Errors
///
/// When the JUnit report cannot be written.
fn conclude<F>(
    suite: &str,
    configuration: &Configuration,
    results: &[CaseResult<F>],
) -> Result<(String, bool), Reason> {
    if let Some(path) = &configuration.junit {
        fs::write(path, report::junit(suite, &configuration.target, results))
            .map_err(|error| Reason::new("writing the JUnit report").with_observed(error))?;
    }
    let success = results.iter().all(|result| result.unexpected.is_none());
    let partial = !configuration.cases.is_empty();
    Ok((
        report::summary(suite, &configuration.target, results, partial),
        success,
    ))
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

/// The process's status for a command's result, printing why it could not run: success when every verdict was the one expected, 1 when one was not, and 2 when the command could not run, as [`Runner::main`] exits. A suite whose binary routes clients itself exits with it.
pub fn exit_code(result: Result<bool, Reason>) -> ExitCode {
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
