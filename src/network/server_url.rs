// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::Scheme;
use crate::Reason;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// The URL naming a server under test: its scheme, which says whether the server speaks TLS, its authority, as the peer sends it in a request's `Host` field or `:authority`, and its request target, the path and query the peer requests.
///
/// It is read as [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986.html) defines a URI with an authority, `SCHEME://HOST[:PORT][PATH][?QUERY]`, of one of the protocol's [schemes](super::WireProtocol::SCHEMES), whose name is matched without regard to case. What no server is sent is refused: userinfo, which [RFC 9110 §4.2.4](https://www.rfc-editor.org/rfc/rfc9110.html#section-4.2.4) forbids an `http` or `https` URI to carry and [RFC 6455 §3](https://www.rfc-editor.org/rfc/rfc6455.html#section-3) does not give a WebSocket URI, and a fragment, which RFC 6455 §3 forbids and no request carries. So is an IPv6 address with a zone identifier ([RFC 6874](https://www.rfc-editor.org/rfc/rfc6874.html)), which names an interface of the peer's own host, and a host that would be misread: one percent-encoded, which the peer would have to decode to resolve, and one ending in a number that is not an IPv4 address in dotted-decimal form, which a resolver may take for one in another form ([RFC 3986 §7.4](https://www.rfc-editor.org/rfc/rfc3986.html#section-7.4)).
///
/// The authority is the host as written, with an IPv6 address in its brackets, and the port only when it is not the scheme's default. The request target is the path and query as written, the path `/` when the URL gives none, as both RFCs say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerUrl {
    scheme: Scheme,
    /// The host's name or address, without brackets.
    host: String,
    port: u16,
    authority: String,
    request_target: String,
}

/// Whether `character` is unreserved or a sub-delimiter, the characters RFC 3986 allows in a host's name, and in a path with those of [`path`].
fn plain(character: char) -> bool {
    character.is_ascii_alphanumeric() || "-._~!$&'()*+,;=".contains(character)
}

/// Whether `character` may appear in a path and query, with [`plain`]'s, as RFC 3986 §3.3 and §3.4 allow.
fn path(character: char) -> bool {
    plain(character) || ":@/?".contains(character)
}

/// `text` in backticks, as a reason shows what was given, with every character that Rust's `char::escape_debug` escapes so escaped, among them control, invisible, bidirectional and combining characters, so that none can break or reorder the reason, but for the quotes and backslash, which are written as typed.
fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('`');
    for character in text.chars() {
        if matches!(character, '\'' | '"' | '\\') {
            quoted.push(character);
        } else {
            quoted.extend(character.escape_debug());
        }
    }
    quoted.push('`');
    quoted
}

