// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// A scheme of the URLs that name a server under test, as its protocol's specification defines it, such as `ws` and `wss` in [RFC 6455 §3](https://www.rfc-editor.org/rfc/rfc6455.html#section-3), or `http` and `https` in [RFC 9110 §4.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheme {
    /// The scheme's name, in lower case, such as `wss`.
    pub name: &'static str,
    /// The port of a URL that gives none, such as 443 for `wss`.
    pub port: u16,
    /// Whether a server the scheme names speaks TLS, as one named by `wss` or `https` does.
    pub tls: bool,
}
