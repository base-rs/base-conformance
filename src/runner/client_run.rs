// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::configuration::Configuration;
use super::report::{self, CaseResult, ReportFile};
use super::{CaseState, Prepared, conclude, judge, unrun};
use crate::network::{CONNECT_TIME_LIMIT, Clock, Connection, Restart, WireProtocol, outcome_on};
use crate::{Case, Declaration, Metadata, Reason, Verdict};
use std::io::Write;
use std::net::TcpListener;
use std::time::Duration;

#[cfg(feature = "tls")]
use crate::network::TlsServer;

/// A run of clients under test that the suite routes to its cases itself, as [`Runner::clients`](super::Runner::clients) starts it: the suite accepts each connection with [`accept`](Self::accept), reads what the client asks for, and either answers it itself, by the case's [`state`](Self::state), or runs the case on the connection with [`run`](Self::run), one case at a time. [`finish`](Self::finish) ends the run.
pub struct ClientRun<P: WireProtocol> {
    url: String,
    configuration: Configuration,
    declaration: Declaration<P::Feature>,
    /// The cases the run names, in the suite's order, each with its result.
    entries: Vec<Entry<P>>,
    #[cfg(feature = "tls")]
    tls: Option<TlsServer>,
    report: ReportFile,
    /// When the wait for the next connection is counted from.
    clock: Clock,
    connect_time_limit: Duration,
}

/// A case of the run, with its result so far.
struct Entry<P: WireProtocol> {
    result: CaseResult<P::Feature>,
    /// Whether the run offers the case, as it applies and is implemented.
    offered: bool,
    /// The case, until it runs.
    case: Option<Case<P>>,
}

