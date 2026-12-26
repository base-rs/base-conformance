// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::{ServerTarget, WireExchange, WireProtocol};
use crate::{Case, CaseRun, Completed, Prepare, Protocol, Reason, Role};

/// A server case, handed to the implementation's runner function, which starts a fresh server for it and runs it against the server's address.
///
/// ```text
/// fn run_server(case: ServerCase<WebSocket>) -> Completed<WebSocket> {
///     let server = start_server_on_loopback();
///     case.run(server.address())
/// }
/// ```
#[derive(Debug)]
pub struct ServerCase<P: Protocol> {
    run: CaseRun<P>,
}

impl<P: WireProtocol> ServerCase<P> {
    /// The case.
    pub fn case(&self) -> &Case<P> {
        self.run.case()
    }

    /// Runs the case against the server at `target`, on the calling thread.
    pub fn run(self, target: impl Into<ServerTarget>) -> Completed<P> {
        self.run.run(&mut WireExchange::connecting(target.into()))
    }
}

impl<P: WireProtocol> Prepare<P> for ServerCase<P> {
    fn prepare(run: CaseRun<P>) -> Result<Self, Reason> {
        match run.case().metadata().role {
            Role::Server => Ok(Self { run }),
            Role::Client => Err(Reason::new("role")
                .with_expected("a server case")
                .with_observed("a client case")),
        }
    }
}
