// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::failure;
use super::tls::handshake;
use super::wire_exchange::Transport;
use crate::Reason;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

/// How the peer reaches a server under test over TLS: the rustls configuration, with its cryptographic provider and the roots it trusts, and the name it verifies.
#[derive(Clone, Debug)]
pub struct TlsClient {
    configuration: Arc<ClientConfig>,
    name: ServerName<'static>,
}

impl TlsClient {
    /// Connects with `configuration`, verifying the server as `name`.
    pub fn new(configuration: Arc<ClientConfig>, name: ServerName<'static>) -> Self {
        Self {
            configuration,
            name,
        }
    }

    /// Completes the handshake over `stream`, which waits no longer than `timeout` for each read.
    pub(super) fn connect(
        self,
        stream: TcpStream,
        timeout: Duration,
    ) -> Result<Box<dyn Transport>, Reason> {
        ClientConnection::new(self.configuration, self.name)
            .map_err(failure("starting TLS"))
            .and_then(|connection| handshake(StreamOwned::new(connection, stream), timeout))
    }
}
