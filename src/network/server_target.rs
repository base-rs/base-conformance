// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs};

#[cfg(feature = "tls")]
use super::TlsClient;

/// A server under test: its addresses, which the peer tries in order, and, when it speaks TLS, how the peer reaches it.
#[derive(Clone, Debug)]
pub struct ServerTarget {
    /// Never empty.
    addresses: Vec<SocketAddr>,
    #[cfg(feature = "tls")]
    pub(super) tls: Option<TlsClient>,
}

impl ServerTarget {
    /// The server at `address`, without TLS.
    pub fn new(address: SocketAddr) -> Self {
        Self {
            addresses: vec![address],
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    /// The server at every address `name` resolves to, such as `localhost:9001`, without TLS: the peer connects to the first that accepts, as h2spec's dialer does.
    ///
    /// # Errors
    ///
    /// When `name` resolves to no address.
    pub fn resolve(name: impl ToSocketAddrs) -> io::Result<Self> {
        let addresses: Vec<SocketAddr> = name.to_socket_addrs()?.collect();
        if addresses.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the name resolves to no address",
            ));
        }
        Ok(Self {
            addresses,
            #[cfg(feature = "tls")]
            tls: None,
        })
    }

    /// The server's first address.
    pub fn address(&self) -> SocketAddr {
        self.addresses[0]
    }

    /// The server's addresses, in the order the peer tries them.
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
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
