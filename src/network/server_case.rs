// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::{ServerTarget, WireExchange, WireProtocol};
use crate::{Case, CaseRun, Completed, Prepare, Protocol, Reason, Role};

/// A server case, handed to the implementation's runner function, which starts a fresh server for it and runs it against the server's address, or a [`ServerTarget`] naming it by its URL.
///
/// ```text
/// fn run_server(case: ServerCase<WebSocket>) -> Completed<WebSocket> {
///     let server = start_server_on_loopback();
///     case.run(server.address())
/// }
///
/// fn run_chat_server(case: ServerCase<WebSocket>) -> Completed<WebSocket> {
///     let server = start_server_on_loopback();
///     let url = ServerUrl::parse("ws://localhost/chat", WebSocket::SCHEMES).unwrap();
///     case.run(ServerTarget::at(url, vec![server.address()]))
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

    /// Runs the case against the server at `target`, on the calling thread, with the suite's codec for the target's URL. A server given by its address alone is named by the address under the protocol's first scheme that speaks TLS as the target does, and requested at `/`.
    ///
    /// The case fails when the target's TLS is not what its URL's scheme says.
    ///
    /// # Panics
    ///
    /// When the server is given by its address alone and the protocol has no such scheme.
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
