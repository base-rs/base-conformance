// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The wire driver over TLS, with rustls's ring provider and a self-signed certificate for `localhost`.

use crate::protocol::{Echo, Frame, Hello, Pattern};
use crate::tcp;
use base_conformance::network::{
    ClientCase, ServerCase, ServerTarget, ServerUrl, TlsClient, TlsServer, WireProtocol,
};
use base_conformance::*;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection, StreamOwned,
};
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, OnceLock};
use std::thread;

pub fn certificate() -> &'static rcgen::CertifiedKey<rcgen::KeyPair> {
    static CERTIFICATE: OnceLock<rcgen::CertifiedKey<rcgen::KeyPair>> = OnceLock::new();
    CERTIFICATE
        .get_or_init(|| rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap())
}

/// The ring provider, as base-http's tests use: the peer's TLS only carries the cases over loopback, so the post-quantum key exchange ring lacks does not matter here.
#[expect(
    deprecated,
    reason = "rustls deprecates ring for lacking post-quantum key exchange, which loopback tests do not need"
)]
pub fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

pub fn server_configuration() -> Arc<ServerConfig> {
    let certificate = certificate();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certificate.signing_key.serialize_der(),
    ));
    let configuration = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate.cert.der().clone()], key)
        .unwrap();
    Arc::new(configuration)
}

/// A client configuration trusting the test certificate, or nothing.
pub fn client_configuration(trusting: bool) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    if trusting {
        roots.add(certificate().cert.der().clone()).unwrap();
    }
    let configuration = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(configuration)
}

fn localhost() -> ServerName<'static> {
    ServerName::try_from("localhost").unwrap()
}

fn target(address: SocketAddr, trusting: bool) -> ServerTarget {
    ServerTarget::new(address).tls(TlsClient::new(client_configuration(trusting), localhost()))
}

/// Serves one connection over TLS on loopback, closing with close_notify when `notifies`, or closing the socket abruptly.
fn serve(notifies: bool) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut stream = StreamOwned::new(
            ServerConnection::new(server_configuration()).unwrap(),
            stream,
        );
        tcp::converse(&mut stream, tcp::Behaviour::default());
        if notifies {
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
    });
    address
}

/// The echo suite over TLS.
mod over_tls {
    use super::*;

    fn run(case: ServerCase<Echo>) -> Completed<Echo> {
        case.run(target(serve(true), true))
    }

    crate::echo_server_tests! { run: run, features: [Upper] }
}

fn server(identifier: &'static str) -> Case<Echo> {
    Case::server(identifier).reference(Section::new("Echo", "2"), Level::Must, "x")
}

fn run(case: Case<Echo>, target: ServerTarget) -> Outcome<Echo> {
    ServerCase::prepare(CaseRun::new(case, Vec::new()))
        .unwrap()
        .run(target)
        .into_outcome()
}

#[test]
fn fails_a_server_named_by_a_scheme_without_tls_reached_with_it() {
    let target = ServerTarget::at(
        ServerUrl::parse("echo://localhost/", Echo::SCHEMES).unwrap(),
        vec![serve(true)],
    )
    .tls(TlsClient::new(client_configuration(true), localhost()));
    let outcome = run(server("unreached").steps([connect()]), target);
    let reason = outcome.verdict.reason().unwrap().to_string();
    assert!(
        reason.contains("connecting to echo://localhost/: expected no TLS, as the scheme `echo` says, observed TLS"),
        "{reason}"
    );
}

#[test]
fn closes_with_close_notify() {
    let outcome = run(
        server("notifies").steps([open(Hello::default()), close_sending(), expect_closed()]),
        target(serve(true), true),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
}

#[test]
fn treats_a_close_without_close_notify_as_the_end_of_the_stream() {
    let outcome = run(
        server("abrupt").steps([
            open(Hello::default()),
            send(Frame::Line("QUIT")),
            expect_closed(),
        ]),
        target(serve(false), true),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("observed the transport closed")
    );
    assert!(
        outcome
            .transcript
            .to_string()
            .contains("note: the transport closed without TLS's close_notify")
    );
}

#[test]
fn resets_on_what_tls_cannot_process() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut connection = ServerConnection::new(server_configuration()).unwrap();
        while connection.is_handshaking() {
            connection.complete_io(&mut stream).unwrap();
        }
        // An application data record that no key decrypts.
        let _ = stream.write_all(b"\x17\x03\x03\x00\x20abcdefghijklmnopqrstuvwxyz012345");
        thread::sleep(std::time::Duration::from_secs(1));
    });
    let outcome = run(
        server("garbled").steps([connect(), expect(Pattern::AnyLine)]),
        target(address, true),
    );
    assert_eq!(outcome.verdict.kind(), VerdictKind::Fail);
    let transcript = outcome.transcript.to_string();
    assert!(transcript.contains("note: reading: "), "{transcript}");
    assert!(
        transcript.contains("the transport was reset"),
        "{transcript}"
    );
}

