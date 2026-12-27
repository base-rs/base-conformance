// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's TLS, from its configuration and the suite's cryptographic provider: a trust root and server name for a server under test, a certificate and key for a client under test, and ALPN for both.

use super::configuration::{Configuration, Target};
use crate::network::{TlsClient, TlsServer};
use crate::{Reason, Role};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use std::path::Path;
use std::sync::Arc;

/// The TLS of a run's target, if it speaks TLS.
#[derive(Default)]
pub(super) struct Tls {
    pub(super) client: Option<TlsClient>,
    pub(super) server: Option<TlsServer>,
}

fn failure<E: std::fmt::Display>(subject: impl std::fmt::Display) -> impl FnOnce(E) -> Reason {
    let subject = subject.to_string();
    move |error| Reason::new(subject).with_observed(error)
}

fn certificates(path: &Path) -> Result<Vec<CertificateDer<'static>>, Reason> {
    CertificateDer::pem_file_iter(path)
        .and_then(|certificates| certificates.collect())
        .map_err(failure(format!("the certificates in {}", path.display())))
}

impl Tls {
    /// The target's TLS, as `configuration` gives it, with `provider`.
    pub(super) fn new(
        configuration: &Configuration,
        provider: Option<&Arc<CryptoProvider>>,
    ) -> Result<Self, Reason> {
        // An option of TLS given to a target without it, such as a server's URL whose scheme has no TLS, or given for the other role, is a mistake.
        let role = match configuration.target {
            Target::Server { .. } => Role::Server,
            Target::Client { .. } => Role::Client,
        };
        let options = [
            (
                "--server-name",
                configuration.server_name.is_some(),
                Some(Role::Server),
            ),
            (
                "--trust-root",
                configuration.trust_root.is_some(),
                Some(Role::Server),
            ),
            (
                "--certificate",
                configuration.certificate.is_some(),
                Some(Role::Client),
            ),
            ("--key", configuration.key.is_some(), Some(Role::Client)),
            ("--alpn", !configuration.alpn.is_empty(), None),
        ];
        // The role is checked first, since a target of the other role cannot use the option with TLS either.
        for (option, given, of) in options {
            if let Some(of) = of.filter(|&of| given && of != role) {
                return Err(Reason::new(format!("`{option}`"))
                    .with_expected(format!("a {of} under test, for which it is given")));
            }
            if given && !configuration.tls {
                return Err(Reason::new(format!("`{option}`")).with_expected(
                    "a target that speaks TLS: a server whose URL's scheme says it does, or a client run with `--tls`",
                ));
            }
        }
        if !configuration.tls {
            return Ok(Self::default());
        }
        let provider = provider.ok_or_else(|| {
            Reason::new("TLS").with_expected(
                "a cryptographic provider, which the suite's runner gives with `tls_provider`",
            )
        })?;
        let alpn: Vec<Vec<u8>> = configuration
            .alpn
            .iter()
            .map(|protocol| protocol.as_bytes().to_vec())
            .collect();
        match &configuration.target {
            Target::Server { url, .. } => {
                // The runner has no roots of its own to trust: a server under test is trusted as the run says.
                let path = configuration.trust_root.as_ref().ok_or_else(|| {
                    Reason::new("TLS for a server under test")
                        .with_expected("`--trust-root FILE`, the certificates to trust")
                })?;
                let mut roots = RootCertStore::empty();
                let (added, _) = roots.add_parsable_certificates(certificates(path)?);
                if added == 0 {
                    return Err(
                        Reason::new(format!("the certificates in {}", path.display()))
                            .with_expected("a certificate to trust")
                            .with_observed("none"),
                    );
                }
                // The server is verified as the URL's host, unless `--server-name` gives another name, and rustls indicates only a name, not an address, as RFC 6066 §3 says.
                let name = configuration
                    .server_name
                    .clone()
                    .unwrap_or_else(|| url.host().to_owned());
                let name = ServerName::try_from(name.clone())
                    .map_err(failure(format!("the server name `{name}`")))?;
                let mut client = ClientConfig::builder_with_provider(Arc::clone(provider))
                    .with_safe_default_protocol_versions()
                    .map_err(failure("TLS"))?
                    .with_root_certificates(roots)
                    .with_no_client_auth();
                client.alpn_protocols = alpn;
                Ok(Self {
                    client: Some(TlsClient::new(Arc::new(client), name)),
                    server: None,
                })
            }
            Target::Client { .. } => {
                let (Some(certificate), Some(key)) =
                    (&configuration.certificate, &configuration.key)
                else {
                    return Err(Reason::new("TLS for a client under test")
                        .with_expected("`--certificate FILE` and `--key FILE`"));
                };
                let chain = certificates(certificate)?;
                let key = PrivateKeyDer::from_pem_file(key)
                    .map_err(failure(format!("the key in {}", key.display())))?;
                let mut server = ServerConfig::builder_with_provider(Arc::clone(provider))
                    .with_safe_default_protocol_versions()
                    .map_err(failure("TLS"))?
                    .with_no_client_auth()
                    .with_single_cert(chain, key)
                    .map_err(failure("TLS"))?;
                server.alpn_protocols = alpn;
                Ok(Self {
                    client: None,
                    server: Some(TlsServer::new(Arc::new(server))),
                })
            }
        }
    }
}
