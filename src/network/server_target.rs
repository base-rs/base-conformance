// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::ServerUrl;
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};

#[cfg(feature = "tls")]
use super::TlsClient;

/// A server under test: the URL naming it, if it is named by one, its addresses, which the peer tries in order, and, when it speaks TLS, how the peer reaches it.
#[derive(Clone, Debug)]
pub struct ServerTarget {
    pub(super) url: Option<ServerUrl>,
    /// Never empty.
    addresses: Vec<SocketAddr>,
    #[cfg(feature = "tls")]
    pub(super) tls: Option<TlsClient>,
}

impl ServerTarget {
    /// The server at `address`, without TLS, named by its address: the peer requests `/` with the address as the authority, under the protocol's first scheme that says whether the server speaks TLS as the target does.
    pub fn new(address: SocketAddr) -> Self {
        Self {
            url: None,
            addresses: vec![address],
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    /// The server `url` names, at every address its host resolves to: the peer connects to the first that accepts, as h2spec's dialer does.
    ///
    /// # Errors
    ///
    /// When the host resolves to no address.
    pub fn resolve(url: ServerUrl) -> io::Result<Self> {
        let addresses: Vec<SocketAddr> = (url.host(), url.port()).to_socket_addrs()?.collect();
        // A resolver reports a name it cannot resolve as an error rather than as no address, so this is not expected.
        (!addresses.is_empty())
            .then(|| Self::at(url, addresses))
            .ok_or(io::Error::new(
                io::ErrorKind::NotFound,
                "the host resolves to no address",
            ))
    }

    /// The server `url` names, at `addresses`, which the peer tries in order, as when the caller has resolved its host or started it there.
    ///
    /// # Panics
    ///
    /// When `addresses` is empty.
    pub fn at(url: ServerUrl, addresses: Vec<SocketAddr>) -> Self {
        assert!(
            !addresses.is_empty(),
            "a server target needs an address to connect to"
        );
        Self {
            url: Some(url),
            addresses,
            #[cfg(feature = "tls")]
            tls: None,
        }
    }

    /// The URL naming the server, unless it is named by its address alone.
    pub fn url(&self) -> Option<&ServerUrl> {
        self.url.as_ref()
    }

    /// The server's first address.
    pub fn address(&self) -> SocketAddr {
        self.addresses[0]
    }

    /// The server's addresses, in the order the peer tries them.
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    /// Reaches the server over TLS, as `tls` describes, as its URL's scheme must say it does.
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