/// Serves one connection over TLS, writing what TLS gives it to send one byte every `interval`: the whole handshake when `handshake`, or else a line after a prompt handshake.
fn trickle(handshake: bool, interval: std::time::Duration) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut connection = ServerConnection::new(server_configuration()).unwrap();
        if handshake {
            while !connection.wants_write() {
                connection.read_tls(&mut stream).unwrap();
                connection.process_new_packets().unwrap();
            }
        } else {
            while connection.is_handshaking() {
                connection.complete_io(&mut stream).unwrap();
            }
            connection.writer().write_all(b"WELCOME\n").unwrap();
        }
        let mut bytes = Vec::new();
        while connection.wants_write() {
            connection.write_tls(&mut bytes).unwrap();
        }
        for byte in bytes {
            if stream.write_all(&[byte]).is_err() {
                return;
            }
            thread::sleep(interval);
        }
        thread::sleep(std::time::Duration::from_secs(1));
    });
    address
}

#[test]
fn waits_for_a_trickled_record_no_longer_than_the_case_says() {
    let start = std::time::Instant::now();
    let outcome = run(
        server("trickled").steps([
            connect(),
            within(
                milliseconds(300),
                [on(Pattern::Line("WELCOME"), end(Verdict::Pass))],
            ),
        ]),
        target(trickle(false, std::time::Duration::from_millis(40)), true),
    );
    // The record takes over a second to arrive.
    assert!(start.elapsed() < std::time::Duration::from_millis(900));
    assert_eq!(
        outcome.verdict.kind(),
        VerdictKind::Fail,
        "{}",
        outcome.transcript
    );
}

#[test]
fn gives_up_on_a_trickled_handshake_by_the_timeout() {
    let start = std::time::Instant::now();
    let outcome = run(
        server("trickled").steps([connect()]),
        target(trickle(true, std::time::Duration::from_millis(20)), true),
    );
    // The handshake takes far longer than the protocol's timeout, 2 s, to arrive.
    assert!(start.elapsed() < std::time::Duration::from_secs(3));
    assert!(
        outcome
            .verdict
            .reason()
            .unwrap()
            .to_string()
            .ends_with("the TLS handshake: observed not complete within 2000 ms"),
        "{}",
        outcome.verdict.reason().unwrap()
    );
}

/// Accepts one connection and ends it once the client's hello has arrived: closing it cleanly after reading the hello, or resetting it by closing it with the hello unread.
fn hang_up_in_the_handshake(resets: bool) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        thread::sleep(std::time::Duration::from_millis(100));
        if !resets {
            stream.set_nonblocking(true).unwrap();
            while std::io::Read::read(&mut stream, &mut [0; 4096]).is_ok_and(|size| size > 0) {}
        }
    });
    address
}

#[test]
fn fails_a_handshake_the_implementation_hangs_up_on() {
    for (resets, observed) in [
        (false, "the TLS handshake: observed unexpected end of file"),
        (true, "the TLS handshake: observed Connection reset by peer"),
    ] {
        let outcome = run(
            server("hangs_up").steps([connect()]),
            target(hang_up_in_the_handshake(resets), true),
        );
        let reason = outcome.verdict.reason().unwrap().to_string();
        assert!(reason.contains(observed), "{reason}");
    }
}

#[test]
fn reads_a_close_notify_that_arrives_with_the_last_line() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut connection = ServerConnection::new(server_configuration()).unwrap();
        while connection.is_handshaking() {
            connection.complete_io(&mut stream).unwrap();
        }
        // The line and close_notify go out in one write, so that the peer decrypts both in one read.
        connection.writer().write_all(b"WELCOME\n").unwrap();
        connection.send_close_notify();
        let mut bytes = Vec::new();
        while connection.wants_write() {
            connection.write_tls(&mut bytes).unwrap();
        }
        stream.write_all(&bytes).unwrap();
        thread::sleep(std::time::Duration::from_secs(1));
    });
    let outcome = run(
        server("notifies").steps([connect(), expect(Pattern::Line("WELCOME")), expect_closed()]),
        target(address, true),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
}

