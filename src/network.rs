// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The test peer's wire driver, for suites tested at the wire: `std::net` sockets on the peer's own thread, with real time, which read with timeouts and write without blocking, reading what the implementation sends whenever the socket takes no more, and TLS behind the `tls` feature, driving rustls's connection directly.
//!
//! A server under test is given as a [`ServerTarget`]: the [`ServerUrl`] naming it, of one of its protocol's [schemes](WireProtocol::SCHEMES), with the addresses its host resolves to, or its address alone. The implementation's runner function receives a [`ServerCase`], starts the real server for it, and runs the case against the server's target. The suite's codec for the connection is given the URL, so that it sends the URL's authority and request target where its protocol sends them, as a WebSocket opening handshake's `Host` field and request line do. A client under test is reached as upstream reaches one: the runner function receives a [`ClientCase`], bound to its own port, and runs the case with a closure that runs the real client against the case's [`url`](ClientCase::url), returning what the client reports. The peer needs no scheduler: the implementation runs on whatever runtime its runner starts.

mod client_case;
mod codec;
#[cfg(feature = "runner")]
mod connection;
mod pieces;
mod scheme;
mod server_case;
mod server_target;
mod server_url;
#[cfg(feature = "tls")]
mod tls;
#[cfg(feature = "tls")]
mod tls_client;
#[cfg(feature = "tls")]
mod tls_server;
mod wire_exchange;
mod wire_protocol;

use crate::Reason;

pub use client_case::ClientCase;
#[cfg(feature = "runner")]
pub(crate) use client_case::{CONNECT_TIME_LIMIT, outcome_on};
pub use codec::Codec;
#[cfg(feature = "runner")]
pub use connection::Connection;
#[cfg(feature = "runner")]
pub(crate) use connection::{Clock, Restart};
pub use scheme::Scheme;
pub use server_case::ServerCase;
pub use server_target::ServerTarget;
pub use server_url::ServerUrl;
#[cfg(feature = "tls")]
pub use tls_client::TlsClient;
#[cfg(feature = "tls")]
pub use tls_server::TlsServer;
use wire_exchange::WireExchange;
pub use wire_protocol::WireProtocol;

/// Maps an error to a reason about `subject`, observing the error.
fn failure<E: std::fmt::Display>(
    subject: impl Into<std::borrow::Cow<'static, str>>,
) -> impl FnOnce(E) -> Reason {
    let subject = subject.into();
    move |error| Reason::new(subject).with_observed(error)
}
