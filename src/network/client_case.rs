// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

#[cfg(feature = "runner")]
use super::Connection;
use super::{WireExchange, WireProtocol, failure};
#[cfg(feature = "runner")]
use crate::Outcome;
use crate::{Case, CaseRun, Completed, Prepare, Protocol, Reason, Role};
use std::net::{SocketAddr, TcpListener};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[cfg(feature = "tls")]
use super::TlsServer;

/// How long the peer waits for the client under test to connect, unless [`ClientCase::connect_time_limit`] says otherwise: long enough for its process to start on a loaded machine, and beyond the protocol's timeout for one expectation as long as that is well under it, as upstream's two seconds are.
pub(crate) const CONNECT_TIME_LIMIT: Duration = Duration::from_secs(10);

/// A client case, handed to the implementation's runner function, bound to a port of its own on loopback. The runner function runs the case with a closure that runs the real client against [`url`](Self::url) and returns what the client reports.
///
/// ```text
/// fn run_client(case: ClientCase<WebSocket>) -> Completed<WebSocket> {
///     case.run(|url| run_echo_client(url))
/// }
/// ```
#[derive(Debug)]
pub struct ClientCase<P: Protocol> {
    run: CaseRun<P>,
    listener: TcpListener,
    connect_time_limit: Duration,
    #[cfg(feature = "tls")]
    tls: Option<TlsServer>,
}

impl<P: WireProtocol> ClientCase<P> {
    /// The case.
    pub fn case(&self) -> &Case<P> {
        self.run.case()
    }

    /// The address the peer listens on.
    pub fn address(&self) -> SocketAddr {
        self.listener
            .local_addr()
            .expect("a bound listener has an address")
    }

    /// Accepts the client under test over TLS, as `tls` describes, and gives it the URL with the TLS scheme.
    #[cfg(feature = "tls")]
    pub fn tls(mut self, tls: TlsServer) -> Self {
        self.tls = Some(tls);
        self
    }

    /// Waits for the client under test to connect for `limit`, rather than 10 s, unless the client finishes first; the wait is the client's to start in, and is not one of the case's.
    pub fn connect_time_limit(mut self, limit: Duration) -> Self {
        self.connect_time_limit = limit;
        self
    }

    /// The URL the client under test is given.
    pub fn url(&self) -> String {
        #[cfg(feature = "tls")]
        let tls = self.tls.is_some();
        #[cfg(not(feature = "tls"))]
        let tls = false;
        P::client_url(self.address(), tls, self.case())
    }

    /// Runs the case: the peer accepts and interprets on a thread of its own, while `client` runs on the calling thread with the case's URL and returns the client's report, which the case's report steps judge.
    ///
    /// The peer stops waiting for the client's connection once `client` has returned. A panic in `client`, or else in the peer, such as in the suite's patterns, is propagated once the peer has finished.
    pub fn run(self, client: impl FnOnce(&str) -> P::Report) -> Completed<P> {
        self.run_watched(|url, _| client(url))
    }

    /// Runs the case as [`run`](Self::run) does, giving `client` as well whether the peer has finished interpreting the case, after which nothing the client does can change the verdict but its report.
    pub(crate) fn run_watched(
        self,
        client: impl FnOnce(&str, &dyn Fn() -> bool) -> P::Report,
    ) -> Completed<P> {
        let url = self.url();
        let finished = Arc::new(AtomicBool::new(false));
        let (reporter, reports) = mpsc::channel();
        let exchange = WireExchange::accepting(
            self.listener,
            #[cfg(feature = "tls")]
            self.tls,
            Arc::clone(&finished),
            self.connect_time_limit,
            reports,
        );
        let run = self.run;
        let peer = thread::spawn(move || {
            let mut exchange = exchange;
            run.run(&mut exchange)
        });
        let report = catch_unwind(AssertUnwindSafe(|| client(&url, &|| peer.is_finished())));
        finished.store(true, Ordering::Release);
        let panic = report
            .map(|report| {
                // The peer may have finished without waiting for the report.
                let _ = reporter.send(report);
            })
            .err();
        drop(reporter);
        match (panic, peer.join()) {
            (Some(panic), _) | (None, Err(panic)) => resume_unwind(panic),
            (None, Ok(completed)) => completed,
        }
    }

    /// Runs `run`, a client case, on `connection`, which the suite has accepted from the client under test with [`ClientRun::accept`](crate::runner::ClientRun::accept), on the calling thread. What has been read from the connection is decoded first, as if it had just arrived, so that the case's handshake step judges the request the suite read to choose the case; its transcript records those bytes at the times they arrived, counted from the connection's acceptance. The client under test gives no report, so a report step fails. The run's wait for the next connection restarts as the case takes the connection over; [`ClientRun::run`](crate::runner::ClientRun::run) restarts it again as the case ends.
    ///
    /// # Errors
    ///
    /// When `run` is not a client case.
    #[cfg(feature = "runner")]
    pub fn on(run: CaseRun<P>, connection: Connection) -> Result<Completed<P>, Reason> {
        client_role(run.case())?;
        Ok(Completed {
            outcome: outcome_on(run.case(), run.features(), connection),
        })
    }
}

/// The outcome of the client case `case`, for an implementation declaring `features`, run on `connection`, as [`ClientCase::on`] runs it.
#[cfg(feature = "runner")]
pub(crate) fn outcome_on<P: WireProtocol>(
    case: &Case<P>,
    features: &[P::Feature],
    connection: Connection,
) -> Outcome<P> {
    crate::case_run::outcome(case, features, &mut WireExchange::taking(connection))
}

/// Refuses a case that is not a client case.
fn client_role<P: Protocol>(case: &Case<P>) -> Result<(), Reason> {
    if case.metadata().role == Role::Client {
        Ok(())
    } else {
        Err(Reason::new("role")
            .with_expected("a client case")
            .with_observed("a server case"))
    }
}

impl<P: WireProtocol> Prepare<P> for ClientCase<P> {
    fn prepare(run: CaseRun<P>) -> Result<Self, Reason> {
        client_role(run.case())?;
        // The peer polls the listener, so that it stops waiting once the client has finished without connecting.
        TcpListener::bind(("127.0.0.1", 0))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map(|listener| Self {
                run,
                listener,
                connect_time_limit: CONNECT_TIME_LIMIT,
                #[cfg(feature = "tls")]
                tls: None,
            })
            .map_err(failure("listening on loopback"))
    }
}
