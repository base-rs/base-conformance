// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::{Codec, ServerTarget, WireProtocol, failure};
use crate::{
    Captures, Closure, Deadline, Encoder, Event, Exchange, Payload, Reason, Record, Role,
    SendError, Transcript, Transmission,
};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[cfg(feature = "tls")]
use super::TlsServer;

/// How much the peer asks the socket for in one read.
const READ_SIZE: usize = 64 * 1024;

/// How long the peer sleeps between attempts to accept the client under test.
const ACCEPT_INTERVAL: Duration = Duration::from_millis(1);

/// The exchange over a socket: the test peer's side of one connection, with the suite's codec and real time.
///
/// What the peer sends is encoded by the suite's codec and written with `TCP_NODELAY` set, each piece of a split transmission in its own write. What it reads is decoded as it arrives. Reads wait no later than each expectation's deadline, and writes give up once the protocol's timeout passes without progress.
pub(super) struct WireExchange<P: WireProtocol> {
    connector: Option<Connector>,
    stream: Option<Box<dyn Transport>>,
    codec: P::Codec,
    /// What has been read and not yet decoded, from `consumed` on.
    buffer: Vec<u8>,
    consumed: usize,
    closed: Option<Closure>,
    start: Instant,
    reports: Option<Receiver<P::Report>>,
}

/// How the exchange opens its connection, when the case connects.
enum Connector {
    Connect(ServerTarget),
    Accept {
        listener: TcpListener,
        #[cfg(feature = "tls")]
        tls: Option<TlsServer>,
        client_finished: Arc<AtomicBool>,
    },
}

impl<P: WireProtocol> WireExchange<P> {
    fn new(connector: Connector, role: Role, reports: Option<Receiver<P::Report>>) -> Self {
        Self {
            connector: Some(connector),
            stream: None,
            codec: P::codec(role),
            buffer: Vec::new(),
            consumed: 0,
            closed: None,
            start: Instant::now(),
            reports,
        }
    }

    /// The peer's side of a connection it opens to the server under test at `target`.
    pub(super) fn connecting(target: ServerTarget) -> Self {
        Self::new(Connector::Connect(target), Role::Server, None)
    }

    /// The peer's side of a connection it accepts from the client under test, giving up once the client has finished without connecting, with the client's report from `reports`.
    pub(super) fn accepting(
        listener: TcpListener,
        #[cfg(feature = "tls")] tls: Option<TlsServer>,
        client_finished: Arc<AtomicBool>,
        reports: Receiver<P::Report>,
    ) -> Self {
        let connector = Connector::Accept {
            listener,
            #[cfg(feature = "tls")]
            tls,
            client_finished,
        };
        Self::new(connector, Role::Client, Some(reports))
    }

    fn open(connector: Connector) -> Result<Box<dyn Transport>, Reason> {
        match connector {
            Connector::Connect(target) => {
                let address = target.address();
                let stream = TcpStream::connect_timeout(&address, P::TIMEOUT)
                    .and_then(|stream| configure(stream, P::TIMEOUT))
                    .map_err(failure(format!("connecting to {address}")))?;
                #[cfg(feature = "tls")]
                if let Some(tls) = target.tls {
                    return tls.connect(stream, P::TIMEOUT);
                }
                Ok(Box::new(stream))
            }
            Connector::Accept {
                listener,
                #[cfg(feature = "tls")]
                tls,
                client_finished,
            } => {
                let stream = accept(&listener, &client_finished, P::TIMEOUT)?;
                #[cfg(feature = "tls")]
                if let Some(tls) = tls {
                    return tls.accept(stream, P::TIMEOUT);
                }
                Ok(Box::new(stream))
            }
        }
    }

    /// Reads once from `stream`, waiting no later than `deadline`: whether the deadline has passed.
    fn read(&mut self, deadline: Instant, transcript: &mut Transcript<P>) -> bool {
        let Some(remaining) = deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
        else {
            return true;
        };
        let stream = self.stream.as_mut().expect("reads follow a connection");
        self.buffer.drain(..self.consumed);
        self.consumed = 0;
        let length = self.buffer.len();
        self.buffer.resize(length + READ_SIZE, 0);
        let buffer = &mut self.buffer[length..];
        let result = stream
            .tcp()
            .set_read_timeout(Some(remaining))
            .and_then(|()| stream.read(buffer));
        self.buffer
            .truncate(length + *result.as_ref().unwrap_or(&0));
        let at = Some(self.start.elapsed());
        match result {
            Ok(0) => self.closed = Some(Closure::Finished),
            Ok(_) => transcript.push(at, Record::Received(self.buffer[length..].to_vec())),
            Err(error) => match error.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted => {}
                // rustls reports a transport that closed without TLS's close_notify as an unexpected end of the stream, which the case's expectations judge.
                ErrorKind::UnexpectedEof => self.closed = Some(Closure::Finished),
                _ => {
                    transcript.push(at, Record::Note(format!("reading: {error}").into()));
                    self.closed = Some(Closure::Reset);
                }
            },
        }
        false
    }
}

impl<P: WireProtocol> Exchange<P> for WireExchange<P> {
    fn connect(&mut self, _transcript: &mut Transcript<P>) -> Result<(), Reason> {
        let connector = self
            .connector
            .take()
            .ok_or_else(|| Reason::new("the case is already connected"))?;
        self.stream = Some(Self::open(connector)?);
        Ok(())
    }

