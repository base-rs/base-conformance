// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// How often the runner checks whether a client under test has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// What a client under test wrote to standard output, run as a command once per case with the case's URL as its last argument, as h2specd runs clients. Its exit status is not consulted, as h2specd does not consult it.
///
/// The suite's runner turns it into the client's report, such as the JSON object an HTTP client writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientOutput {
    /// The client exited, having written this.
    Finished(Vec<u8>),
    /// The client did not exit within the runner's time limit and was stopped, having written this.
    Stopped(Vec<u8>),
    /// The client could not be started, for this reason.
    Failed(String),
}

impl ClientOutput {
    /// Runs `command` with `url` appended, stopping it once `limit` has passed. A client that leaves a process of its own writing to its standard output is waited for until that process closes it.
    pub(super) fn run(command: &[String], url: &str, limit: Duration) -> Self {
        let (program, arguments) = command
            .split_first()
            .expect("a client command names a program");
        let child = Command::new(program)
            .args(arguments)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => return Self::Failed(format!("starting `{program}`: {error}")),
        };
        let mut stdout = child
            .stdout
            .take()
            .expect("the client's standard output is piped");
        let reader = thread::spawn(move || {
            let mut output = Vec::new();
            let _ = stdout.read_to_end(&mut output);
            output
        });
        let deadline = Instant::now() + limit;
        while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(POLL_INTERVAL);
        }
        let stopped = matches!(child.try_wait(), Ok(None));
        if stopped {
            let _ = child.kill();
        }
        let _ = child.wait();
        let output = reader.join().unwrap_or_default();
        if stopped {
            Self::Stopped(output)
        } else {
            Self::Finished(output)
        }
    }
}
