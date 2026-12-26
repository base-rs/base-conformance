// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// How often the runner checks whether a client under test has exited.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// How long the runner waits, once it has stopped a client, for the client's standard output to close.
const STOP_GRACE: Duration = Duration::from_millis(100);

/// The size of output the runner keeps of a client under test: a client that writes more is stopped.
const OUTPUT_LIMIT: usize = 64 * 1024 * 1024;

/// What a client under test wrote to standard output, run as a command once per case with the case's URL as its last argument, as h2specd runs clients. Its exit status is not consulted, as h2specd does not consult it.
///
/// The suite's runner turns it into the client's report, such as the JSON object an HTTP client writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientOutput {
    /// The client exited, having written this.
    Finished(Vec<u8>),
    /// The client was stopped, having written this: it had not finished within the runner's time limit after the peer finished the case, or it wrote more than the runner keeps.
    Stopped(Vec<u8>),
    /// The client could not be started, for this reason.
    Failed(String),
}

impl ClientOutput {
    /// Runs `command` with `url` appended, in a process group of its own. The client has finished once it has exited and its standard output has closed, which a process it started may hold open. It may run as long as the peer takes over the case, and for `limit` once `peer_finished`, or until it has written [`OUTPUT_LIMIT`] bytes; then it is stopped. Whether it finished or was stopped, any process left in its group is stopped too.
    pub(super) fn run(
        command: &[String],
        url: &str,
        peer_finished: &dyn Fn() -> bool,
        limit: Duration,
    ) -> Self {
        let (program, arguments) = command
            .split_first()
            .expect("a client command names a program");
        let mut builder = Command::new(program);
        builder
            .args(arguments)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut builder, 0);
        let mut child = match builder.spawn() {
            Ok(child) => child,
            Err(error) => return Self::Failed(format!("starting `{program}`: {error}")),
        };
        let mut stdout = child
            .stdout
            .take()
            .expect("the client's standard output is piped");
        // What the client writes is kept as it arrives, so that a client which is stopped still reports what it wrote.
        let output = Shared(Arc::new(Mutex::new(Vec::new())));
        let (closed, closing) = mpsc::channel();
        thread::spawn({
            let mut output = output.clone();
            move || {
                // Whether the output closed, rather than passing the limit.
                let copied = io::copy(&mut stdout, &mut output).and_then(|_| output.flush());
                let _ = closed.send(copied.is_ok());
            }
        });
        // Once the reader has finished: whether the output closed, rather than passing the limit.
        let mut closed = None;
        // Once the peer has finished: when the client is stopped, if its limit is not too long for the clock to reach.
        let mut deadline = None;
        let finished = loop {
            closed = closed.or_else(|| closing.try_recv().ok());
            match closed {
                Some(false) => break false,
                Some(true) if matches!(child.try_wait(), Ok(Some(_))) => break true,
                _ => {}
            }
            let now = Instant::now();
            match deadline {
                Some(Some(deadline)) if now >= deadline => break false,
                None if peer_finished() => deadline = Some(now.checked_add(limit)),
                _ => {}
            }
            thread::sleep(POLL_INTERVAL);
        };
        stop(&mut child);
        if closed.is_none() {
            let _ = closing.recv_timeout(STOP_GRACE);
        }
        let _ = child.wait();
        let output = std::mem::take(&mut *output.0.lock().expect("the reader does not panic"));
        if finished {
            Self::Finished(output)
        } else {
            Self::Stopped(output)
        }
    }
}

/// What a client wrote, shared between the thread that reads it and the runner, up to [`OUTPUT_LIMIT`].
#[derive(Clone)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut output = self.0.lock().expect("the reader alone writes the output");
        if output.len() + bytes.len() > OUTPUT_LIMIT {
            return Err(io::Error::other(
                "the client wrote more than the runner keeps",
            ));
        }
        output.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Stops the client and, where processes have groups, every process of its group, which it leads. The group is stopped by the shell's own `kill`, so that no `kill` program need be on the path; the runner forbids `unsafe` code, so it cannot call `killpg` itself.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("/bin/sh")
        .args(["-c", "kill -s KILL -- \"-$0\"", &child.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}
