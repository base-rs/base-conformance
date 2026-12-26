// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The wire driver over TLS, with rustls's ring provider and a self-signed certificate for `localhost`.

use crate::protocol::{Echo, Frame, Hello};
use crate::tcp;
use base_conformance::network::{ClientCase, ServerCase, ServerTarget, TlsClient, TlsServer};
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
fn client_configuration(trusting: bool) -> Arc<ClientConfig> {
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

/// Serves every connection over TLS on loopback, each on a thread of its own.
pub fn serve_each() -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            thread::spawn(move || {
                let Ok(connection) = ServerConnection::new(server_configuration()) else {
                    return;
                };
                let mut stream = StreamOwned::new(connection, stream);
                tcp::converse(&mut stream, tcp::Behaviour::default());
                stream.conn.send_close_notify();
                let _ = stream.flush();
            });
        }
    });
    address
}
