// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;
use crate::network::{Scheme, ServerTarget, ServerUrl};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// What the runner's `run` command runs against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// The server `--server` names by its `url`, at the `addresses` its host resolves to.
    Server {
        url: ServerUrl,
        addresses: Vec<SocketAddr>,
    },
    /// The client this command starts, once per case, with the case's URL appended.
    Client(Vec<String>),
}

/// The `run` command's configuration, from its arguments.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Configuration {
    pub(super) target: Target,
    pub(super) features: Vec<String>,
    pub(super) expectations: Option<PathBuf>,
    pub(super) report: PathBuf,
    pub(super) junit: Option<PathBuf>,
    pub(super) transcripts: Option<PathBuf>,
    /// The cases named by `--case`; when there are any, only they run, and the report is partial.
    pub(super) cases: Vec<String>,
    /// How long a client under test may run once the peer has finished its case, by `--client-time-limit`; the protocol's timeout by default.
    pub(super) client_time_limit: Option<Duration>,
    /// How long the peer waits for a client under test to connect, by `--client-connect-time-limit`; 10 s by default.
    pub(super) client_connect_time_limit: Option<Duration>,
    /// Whether the target speaks TLS: a server as its URL's scheme says, and a client as `--tls` does.
    pub(super) tls: bool,
    #[cfg(feature = "tls")]
    pub(super) server_name: Option<String>,
    #[cfg(feature = "tls")]
    pub(super) trust_root: Option<PathBuf>,
    #[cfg(feature = "tls")]
    pub(super) certificate: Option<PathBuf>,
    #[cfg(feature = "tls")]
    pub(super) key: Option<PathBuf>,
    #[cfg(feature = "tls")]
    pub(super) alpn: Vec<String>,
}

/// The `run` command's usage.
#[cfg(feature = "tls")]
pub(super) const USAGE: &str = "run (--server URL [--server-name NAME] [--trust-root FILE] | [--tls --certificate FILE --key FILE] -- COMMAND...) [--feature NAME]... [--expect FILE] [--report FILE] [--junit FILE] [--transcripts DIRECTORY] [--case NAME]... [--client-time-limit SECONDS] [--client-connect-time-limit SECONDS] [--alpn PROTOCOL]...";
/// The `run` command's usage.
#[cfg(not(feature = "tls"))]
pub(super) const USAGE: &str = "run (--server URL | -- COMMAND...) [--feature NAME]... [--expect FILE] [--report FILE] [--junit FILE] [--transcripts DIRECTORY] [--case NAME]... [--client-time-limit SECONDS] [--client-connect-time-limit SECONDS]";

/// The options that may be given more than once, each time adding a value.
const REPEATED: [&str; 3] = ["--feature", "--case", "--alpn"];

/// The duration `value` gives `option`, in seconds.
fn seconds(option: &str, value: &str) -> Result<Duration, Reason> {
    value
        .parse::<f64>()
        .ok()
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| {
            Reason::new(format!("`{option} {value}`")).with_expected("a number of seconds")
        })
}

/// The server whose URL `value` is, of one of `schemes`, with the addresses its host resolves to.
fn server(value: &str, schemes: &[Scheme]) -> Result<Target, Reason> {
    let url = ServerUrl::parse(value, schemes)?;
    let addresses = ServerTarget::resolve(url.clone())
        .map_err(|error| {
            Reason::new(format!("resolving the host `{}`", url.host())).with_observed(error)
        })?
        .addresses()
        .to_vec();
    Ok(Target::Server { url, addresses })
}

impl Configuration {
    /// Parses the `run` command's arguments, for a protocol whose servers are named by URLs of `schemes`.
    pub(super) fn parse(
        arguments: impl IntoIterator<Item = String>,
        schemes: &[Scheme],
    ) -> Result<Self, Reason> {
        let mut arguments = arguments.into_iter();
        let mut options = Vec::new();
        let mut command = None;
        let mut tls = false;
        while let Some(argument) = arguments.next() {
            if argument == "--" {
                command = Some(arguments.by_ref().collect::<Vec<_>>());
            } else if argument == "--tls" {
                tls = true;
            } else if argument.starts_with("--") {
                let (name, value) = match argument.split_once('=') {
                    Some((name, value)) => (name.to_owned(), value.to_owned()),
                    None => {
                        let value = arguments
                            .next()
                            .ok_or_else(|| Reason::new(format!("`{argument}` needs a value")))?;
                        (argument, value)
                    }
                };
                let given = |(earlier, earlier_value): &(String, String)| {
                    *earlier == name
                        && (!REPEATED.contains(&name.as_str()) || *earlier_value == value)
                };
                if options.iter().any(given) {
                    return Err(Reason::new(format!("`{name}` is given more than once"))
                        .with_observed(value));
                }
                options.push((name, value));
            } else {
                return Err(
                    Reason::new(format!("unexpected argument `{argument}`")).with_expected(USAGE)
                );
            }
        }
        let mut server = None;
        let mut configuration = Self {
            target: Target::Client(Vec::new()),
            features: Vec::new(),
            expectations: None,
            report: PathBuf::from("conformance.jsonl"),
            junit: None,
            transcripts: None,
            cases: Vec::new(),
            client_time_limit: None,
            client_connect_time_limit: None,
            tls,
            #[cfg(feature = "tls")]
            server_name: None,
            #[cfg(feature = "tls")]
            trust_root: None,
            #[cfg(feature = "tls")]
            certificate: None,
            #[cfg(feature = "tls")]
            key: None,
            #[cfg(feature = "tls")]
            alpn: Vec::new(),
        };
        for (name, value) in options {
            match name.as_str() {
                "--server" => server = Some(self::server(&value, schemes)?),
                "--feature" => configuration.features.push(value),
                "--expect" => configuration.expectations = Some(value.into()),
                "--report" => configuration.report = value.into(),
                "--junit" => configuration.junit = Some(value.into()),
                "--transcripts" => configuration.transcripts = Some(value.into()),
                "--case" => configuration.cases.push(value),
                "--client-time-limit" => {
                    configuration.client_time_limit = Some(seconds(&name, &value)?);
                }
                "--client-connect-time-limit" => {
                    configuration.client_connect_time_limit = Some(seconds(&name, &value)?);
                }
                #[cfg(feature = "tls")]
                "--server-name" => configuration.server_name = Some(value),
                #[cfg(feature = "tls")]
                "--trust-root" => configuration.trust_root = Some(value.into()),
                #[cfg(feature = "tls")]
                "--certificate" => configuration.certificate = Some(value.into()),
                #[cfg(feature = "tls")]
                "--key" => configuration.key = Some(value.into()),
                #[cfg(feature = "tls")]
                "--alpn" => configuration.alpn.push(value),
                _ => {
                    return Err(
                        Reason::new(format!("unknown option `{name}`")).with_expected(USAGE)
                    );
                }
            }
        }
        configuration.target = match (server, command) {
            (Some(_), None) if tls => {
                return Err(Reason::new("`--tls` with `--server`").with_expected(
                    "the server's URL alone, whose scheme says whether it speaks TLS",
                ));
            }
            (Some(server), None) => server,
            (None, Some(command)) if !command.is_empty() => Target::Client(command),
            _ => {
                return Err(Reason::new("the target").with_expected(
                    "either `--server URL`, a server under test, or `-- COMMAND...`, a client under test",
                ));
            }
        };
        if let Target::Server { url, .. } = &configuration.target {
            configuration.tls = url.scheme().tls;
        }
        Ok(configuration)
    }
}