impl<P: WireProtocol> std::fmt::Debug for ClientRun<P> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClientRun")
            .field("url", &self.url())
            .field("cases", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl<P: WireProtocol> ClientRun<P> {
    /// The run `configuration` describes, as `prepared`, recording at once the cases it does not offer.
    pub(super) fn new(configuration: Configuration, prepared: Prepared<P>) -> Result<Self, Reason> {
        let Prepared {
            declaration,
            cases,
            #[cfg(feature = "tls")]
            tls,
            mut report,
        } = prepared;
        let mut entries = Vec::with_capacity(cases.len());
        for case in cases {
            let (result, offered) = unrun(case.metadata().clone(), &declaration);
            if !offered {
                report.write(&report::record(P::NAME, &result));
            }
            entries.push(Entry {
                result,
                offered,
                case: offered.then_some(case),
            });
        }
        let url = configuration
            .target
            .routed()
            .expect("a run the suite routes is configured with its URL")
            .url
            .clone();
        let connect_time_limit = configuration
            .client_connect_time_limit
            .unwrap_or(CONNECT_TIME_LIMIT);
        report.check()?;
        Ok(Self {
            url,
            configuration,
            declaration,
            entries,
            #[cfg(feature = "tls")]
            tls: tls.server,
            report,
            clock: Clock::new(),
            connect_time_limit,
        })
    }

    /// The URL of the suite's listener, to which the suite adds its routes' paths: the protocol's scheme that speaks TLS as the run does, and the authority the suite gave, such as `ws://localhost:9001`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The cases the run offers, in the suite's order, which stays the same from run to run of the same cases, so that a client may name them by their place.
    pub fn cases(&self) -> impl Iterator<Item = &Metadata<P::Feature>> {
        self.entries
            .iter()
            .filter(|entry| entry.offered)
            .map(|entry| &entry.result.metadata)
    }

    /// Where the client case `identifier` stands.
    pub fn state(&self, identifier: &str) -> CaseState<'_> {
        match self.entry(identifier) {
            None => CaseState::NotOffered,
            Some(Entry {
                case: None,
                result:
                    CaseResult {
                        verdict: Some(verdict),
                        ..
                    },
                ..
            }) => CaseState::Ran(verdict),
            Some(_) => CaseState::Pending,
        }
    }

    /// Whether every case the run offers has run.
    pub fn complete(&self) -> bool {
        self.entries.iter().all(|entry| entry.case.is_none())
    }

    fn entry(&self, identifier: &str) -> Option<&Entry<P>> {
        self.entries
            .iter()
            .find(|entry| entry.offered && entry.result.metadata.identifier == identifier)
    }

    /// Accepts the next connection from the client under test on `listener`, which it sets not to block, completing TLS's handshake when the run speaks TLS: `None` once `--client-connect-time-limit`, 10 s by default, has passed without one.
    ///
    /// The wait is counted from the start of the run, or else from the end of the last connection accepted: when it is closed or dropped, whether the suite answered it itself or refused it, and when [`run`](Self::run) returns. So the wait runs out only when the client under test stops connecting, however long the run takes. Only `None` ends the wait: a connection that fails to arrive, such as one whose TLS handshake fails, gives its error and restarts the wait, so the suite logs it and accepts again. A listener that fails gives its error too, but restarts nothing and is tried again no sooner than accepting polls, so that one that keeps failing ends the wait as an idle one does.
    ///
    /// # Errors
    ///
    /// When setting the listener not to block, accepting, or TLS's handshake fails.
    pub fn accept(&self, listener: &TcpListener) -> Result<Option<Connection>, Reason> {
        Connection::accept(
            listener,
            #[cfg(feature = "tls")]
            self.tls.as_ref(),
            self.clock.since().checked_add(self.connect_time_limit),
            P::TIMEOUT,
            Restart(Some(self.clock.clone())),
        )
    }

    /// Runs the client case `identifier`, which must be [`Pending`](CaseState::Pending), on `connection`, on the calling thread, as [`ClientCase::on`](crate::network::ClientCase::on) does, and records its result in the report. A panic in the suite's code fails the case alone. The wait for the next connection restarts when it returns.
    ///
    /// # Errors
    ///
    /// When the case is not pending, or when its record or transcript cannot be written. A failed write ends the run: every later `run` and [`finish`](Self::finish) gives the same error.
    pub fn run(&mut self, identifier: &str, connection: Connection) -> Result<(), Reason> {
        let _restart = Restart(Some(self.clock.clone()));
        // A run that has failed runs no more.
        self.report.check()?;
        let subject = || Reason::new(format!("running the client case `{identifier}`"));
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.offered && entry.result.metadata.identifier == identifier)
            .ok_or_else(|| subject().with_expected("a case the run offers"))?;
        let case = entry.case.take().ok_or_else(|| {
            subject()
                .with_expected("a case that has not run")
                .with_observed("it has run")
        })?;
        let features = self.declaration.features();
        let report = &mut self.report;
        judge(
            &mut entry.result,
            &self.declaration,
            &self.configuration,
            || outcome_on(&case, features, connection),
        )
        .inspect_err(|reason| report.stop(reason.clone()))?;
        self.report.write(&report::record(P::NAME, &entry.result));
        self.report.check()
    }

    /// Ends the run: fails each case the run offers that has not run, as the client under test never connected for it, writes their records and the JUnit report, and writes the summary to `output`. Whether every verdict was the one expected.
    ///
    /// # Errors
    ///
    /// When a write failed earlier in the run, or the report, the JUnit report or the output cannot be written.
    pub fn finish(mut self, output: &mut dyn Write) -> Result<bool, Reason> {
        let mut results = Vec::with_capacity(self.entries.len());
        for mut entry in self.entries {
            if entry.case.take().is_some() {
                let identifier = entry.result.metadata.identifier.to_string();
                let verdict = Verdict::Fail(
                    entry.result.metadata.reason(
                        Reason::new("the client under test")
                            .with_expected("a connection for the case")
                            .with_observed("none before the run ended"),
                    ),
                );
                entry.result.unexpected = self.declaration.grade(&identifier, &verdict).err();
                entry.result.verdict = Some(verdict);
                self.report.write(&report::record(P::NAME, &entry.result));
            }
            results.push(entry.result);
        }
        let (summary, success) = self
            .report
            .check()
            .and_then(|()| conclude(P::NAME, &self.configuration, &results))?;
        output
            .write_all(summary.as_bytes())
            .map_err(|error| Reason::new("writing the output").with_observed(error))?;
        Ok(success)
    }
}
