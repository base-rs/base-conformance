// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::Codec;
use crate::{Case, Protocol, Role};
use std::net::SocketAddr;

/// A protocol tested at the wire, with its reference model's codec.
pub trait WireProtocol: Protocol {
    /// The reference model's encoder and decoder for one connection.
    type Codec: Codec<Self> + Send;

    /// A fresh codec for a connection to an implementation in `role`.
    fn codec(role: Role) -> Self::Codec;

    /// The URL a client under test is given for `case`, at the peer's `address`, such as Autobahn's `ws://127.0.0.1:9001/runCase?case=1&agent=base` or h2specd's `http://127.0.0.1:5000/`, with the TLS scheme when `tls` is set.
    fn client_url(address: SocketAddr, tls: bool, case: &Case<Self>) -> String;
}
