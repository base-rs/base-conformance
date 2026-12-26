// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::net::SocketAddr;

#[cfg(feature = "tls")]
use super::TlsClient;

/// A server under test: its address and, when it speaks TLS, how the peer reaches it.
#[derive(Clone, Debug)]
pub struct ServerTarget {
    address: SocketAddr,
    #[cfg(feature = "tls")]
    pub(super) tls: Option<TlsClient>,
}

impl ServerTarget {
    /// The server at `address`, without TLS.
    pub fn new(address: SocketAddr) -> Self {
        Self {
            address,
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    /// The server's address.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Reaches the server over TLS, as `tls` describes.
    #[cfg(feature = "tls")]
    pub fn tls(mut self, tls: TlsClient) -> Self {
        self.tls = Some(tls);
        self
    }
}

impl From<SocketAddr> for ServerTarget {
    fn from(address: SocketAddr) -> Self {
        Self::new(address)
    }
}
