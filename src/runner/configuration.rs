// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;
use crate::network::ServerTarget;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// What the runner's `run` command runs against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// The server `--server` names as `name`, at `addresses`, with `host` its name or address without the port.
    Server {
        name: String,
        addresses: Vec<SocketAddr>,
        host: String,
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
pub(super) const USAGE: &str = "run (--server HOST:PORT | -- COMMAND...) [--feature NAME]... [--expect FILE] [--report FILE] [--junit FILE] [--transcripts DIRECTORY] [--case NAME]... [--client-time-limit SECONDS] [--client-connect-time-limit SECONDS] [--tls [--server-name NAME] [--trust-root FILE] [--certificate FILE --key FILE] [--alpn PROTOCOL]...]";
/// The `run` command's usage.
#[cfg(not(feature = "tls"))]
pub(super) const USAGE: &str = "run (--server HOST:PORT | -- COMMAND...) [--feature NAME]... [--expect FILE] [--report FILE] [--junit FILE] [--transcripts DIRECTORY] [--case NAME]... [--client-time-limit SECONDS] [--client-connect-time-limit SECONDS]";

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

/// The server `value` names, as `HOST:PORT`, resolved to its addresses.
fn server(value: &str) -> Result<Target, Reason> {
    let addresses = ServerTarget::resolve(value)
        .map_err(|error| Reason::new(format!("`--server {value}`")).with_observed(error))?
        .addresses()
        .to_vec();
    let (host, _) = value
        .rsplit_once(':')
        .expect("a name that resolves has a port");
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    Ok(Target::Server {
        name: value.to_owned(),
        addresses,
        host,
    })
}

impl Configuration {
    /// Parses the `run` command's arguments.
    pub(super) fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, Reason> {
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
                "--server" => server = Some(self::server(&value)?),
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
			(Some(server), None) => server,
			(None, Some(command)) if !command.is_empty() => Target::Client(command),
			_ => return Err(Reason::new("the target").with_expected("either `--server HOST:PORT`, a server under test, or `-- COMMAND...`, a client under test")),
		};
        Ok(configuration)
    }
}
