// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::failure;
use super::tls::handshake;
use super::wire_exchange::Transport;
use crate::Reason;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

/// How the peer accepts a client under test over TLS: the rustls configuration, with its cryptographic provider and the certificate it presents.
#[derive(Clone, Debug)]
pub struct TlsServer {
    configuration: Arc<ServerConfig>,
}

impl TlsServer {
    /// Accepts with `configuration`.
    pub fn new(configuration: Arc<ServerConfig>) -> Self {
        Self { configuration }
    }

    /// Completes the handshake over `stream`, which waits no longer than `timeout` for each read.
    pub(super) fn accept(
        self,
        stream: TcpStream,
        timeout: Duration,
    ) -> Result<Box<dyn Transport>, Reason> {
        ServerConnection::new(self.configuration)
            .map_err(failure("starting TLS"))
            .and_then(|connection| handshake(StreamOwned::new(connection, stream), timeout))
    }
}