#[test]
fn reads_without_waiting_on_what_tls_could_not_write() {
    // The implementation reads nothing after its handshake and answers once the peer has given up writing to it; the peer reads the answer when it arrives, without first waiting to write what TLS still holds.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut connection = ServerConnection::new(server_configuration()).unwrap();
        while connection.is_handshaking() {
            connection.complete_io(&mut stream).unwrap();
        }
        thread::sleep(std::time::Duration::from_millis(2600));
        connection.writer().write_all(b"WELCOME\n").unwrap();
        connection.complete_io(&mut stream).unwrap();
        thread::sleep(std::time::Duration::from_secs(4));
    });
    let line: &'static str = Box::leak("x".repeat(1023).into_boxed_str());
    let transmission = (0..16 * 1024).fold(Transmission::new(), |transmission, _| {
        transmission.frame(Frame::Line(line))
    });
    let outcome = run(
        server("unread").steps([
            connect(),
            transmit(transmission),
            within(
                milliseconds(5000),
                [on(Pattern::Line("WELCOME"), end(Verdict::Pass))],
            ),
        ]),
        target(address, true),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
    let arrived = outcome
        .transcript
        .entries()
        .iter()
        .find_map(|entry| match entry.record {
            Record::Received(_) => entry.at,
            _ => None,
        })
        .unwrap();
    assert!(
        arrived < std::time::Duration::from_millis(3400),
        "{}",
        outcome.transcript
    );
}

#[test]
fn reads_while_it_writes_over_tls() {
    let outcome = run(
        crate::wire::echoes_a_large_transmission(),
        target(serve(true), true),
    );
    assert_eq!(outcome.verdict, Verdict::Pass, "{:?}", outcome.verdict);
    assert_eq!(
        crate::wire::sizes(&outcome.transcript),
        (6 + 16 * 1024 * 1024, 8 + 16 * 1024 * 1024)
    );
}

#[test]
fn fails_when_the_handshake_fails() {
    let outcome = run(
        server("untrusted").steps([connect()]),
        target(serve(true), false),
    );
    let reason = outcome.verdict.reason().unwrap().to_string();
    assert!(reason.contains("the TLS handshake: observed "), "{reason}");
}

#[test]
fn runs_a_client_case_over_tls() {
    let case: ClientCase<Echo> =
        Prepare::prepare(CaseRun::new(super::wire::pings(), Vec::new())).unwrap();
    let case = case.tls(TlsServer::new(server_configuration()));
    assert!(case.url().starts_with("echos://127.0.0.1:"));
    let outcome = case
        .run(|url| {
            let address = url
                .strip_prefix("echos://")
                .and_then(|rest| rest.split('/').next())
                .unwrap();
            let connection =
                ClientConnection::new(client_configuration(true), localhost()).unwrap();
            let mut stream = StreamOwned::new(connection, TcpStream::connect(address).unwrap());
            tcp::ping(&mut stream)
        })
        .into_outcome();
    assert_eq!(outcome.verdict, Verdict::Pass, "{}", outcome.transcript);
}

/// Serves every connection over TLS on loopback, each on a thread of its own, sending the server name each client indicated, if any, once it has sent its hello.
#[cfg(feature = "runner")]
pub fn serve_each() -> (SocketAddr, std::sync::mpsc::Receiver<Option<String>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (indicated, names) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let indicated = indicated.clone();
            thread::spawn(move || {
                let Ok(connection) = ServerConnection::new(server_configuration()) else {
                    return;
                };
                let mut stream = StreamOwned::new(connection, stream);
                let handshake = stream.conn.complete_io(&mut stream.sock);
                let _ = indicated.send(stream.conn.server_name().map(str::to_owned));
                if handshake.is_err() {
                    return;
                }
                tcp::converse(&mut stream, tcp::Behaviour::default());
                stream.conn.send_close_notify();
                let _ = stream.flush();
            });
        }
    });
    (address, names)
}
