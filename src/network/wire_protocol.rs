// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::{Codec, Scheme, ServerUrl};
use crate::{Case, Protocol};
use std::net::SocketAddr;

/// A protocol tested at the wire, with its reference model's codec.
pub trait WireProtocol: Protocol {
    /// The reference model's encoder and decoder for one connection.
    type Codec: Codec<Self> + Send;

    /// The schemes of the URLs naming a server under test, as the protocol's specification defines them, at least one, which building a suite that runs server cases checks, such as `ws` and `wss` for WebSocket ([RFC 6455 §3](https://www.rfc-editor.org/rfc/rfc6455.html#section-3)) or `http` and `https` for HTTP ([RFC 9110 §4.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-4.2)). A server given by its address alone is named by the first that speaks TLS as the peer does with it, and the export encodes the server cases' frames for a server at `localhost` under the first.
    const SCHEMES: &'static [Scheme];

    /// A fresh codec for a connection to a server under test at `url`, made once for the connection, which sends the URL's [authority](ServerUrl::authority) and [request target](ServerUrl::request_target) wherever the protocol sends them, as a WebSocket opening handshake's `Host` field and request line do.
    fn server_codec(url: &ServerUrl) -> Self::Codec;

    /// A fresh codec for a connection from a client under test.
    fn client_codec() -> Self::Codec;

    /// The URL a client under test is given for `case`, at the peer's `address`, such as `ws://127.0.0.1:40123/cases/utf8_text`, on the case's own port, or h2specd's `http://127.0.0.1:5000/`, with the TLS scheme when `tls` is set.
    fn client_url(address: SocketAddr, tls: bool, case: &Case<Self>) -> String;
}