/// The names of `schemes`, such as "`ws` or `wss`".
fn names(schemes: &[Scheme]) -> String {
    let names: Vec<String> = schemes
        .iter()
        .map(|scheme| format!("`{}`", scheme.name))
        .collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

impl ServerUrl {
    /// Reads `text` as the URL of a server under test, whose scheme is one of `schemes`.
    ///
    /// # Errors
    ///
    /// When `text` is not such a URL, saying what it lacks or holds that it should not.
    pub fn parse(text: &str, schemes: &[Scheme]) -> Result<Self, Reason> {
        let refused = |expected: &str, observed: &str| {
            Reason::new(format!("the URL {}", quoted(text)))
                .with_expected(expected)
                .with_observed(observed)
        };
        let Some((name, rest)) = text.split_once("://") else {
            return Err(refused(
                &format!(
                    "`SCHEME://HOST[:PORT][PATH][?QUERY]`, of the scheme {}",
                    names(schemes)
                ),
                "no `://`",
            ));
        };
        let scheme = *schemes
            .iter()
            .find(|scheme| scheme.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| refused(&format!("the scheme {}", names(schemes)), &quoted(name)))?;
        if let Some((_, fragment)) = rest.split_once('#') {
            return Err(refused(
                "no fragment, which no server is sent",
                &quoted(&format!("#{fragment}")),
            ));
        }
        let (authority, target) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        if let Some((userinfo, _)) = authority.rsplit_once('@') {
            return Err(refused(
                "no userinfo, which no server is sent",
                &quoted(&format!("{userinfo}@")),
            ));
        }
        let (written, host, port) = match authority.strip_prefix('[') {
            Some(literal) => {
                let (address, after) = literal
                    .split_once(']')
                    .ok_or_else(|| refused("`]` closing the IPv6 address", "none"))?;
                address.parse::<Ipv6Addr>().map_err(|_| {
                    refused("an IPv6 address within the brackets", &quoted(address))
                })?;
                let port = match after {
                    "" => None,
                    _ => Some(after.strip_prefix(':').ok_or_else(|| {
                        refused("`:` and the port after the brackets", &quoted(after))
                    })?),
                };
                (&authority[..address.len() + 2], address, port)
            }
            None => {
                let (host, port) = match authority.split_once(':') {
                    Some((host, port)) => (host, Some(port)),
                    None => (authority, None),
                };
                if host.is_empty() {
                    return Err(refused("a host", "none"));
                }
                if let Some(character) = host.chars().find(|&character| !plain(character)) {
                    return Err(match character {
                        '%' => refused(
                            "a host without percent-encoding, which the peer does not decode",
                            "`%`",
                        ),
                        _ => refused(
                            "a host of the characters RFC 3986 allows in one",
                            &quoted(character.encode_utf8(&mut [0; 4])),
                        ),
                    });
                }
                let last = host
                    .strip_suffix('.')
                    .unwrap_or(host)
                    .rsplit('.')
                    .next()
                    .unwrap_or_default();
                let numeric = !last.is_empty()
                    && (last.bytes().all(|byte| byte.is_ascii_digit())
                        || last.get(..2).is_some_and(|prefix| {
                            prefix.eq_ignore_ascii_case("0x")
                                && last[2..].bytes().all(|byte| byte.is_ascii_hexdigit())
                        }));
                if numeric && host.parse::<Ipv4Addr>().is_err() {
                    return Err(refused(
                        "an IPv4 address in dotted-decimal form, as a host ending in a number is taken for an address",
                        &quoted(host),
                    ));
                }
                (host, host, port)
            }
        };
        let port = match port {
            None | Some("") => scheme.port,
            Some(digits) => digits
                .parse::<u16>()
                .ok()
                .filter(|&port| port > 0 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .ok_or_else(|| refused("a port from 1 to 65535", &quoted(digits)))?,
        };
        let mut characters = target.chars();
        while let Some(character) = characters.next() {
            let encoded = character == '%'
                && characters
                    .next()
                    .zip(characters.next())
                    .is_some_and(|(high, low)| high.is_ascii_hexdigit() && low.is_ascii_hexdigit());
            if !encoded && !path(character) {
                return Err(refused(
                    "a path and query of the characters RFC 3986 allows in them, with any other percent-encoded",
                    &quoted(character.encode_utf8(&mut [0; 4])),
                ));
            }
        }
        Ok(Self::new(scheme, written, host, port, target))
    }

    /// The URL of a server named by its `address` alone, requesting `/`, under the first of `schemes` whose TLS is `tls`, the peer's with the server, or else the first, whose TLS, not being the peer's, then fails the case on connecting.
    pub(super) fn of_address(address: SocketAddr, tls: bool, schemes: &[Scheme]) -> Self {
        let scheme = schemes
            .iter()
            .find(|scheme| scheme.tls == tls)
            .unwrap_or(&schemes[0]);
        Self::at(address, *scheme)
    }

    /// The URL of the server at `address`, with `scheme`, requesting `/`.
    fn at(address: SocketAddr, scheme: Scheme) -> Self {
        let host = address.ip().to_string();
        let written = match address.ip() {
            IpAddr::V4(_) => host.clone(),
            IpAddr::V6(_) => format!("[{host}]"),
        };
        Self::new(scheme, &written, &host, address.port(), "")
    }

    fn new(scheme: Scheme, written: &str, host: &str, port: u16, target: &str) -> Self {
        let authority = if port == scheme.port {
            written.to_owned()
        } else {
            format!("{written}:{port}")
        };
        let request_target = if target.starts_with('/') {
            target.to_owned()
        } else {
            format!("/{target}")
        };
        Self {
            scheme,
            host: host.to_owned(),
            port,
            authority,
            request_target,
        }
    }

    /// The scheme, which says whether the server speaks TLS.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// The host's name or address, without brackets, which the peer resolves and, when it is a name, gives in TLS's server name indication.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port, the scheme's default when the URL gives none.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The authority, as a request's `Host` field or `:authority` gives it, such as `localhost:9001`, `[::1]:9001` or `example.com` for the scheme's default port.
    pub fn authority(&self) -> &str {
        &self.authority
    }

    /// The request target, the path and query, such as `/chat?room=1`, `/` when the URL gives no path.
    pub fn request_target(&self) -> &str {
        &self.request_target
    }
}

/// The URL as the peer reads it, such as `ws://localhost:9001/chat`: its scheme in lower case, its authority and its request target.
impl fmt::Display for ServerUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}://{}{}",
            self.scheme.name, self.authority, self.request_target
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Scheme, ServerUrl};
    use std::net::SocketAddr;

    const SCHEMES: &[Scheme] = &[
        Scheme {
            name: "ws",
            port: 80,
            tls: false,
        },
        Scheme {
            name: "wss",
            port: 443,
            tls: true,
        },
    ];

    fn parse(text: &str) -> ServerUrl {
        ServerUrl::parse(text, SCHEMES).unwrap()
    }

    fn refusal(text: &str) -> String {
        let reason = ServerUrl::parse(text, SCHEMES).unwrap_err().to_string();
        let prefix = format!("the URL {}: expected ", super::quoted(text));
        assert!(reason.starts_with(&prefix), "{reason}");
        reason[prefix.len()..].to_owned()
    }

    #[test]
    fn reads_the_scheme_authority_and_request_target() {
        let url = parse("WSS://Example.com:9001/chat?room=1&x=%2F");
        assert_eq!(url.scheme(), SCHEMES[1]);
        assert_eq!(url.host(), "Example.com");
        assert_eq!(url.port(), 9001);
        assert_eq!(url.authority(), "Example.com:9001");
        assert_eq!(url.request_target(), "/chat?room=1&x=%2F");
        assert_eq!(url.to_string(), "wss://Example.com:9001/chat?room=1&x=%2F");
        // The default port is left out of the authority, and the path is `/` when none is given.
        for text in [
            "ws://localhost",
            "ws://localhost:80",
            "ws://localhost:/",
            "ws://localhost:080",
        ] {
            let url = parse(text);
            assert_eq!((url.authority(), url.port()), ("localhost", 80), "{text}");
            assert_eq!(url.request_target(), "/");
        }
        assert_eq!(parse("ws://localhost?a=b/?c").request_target(), "/?a=b/?c");
        assert_eq!(parse("ws://localhost:443/").authority(), "localhost:443");
        assert_eq!(parse("wss://localhost:443/").authority(), "localhost");
        // Addresses are hosts without brackets, and IPv6 ones are written in them.
        let url = parse("ws://[::1]:9001/");
        assert_eq!((url.host(), url.authority()), ("::1", "[::1]:9001"));
        assert_eq!(
            parse("ws://[::ffff:1.2.3.4]").authority(),
            "[::ffff:1.2.3.4]"
        );
        let url = parse("ws://127.0.0.1:9001");
        assert_eq!(
            (url.host(), url.authority()),
            ("127.0.0.1", "127.0.0.1:9001")
        );
        assert_eq!(parse("ws://localhost./").host(), "localhost.");
        // A last label is a number only in decimal, or in hexadecimal after `0x`.
        assert_eq!(parse("ws://foo.0xg/").host(), "foo.0xg");
        assert_eq!(
            parse("ws://a.b-c_d~e!$&'()*+,;=/:@-._~").host(),
            "a.b-c_d~e!$&'()*+,;="
        );
    }

    #[test]
    fn names_a_server_at_an_address() {
        let address: SocketAddr = "127.0.0.1:80".parse().unwrap();
        assert_eq!(
            ServerUrl::at(address, SCHEMES[0]).to_string(),
            "ws://127.0.0.1/"
        );
        let address: SocketAddr = "[::1]:9001".parse().unwrap();
        let url = ServerUrl::at(address, SCHEMES[1]);
        assert_eq!(url.to_string(), "wss://[::1]:9001/");
        assert_eq!(url.host(), "::1");
        // The scheme is the first that speaks TLS as the peer does, or else the first.
        let address: SocketAddr = "127.0.0.1:9001".parse().unwrap();
        let of = |tls, schemes| ServerUrl::of_address(address, tls, schemes).scheme().name;
        assert_eq!((of(false, SCHEMES), of(true, SCHEMES)), ("ws", "wss"));
        assert_eq!(of(false, &SCHEMES[1..]), "wss");
    }

    #[test]
    fn refuses_what_is_not_a_server_url() {
        assert_eq!(
            refusal("127.0.0.1:9001"),
            "`SCHEME://HOST[:PORT][PATH][?QUERY]`, of the scheme `ws` or `wss`, observed no `://`"
        );
        assert_eq!(
            refusal("http://localhost/"),
            "the scheme `ws` or `wss`, observed `http`"
        );
        assert_eq!(
            refusal("ws://localhost/#top"),
            "no fragment, which no server is sent, observed `#top`"
        );
        assert_eq!(
            refusal("ws://user:secret@localhost/"),
            "no userinfo, which no server is sent, observed `user:secret@`"
        );
        assert_eq!(
            refusal("ws://[::1/"),
            "`]` closing the IPv6 address, observed none"
        );
        assert_eq!(
            refusal("ws://[v1.x]/"),
            "an IPv6 address within the brackets, observed `v1.x`"
        );
        assert_eq!(
            refusal("ws://[::1]9001/"),
            "`:` and the port after the brackets, observed `9001`"
        );
        assert_eq!(refusal("ws:///chat"), "a host, observed none");
        assert_eq!(
            refusal("ws://[fe80::1%25eth0]/"),
            "an IPv6 address within the brackets, observed `fe80::1%25eth0`"
        );
        assert_eq!(
            ServerUrl::parse("ws://a\tb/", SCHEMES)
                .unwrap_err()
                .to_string(),
            "the URL `ws://a\\tb/`: expected a host of the characters RFC 3986 allows in one, observed `\\t`"
        );
        assert_eq!(refusal("ws://:9001/"), "a host, observed none");
        // What Rust escapes, but for the quotes and backslash, is escaped, in what was given and in what is observed, so a reason shows a valid URL as it was typed.
        assert_eq!(
            ServerUrl::parse("ws://h:\r\n/?a='b'#f", SCHEMES)
                .unwrap_err()
                .to_string(),
            "the URL `ws://h:\\r\\n/?a='b'#f`: expected no fragment, which no server is sent, observed `#f`"
        );
        assert_eq!(
            refusal("ws://h:\r\n/"),
            "a port from 1 to 65535, observed `\\r\\n`"
        );
        assert_eq!(
            refusal("ws://ex%61mple.com/"),
            "a host without percent-encoding, which the peer does not decode, observed `%`"
        );
        assert_eq!(
            refusal("ws://exa mple.com/"),
            "a host of the characters RFC 3986 allows in one, observed ` `"
        );
        for host in [
            "1.2.3",
            "0x7f.0.0.1",
            "127.0.0.01",
            "example.0x1",
            "127.0.0.1.",
            "999.0.0.1",
        ] {
            assert_eq!(
                refusal(&format!("ws://{host}/")),
                format!(
                    "an IPv4 address in dotted-decimal form, as a host ending in a number is taken for an address, observed `{host}`"
                )
            );
        }
        for port in ["0", "65536", "+80", "http", "1:2"] {
            assert_eq!(
                refusal(&format!("ws://localhost:{port}/")),
                format!("a port from 1 to 65535, observed `{port}`")
            );
        }
        // What is refused is written as typed, but for control, invisible and bidirectional characters.
        for (given, observed) in [
            (" ", " "),
            ("\"", "\""),
            ("<", "<"),
            ("\\", "\\"),
            ("{", "{"),
            ("é", "é"),
            ("%", "%"),
            ("%4", "%"),
            ("%zz", "%"),
            ("\r\nX: y", "\\r"),
            ("\u{202e}", "\\u{202e}"),
            ("\u{200b}", "\\u{200b}"),
        ] {
            assert_eq!(
                refusal(&format!("ws://localhost/a{given}")),
                format!(
                    "a path and query of the characters RFC 3986 allows in them, with any other percent-encoded, observed `{observed}`"
                )
            );
        }
        assert_eq!(
            ServerUrl::parse("x://localhost/", &SCHEMES[..1])
                .unwrap_err()
                .to_string(),
            "the URL `x://localhost/`: expected the scheme `ws`, observed `x`"
        );
        let three = [SCHEMES[0], SCHEMES[1], SCHEMES[0]];
        assert!(
            ServerUrl::parse("x://localhost/", &three)
                .unwrap_err()
                .to_string()
                .contains("the scheme `ws`, `wss` or `ws`")
        );
    }
}