    fn send(
        &mut self,
        transmission: &Transmission<P>,
        captures: &Captures,
        transcript: &mut Transcript<P>,
    ) -> Result<(), SendError> {
        let mut bytes = Vec::new();
        for payload in &transmission.payloads {
            match payload {
                Payload::Frame(frame) => self
                    .codec
                    .encode(frame, captures, &mut bytes)
                    .map_err(SendError::Encoding)?,
                Payload::Bytes(raw) => bytes.extend_from_slice(raw),
            }
        }
        let pieces = pieces(bytes.len(), &transmission.split).map_err(SendError::Encoding)?;
        let stream = self.stream.as_mut().ok_or_else(|| {
            SendError::Transport(Reason::new("writing").with_observed("not connected"))
        })?;
        for (start, end) in pieces {
            stream
                .write_all(&bytes[start..end])
                .and_then(|()| stream.flush())
                .map_err(|error| {
                    SendError::Transport(
                        Reason::new(format!("writing {} bytes", end - start)).with_observed(error),
                    )
                })?;
            transcript.push(
                Some(self.start.elapsed()),
                Record::Sent(bytes[start..end].to_vec()),
            );
        }
        Ok(())
    }

    fn close_sending(&mut self, _transcript: &mut Transcript<P>) -> Result<(), Reason> {
        let stream = self.stream.as_mut().ok_or_else(|| {
            Reason::new("closing the sending direction").with_observed("not connected")
        })?;
        stream.close_notify();
        stream
            .tcp()
            .shutdown(Shutdown::Write)
            .map_err(failure("closing the sending direction"))
    }

    fn wait(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn deadline(&self, duration: Duration) -> Deadline {
        Deadline::at(Instant::now() + duration)
    }

    fn receive(&mut self, deadline: &Deadline, transcript: &mut Transcript<P>) -> Option<Event<P>> {
        let deadline = deadline
            .instant()
            .expect("the wire driver's deadlines have an instant");
        self.stream.as_ref()?;
        loop {
            let pending = &self.buffer[self.consumed..];
            if !pending.is_empty() {
                if let Some((observation, used)) = self.codec.decode(pending) {
                    // A codec always uses some of what it decodes; never more than it was given.
                    self.consumed += used.clamp(1, pending.len());
                    return Some(Event::Observed(observation));
                }
                if self.closed.is_some() {
                    let observation = self.codec.finish(pending);
                    self.consumed = self.buffer.len();
                    return Some(Event::Observed(observation));
                }
            }
            if let Some(closure) = self.closed {
                return Some(Event::Closed(closure));
            }
            if self.read(deadline, transcript) {
                return None;
            }
        }
    }

    fn report(&mut self, deadline: &Deadline) -> Option<P::Report> {
        let deadline = deadline
            .instant()
            .expect("the wire driver's deadlines have an instant");
        self.reports
            .as_ref()?
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
    }

    fn elapsed(&self) -> Option<Duration> {
        Some(self.start.elapsed())
    }
}

/// Splits `size` bytes at `offsets` into the ranges written separately.
fn pieces(size: usize, offsets: &[usize]) -> Result<Vec<(usize, usize)>, Reason> {
    let mut pieces = Vec::with_capacity(offsets.len() + 1);
    let mut start = 0;
    for &offset in offsets {
        if offset <= start || offset >= size {
            return Err(Reason::new("split")
                .with_expected(format!(
                    "increasing offsets within the {size} bytes encoded"
                ))
                .with_observed(format!("{offsets:?}")));
        }
        pieces.push((start, offset));
        start = offset;
    }
    pieces.push((start, size));
    Ok(pieces)
}

/// Accepts the client under test from the nonblocking `listener`, polling until the client has finished without connecting.
fn accept(
    listener: &TcpListener,
    client_finished: &AtomicBool,
    timeout: Duration,
) -> Result<TcpStream, Reason> {
    loop {
        // Read before accepting, so that a client which connected and then finished is still accepted.
        let finished = client_finished.load(Ordering::Acquire);
        match listener.accept() {
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if finished {
                    return Err(Reason::new("accepting")
                        .with_expected("a connection from the client under test")
                        .with_observed("the client finished without connecting"));
                }
                std::thread::sleep(ACCEPT_INTERVAL);
            }
            accepted => {
                return accepted
                    .and_then(|(stream, _)| {
                        stream
                            .set_nonblocking(false)
                            .and_then(|()| configure(stream, timeout))
                    })
                    .map_err(failure("accepting"));
            }
        }
    }
}

/// Sets `TCP_NODELAY`, so that each write is sent as it is made, and the write timeout.
fn configure(stream: TcpStream, timeout: Duration) -> io::Result<TcpStream> {
    stream
        .set_nodelay(true)
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map(|()| stream)
}

/// A connection's byte stream: a socket, or TLS over one.
pub(super) trait Transport: Read + Write + Send {
    /// The socket beneath, for timeouts and shutdown.
    fn tcp(&self) -> &TcpStream;

    /// Sends TLS's close_notify before the sending direction closes.
    fn close_notify(&mut self) {}
}

impl Transport for TcpStream {
    fn tcp(&self) -> &TcpStream {
        self
    }
}
