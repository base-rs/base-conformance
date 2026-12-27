// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::failure;
use super::wire_exchange::{
    ACCEPT_INTERVAL, Accepted, TURN, Transport, accept, blocked, unblocked,
};
use crate::Reason;
use crate::counted::Counted;
use std::net::{Shutdown, TcpListener};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(feature = "tls")]
use super::TlsServer;

/// How much a connection asks the socket for in one read.
const READ_SIZE: usize = 16 * 1024;

/// A connection the peer has accepted from a client under test, over TLS when the listener's run speaks it, with what has been read from it so far.
///
/// A suite that routes a long-lived client under test, accepting its connections with [`ClientRun::accept`](crate::runner::ClientRun::accept), reads the request it routes by with [`read_until`](Self::read_until), and either answers it itself, with [`write_all`](Self::write_all) and [`close`](Self::close), or runs a case on it with [`ClientRun::run`](crate::runner::ClientRun::run), which decodes what was read first. Each read and write gives a deadline for the whole call, however the client sends or takes its bytes, and closing waits on nothing. An error from either ends only the connection, as the client's mistake, so the suite logs it and accepts the next.
pub struct Connection {
    pub(super) stream: Box<dyn Transport>,
    /// What has been read, in the order it arrived.
    pub(super) read: Vec<u8>,
    /// When each read arrived, from the connection's acceptance, and how many bytes it gave.
    pub(super) arrivals: Vec<(Duration, usize)>,
    pub(super) accepted: Instant,
    /// Restarts the run's wait for its next connection when the connection is closed or dropped, or when a case takes it over, after which [`ClientRun::run`](crate::runner::ClientRun::run) restarts the wait again as it returns.
    #[expect(dead_code, reason = "kept only to restart the run's wait when dropped")]
    restart: Restart,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Connection")
            .field("read", &self.read.len())
            .field("accepted", &self.accepted)
            .finish_non_exhaustive()
    }
}

/// The time a run's wait for its next connection is counted from: the run's start, or the end of the last connection it accepted.
#[derive(Clone, Debug)]
pub(crate) struct Clock(Arc<Mutex<Instant>>);

impl Clock {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    /// Counts the wait from now.
    pub(crate) fn restart(&self) {
        *self.0.lock().expect("the clock is set without panicking") = Instant::now();
    }

    /// When the wait is counted from.
    pub(crate) fn since(&self) -> Instant {
        *self.0.lock().expect("the clock is set without panicking")
    }
}

/// Restarts a run's wait when dropped, as a connection ends or a case returns.
#[derive(Debug)]
pub(crate) struct Restart(pub(crate) Option<Clock>);

impl Drop for Restart {
    fn drop(&mut self) {
        if let Some(clock) = &self.0 {
            clock.restart();
        }
    }
}

impl Connection {
    /// Accepts the next connection on `listener`, which it sets not to block, so that it can stop waiting at `deadline`, if any, completing TLS's handshake over it with `tls`: `None` when nothing connects in time. TLS's handshake waits no longer than `timeout`, the protocol's. A connection restarts the run's wait with `restart` when it ends, and so at once when its TLS handshake fails; a listener that fails restarts nothing, and is tried again no sooner than accepting polls, so that a listener that keeps failing ends the wait at `deadline` as an idle one does.
    pub(crate) fn accept(
        listener: &TcpListener,
        #[cfg(feature = "tls")] tls: Option<&TlsServer>,
        deadline: Option<Instant>,
        timeout: Duration,
        mut restart: Restart,
    ) -> Result<Option<Self>, Reason> {
        let accepted = listener
            .set_nonblocking(true)
            .map_err(failure("listening for the client under test"))
            .and_then(|()| accept(listener, &AtomicBool::new(false), deadline, timeout));
        let stream = match accepted {
            Ok(Accepted::Stream(stream)) => stream,
            missed => {
                // Nothing connected, so nothing restarts the wait.
                restart.0 = None;
                if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    return Ok(None);
                }
                let reason = missed.err();
                std::thread::sleep(ACCEPT_INTERVAL);
                return reason.map_or(Ok(None), Err);
            }
        };
        let accepted = Instant::now();
        #[cfg(feature = "tls")]
        let stream = match tls {
            Some(tls) => tls.clone().accept(stream, timeout)?,
            None => Box::new(stream),
        };
        #[cfg(not(feature = "tls"))]
        let stream: Box<dyn Transport> = Box::new(stream);
        Ok(Some(Self {
            stream,
            read: Vec::new(),
            arrivals: Vec::new(),
            accepted,
            restart,
        }))
    }

    /// What has been read so far.
    pub fn read(&self) -> &[u8] {
        &self.read
    }

    /// Reads until `complete` holds of everything read, such as once it holds a request head's blank line, or until `deadline`, whatever arrives on the way, reading no more than `limit` bytes in all: everything read, which may run past what `complete` looks for.
    ///
    /// # Errors
    ///
    /// When the client closes the connection, or sends nothing more by `deadline`, or `limit` bytes without completing it, or reading fails.
    pub fn read_until(
        &mut self,
        mut complete: impl FnMut(&[u8]) -> bool,
        limit: usize,
        deadline: Instant,
    ) -> Result<&[u8], Reason> {
        let subject = |read: usize| {
            format!(
                "reading from the client under test, having read {}",
                Counted(read, "byte", "bytes")
            )
        };
        let mut buffer = [0; READ_SIZE];
        while !complete(&self.read) {
            if self.read.len() >= limit {
                return Err(Reason::new(subject(self.read.len()))
                    .with_expected(format!("what was awaited within {limit} bytes"))
                    .with_observed("more"));
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero());
            let Some(remaining) = remaining else {
                return Err(Reason::new(subject(self.read.len()))
                    .with_expected("what was awaited by the deadline")
                    .with_observed("nothing more"));
            };
            let size = (limit - self.read.len()).min(READ_SIZE);
            let result = self
                .stream
                .tcp()
                .set_read_timeout(Some(remaining))
                .and_then(|()| self.stream.read(&mut buffer[..size]));
            match result {
                Ok(0) => {
                    return Err(Reason::new(subject(self.read.len()))
                        .with_expected("what was awaited")
                        .with_observed("the client closed the connection"));
                }
                Ok(read) => {
                    self.arrivals.push((self.accepted.elapsed(), read));
                    self.read.extend_from_slice(&buffer[..read]);
                }
                Err(error) if blocked(&error) => {}
                Err(error) => {
                    return Err(Reason::new(subject(self.read.len())).with_observed(error));
                }
            }
        }
        Ok(&self.read)
    }

    /// Writes `bytes`, such as a reply the suite makes itself, waiting for the client under test to take them no later than `deadline`. The socket is written without waiting on it, as the wire exchange writes, and when it takes nothing the connection waits a turn before trying again, so that the deadline holds over TLS too, whose records may each take writes of their own.
    ///
    /// # Errors
    ///
    /// When the client takes them too slowly, or writing fails.
    pub fn write_all(&mut self, bytes: &[u8], deadline: Instant) -> Result<(), Reason> {
        let mut written = 0;
        let subject = || {
            Reason::new(format!(
                "writing {} to the client under test",
                Counted(bytes.len(), "byte", "bytes")
            ))
        };
        loop {
            if Instant::now() >= deadline {
                return Err(subject()
                    .with_expected("the client to take them by the deadline")
                    .with_observed(format!("{written} taken")));
            }
            let attempt = unblocked(&mut *self.stream, |stream| {
                if written < bytes.len() {
                    stream.write(&bytes[written..]).map(|size| {
                        written += size;
                        false
                    })
                } else {
                    stream.flush()
                }
            });
            match attempt {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(error) if blocked(&error) => std::thread::sleep(TURN),
                Err(error) => return Err(subject().with_observed(error)),
            }
        }
    }

    /// Closes the connection, sending TLS's close_notify first over TLS, as far as the socket takes it at once, and restarts the run's wait, as dropping the connection does.
    pub fn close(mut self) {
        self.stream.close_notify();
        let _ = unblocked(&mut *self.stream, |stream| stream.flush());
        let _ = self.stream.tcp().shutdown(Shutdown::Both);
    }
}
