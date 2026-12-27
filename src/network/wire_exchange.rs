// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

#[cfg(feature = "runner")]
use super::Connection;
use super::pieces::Pieces;
use super::{Codec, ServerTarget, ServerUrl, WireProtocol, failure};
use crate::counted::Counted;
use crate::{
    Captures, Closure, Deadline, Encoder, Event, Exchange, Payload, Reason, Record, SendError,
    Transcript, Transmission,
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

/// The size of what the implementation sends that the peer holds undecoded, after which it stops reading, so that an implementation which sends without end cannot exhaust its memory: a write then fails once the implementation stops reading too, and an expectation once its time is up. The transcript holds a copy of what is read.
const BUFFER_LIMIT: usize = 64 * 1024 * 1024;

/// What a server named by a scheme of TLS is expected to be reached with.
#[cfg(feature = "tls")]
const TLS: &str = "TLS, given by `ServerTarget::tls`";
/// What a server named by a scheme of TLS is expected to be reached with.
#[cfg(not(feature = "tls"))]
const TLS: &str = "TLS, by a peer built with the `tls` feature";

/// How long the peer sleeps between attempts to accept the client under test.
pub(super) const ACCEPT_INTERVAL: Duration = Duration::from_millis(1);

/// How long the peer waits, while writing, for the implementation to send something when the socket takes nothing more, before it tries the write again.
pub(super) const TURN: Duration = Duration::from_millis(1);

/// The exchange over a socket: the test peer's side of one connection, with the suite's codec and real time.
///
/// What the peer sends is encoded by the suite's codec and written with `TCP_NODELAY` set, each piece of a split transmission in its own write. What it reads is decoded as it arrives. Reads wait no later than each expectation's deadline. Whenever the socket takes nothing more of a write, the peer reads what the implementation has sent, so that an implementation which writes before it reads, as an echo does, never stalls the peer's write; a write gives up once the protocol's timeout passes without the socket taking anything.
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

/// How the exchange comes by its connection, when the case connects.
enum Connector {
    /// Opens one.
    Open(Opening),
    /// Takes over one the suite accepted from the client under test, with what it read.
    #[cfg(feature = "runner")]
    Accepted(Box<Connection>),
}

/// How the exchange opens its connection.
enum Opening {
    /// The server at `target`, named by its URL.
    Connect(Box<ServerTarget>),
    Accept {
        listener: TcpListener,
        #[cfg(feature = "tls")]
        tls: Option<TlsServer>,
        client_finished: Arc<AtomicBool>,
        time_limit: Duration,
    },
}

impl<P: WireProtocol> WireExchange<P> {
    fn new(connector: Connector, codec: P::Codec, reports: Option<Receiver<P::Report>>) -> Self {
        Self {
            connector: Some(connector),
            stream: None,
            codec,
            buffer: Vec::new(),
            consumed: 0,
            closed: None,
            start: Instant::now(),
            reports,
        }
    }

    /// The peer's side of a connection it opens to the server under test at `target`, with the codec for the URL naming it, which for a server named by its address alone is the address under the protocol's first scheme that speaks TLS as the target does, or else its first scheme, which then fails the case on connecting.
    pub(super) fn connecting(mut target: ServerTarget) -> Self {
        const {
            assert!(
                !P::SCHEMES.is_empty(),
                "a protocol tested at the wire has a scheme for its servers' URLs"
            )
        };
        #[cfg(feature = "tls")]
        let tls = target.tls.is_some();
        #[cfg(not(feature = "tls"))]
        let tls = false;
        let url = target
            .url
            .take()
            .unwrap_or_else(|| ServerUrl::of_address(target.address(), tls, P::SCHEMES));
        let codec = P::server_codec(&url);
        target.url = Some(url);
        Self::new(
            Connector::Open(Opening::Connect(Box::new(target))),
            codec,
            None,
        )
    }

    /// The peer's side of a connection it accepts from the client under test, giving up once the client has finished without connecting, or after `time_limit`, with the client's report from `reports`.
    pub(super) fn accepting(
        listener: TcpListener,
        #[cfg(feature = "tls")] tls: Option<TlsServer>,
        client_finished: Arc<AtomicBool>,
        time_limit: Duration,
        reports: Receiver<P::Report>,
    ) -> Self {
        let opening = Opening::Accept {
            listener,
            #[cfg(feature = "tls")]
            tls,
            client_finished,
            time_limit,
        };
        Self::new(Connector::Open(opening), P::client_codec(), Some(reports))
    }

    /// The peer's side of `connection`, which the suite accepted from the client under test, without a report from the client.
    #[cfg(feature = "runner")]
    pub(super) fn taking(connection: Connection) -> Self {
        Self::new(
            Connector::Accepted(Box::new(connection)),
            P::client_codec(),
            None,
        )
    }

    /// Takes over `connection`, so that what was read from it is decoded first, and recorded at the times it arrived, counted from the connection's acceptance.
    #[cfg(feature = "runner")]
    fn take_over(&mut self, connection: Connection, transcript: &mut Transcript<P>) {
        let Connection {
            stream,
            read,
            arrivals,
            accepted,
            ..
        } = connection;
        let mut start = 0;
        for (at, size) in arrivals {
            transcript.push(
                Some(at),
                Record::Received(read[start..start + size].to_vec()),
            );
            start += size;
        }
        self.start = accepted;
        self.buffer = read;
        self.consumed = 0;
        self.stream = Some(stream);
    }

    fn open(opening: Opening) -> Result<Box<dyn Transport>, Reason> {
        match opening {
            Opening::Connect(target) => {
                let url = target
                    .url
                    .as_ref()
                    .expect("a server is named once its exchange is made");
                let scheme = url.scheme();
                #[cfg(feature = "tls")]
                let tls = target.tls.is_some();
                #[cfg(not(feature = "tls"))]
                let tls = false;
                if scheme.tls != tls {
                    let (expected, observed) = if scheme.tls {
                        (TLS, "none")
                    } else {
                        ("no TLS", "TLS")
                    };
                    return Err(Reason::new(format!("connecting to {url}"))
                        .with_expected(format!("{expected}, as the scheme `{}` says", scheme.name))
                        .with_observed(observed));
                }
                let addresses = target.addresses();
                let connected = addresses[1..].iter().fold(
                    TcpStream::connect_timeout(&addresses[0], P::TIMEOUT),
                    |connected, address| {
                        connected.or_else(|_| TcpStream::connect_timeout(address, P::TIMEOUT))
                    },
                );
                let names: Vec<String> = addresses.iter().map(ToString::to_string).collect();
                let stream = connected
                    .and_then(|stream| configure(stream, P::TIMEOUT))
                    .map_err(failure(format!(
                        "connecting to {url} at {}",
                        names.join(" or ")
                    )))?;
                #[cfg(feature = "tls")]
                if let Some(tls) = target.tls {
                    return tls.connect(stream, P::TIMEOUT);
                }
                Ok(Box::new(stream))
            }
            Opening::Accept {
                listener,
                #[cfg(feature = "tls")]
                tls,
                client_finished,
                time_limit,
            } => {
                let deadline = Instant::now().checked_add(time_limit);
                let stream = accept(&listener, &client_finished, deadline, P::TIMEOUT).and_then(
                    |accepted| match accepted {
                        Accepted::Stream(stream) => Ok(stream),
                        missed => {
                            let observed = if matches!(missed, Accepted::Finished) {
                                "the client finished without connecting".to_owned()
                            } else {
                                format!("no connection within {} ms", time_limit.as_millis())
                            };
                            Err(Reason::new("accepting")
                                .with_expected("a connection from the client under test")
                                .with_observed(observed))
                        }
                    },
                )?;
                #[cfg(feature = "tls")]
                if let Some(tls) = tls {
                    return tls.accept(stream, P::TIMEOUT);
                }
                Ok(Box::new(stream))
            }
        }
    }

    /// Whether the peer holds as much undecoded as it will.
    fn full(&self) -> bool {
        self.buffer.len() - self.consumed >= BUFFER_LIMIT
    }

    /// Reads once from `stream`, waiting no later than `deadline`, or without waiting when there is none.
    fn read(&mut self, deadline: Option<Instant>, transcript: &mut Transcript<P>) -> Arrival {
        let remaining = match deadline {
            None => None,
            Some(deadline) => match deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
            {
                None => return Arrival::Late,
                remaining => remaining,
            },
        };
        let stream = self.stream.as_mut().expect("reads follow a connection");
        self.buffer.drain(..self.consumed);
        self.consumed = 0;
        let length = self.buffer.len();
        self.buffer.resize(length + READ_SIZE, 0);
        let buffer = &mut self.buffer[length..];
        let result = match remaining {
            Some(remaining) => stream
                .tcp()
                .set_read_timeout(Some(remaining))
                .and_then(|()| stream.read(buffer)),
            None => unblocked(&mut **stream, |stream| stream.read(buffer)),
        };
        self.buffer
            .truncate(length + *result.as_ref().unwrap_or(&0));
        let at = Some(self.start.elapsed());
        match result {
            Ok(0) => self.closed = Some(Closure::Finished),
            Ok(_) => transcript.push(at, Record::Received(self.buffer[length..].to_vec())),
            Err(error) => match error.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted => {
                    return Arrival::Nothing;
                }
                // rustls reports a transport that closed without TLS's close_notify as an unexpected end of the stream, which the case's expectations judge.
                ErrorKind::UnexpectedEof => {
                    transcript.push(
                        at,
                        Record::Note("the transport closed without TLS's close_notify".into()),
                    );
                    self.closed = Some(Closure::Finished);
                }
                _ => {
                    transcript.push(at, Record::Note(format!("reading: {error}").into()));
                    self.closed = Some(Closure::Reset);
                }
            },
        }
        Arrival::Something
    }

    /// Writes `bytes`, then what the transport still holds of them, recording what goes out as it goes. The peer writes without waiting on the socket: whenever it takes nothing, the peer reads what the implementation has sent, unless it has closed its side, since it may be waiting for the peer to read before it reads again, and when nothing has arrived either, waits a turn for something to.
    fn write(&mut self, bytes: &[u8], transcript: &mut Transcript<P>) -> Result<(), Reason> {
        let (mut written, mut recorded) = (0, 0);
        let mut progress = Instant::now();
        let result = loop {
            let stream = self.stream.as_mut().expect("writes follow a connection");
            let attempt = unblocked(&mut **stream, |stream| {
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
                Ok(true) => break Ok(()),
                Ok(false) => progress = Instant::now(),
                Err(error) if blocked(&error) => {
                    if progress.elapsed() >= P::TIMEOUT {
                        break Err(Reason::new("writing")
                            .with_expected(format!(
                                "the implementation to read within {} ms",
                                P::TIMEOUT.as_millis()
                            ))
                            .with_observed(format!(
                                "{written} of {} taken",
                                Counted(bytes.len(), "byte", "bytes")
                            )));
                    }
                    if written > recorded {
                        transcript.push(
                            Some(self.start.elapsed()),
                            Record::Sent(bytes[recorded..written].to_vec()),
                        );
                        recorded = written;
                    }
                    let mut arrived = false;
                    let open = |exchange: &Self| exchange.closed.is_none() && !exchange.full();
                    while open(self) && self.read(None, transcript) == Arrival::Something {
                        arrived = true;
                    }
                    if !open(self) {
                        std::thread::sleep(TURN);
                    } else if !arrived {
                        self.read(Some(Instant::now() + TURN), transcript);
                    }
                }
                Err(error) => {
                    break Err(Reason::new(format!(
                        "writing {}",
                        Counted(bytes.len() - written, "byte", "bytes")
                    ))
                    .with_observed(error));
                }
            }
        };
        if written > recorded {
            transcript.push(
                Some(self.start.elapsed()),
                Record::Sent(bytes[recorded..written].to_vec()),
            );
        }
        result
    }
}

/// What one read found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arrival {
    /// The deadline had passed before the read.
    Late,
    /// Nothing arrived in time.
    Nothing,
    /// Bytes arrived, or the stream ended.
    Something,
}

/// Runs `operation` on `stream` with its socket set not to wait, so that it takes or gives only what it can at once.
pub(super) fn unblocked<T>(
    stream: &mut dyn Transport,
    operation: impl FnOnce(&mut dyn Transport) -> io::Result<T>,
) -> io::Result<T> {
    stream.tcp().set_nonblocking(true).and_then(|()| {
        let result = operation(&mut *stream);
        stream.tcp().set_nonblocking(false).and(result)
    })
}

/// Whether a write or read took nothing only for want of time.
pub(super) fn blocked(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

impl<P: WireProtocol> Exchange<P> for WireExchange<P> {
    fn connect(
        &mut self,
        #[cfg_attr(
            not(feature = "runner"),
            expect(
                unused_variables,
                reason = "only a connection taken over is recorded on connecting"
            )
        )]
        transcript: &mut Transcript<P>,
    ) -> Result<(), Reason> {
        match self
            .connector
            .take()
            .ok_or_else(|| Reason::new("the case is already connected"))?
        {
            Connector::Open(opening) => self.stream = Some(Self::open(opening)?),
            #[cfg(feature = "runner")]
            Connector::Accepted(connection) => self.take_over(*connection, transcript),
        }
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
        for piece in Pieces::new(&bytes, &transmission.split).map_err(SendError::Encoding)? {
            self.write(piece, transcript)
                .map_err(SendError::Transport)?;
        }
        Ok(())
    }

    fn close_sending(&mut self, transcript: &mut Transcript<P>) -> Result<(), Reason> {
        self.stream
            .as_mut()
            .expect("the interpreter closes only once connected")
            .close_notify();
        self.write(&[], transcript).and_then(|()| {
            self.stream
                .as_ref()
                .expect("the stream stays")
                .tcp()
                .shutdown(Shutdown::Write)
                .map_err(failure("closing the sending direction"))
        })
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
            if self.full() {
                transcript.push(
                    Some(self.start.elapsed()),
                    Record::Note(
                        format!(
                            "reading: holding {} bytes the codec has not decoded, the peer reads no more",
                            self.buffer.len() - self.consumed
                        )
                        .into(),
                    ),
                );
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                return None;
            }
            if self.read(Some(deadline), transcript) == Arrival::Late {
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

    fn connected(&self) -> bool {
        self.stream.is_some()
    }

    fn elapsed(&self) -> Option<Duration> {
        Some(self.start.elapsed())
    }
}

/// What accepting the client under test came to.
pub(super) enum Accepted {
    /// A connection, configured with the protocol's timeout.
    Stream(TcpStream),
    /// None, as the client had finished without connecting.
    Finished,
    /// None by the deadline.
    Late,
}

/// Accepts the client under test from the nonblocking `listener`, polling until the client has finished without connecting, or until `deadline`, without end if there is none, and configures the accepted stream with the protocol's `timeout`.
pub(super) fn accept(
    listener: &TcpListener,
    client_finished: &AtomicBool,
    deadline: Option<Instant>,
    timeout: Duration,
) -> Result<Accepted, Reason> {
    loop {
        // Read before accepting, so that a client which connected and then finished is still accepted.
        let finished = client_finished.load(Ordering::Acquire);
        match listener.accept() {
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if finished {
                    return Ok(Accepted::Finished);
                }
                if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    return Ok(Accepted::Late);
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
                    .map(Accepted::Stream)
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

/// A connection's byte stream: a socket, or TLS over one. Writes and reads wait no longer than the socket's timeouts.
pub(super) trait Transport: Send {
    /// The socket beneath, for timeouts and shutdown.
    fn tcp(&self) -> &TcpStream;

    /// Writes some of `bytes`: how many the transport took, which may be none while it writes what it holds of earlier writes, or an error that [`blocked`] accepts when nothing moved in time.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize>;

    /// Writes what the transport holds of earlier writes, as far as the socket takes it: whether nothing is left.
    fn flush(&mut self) -> io::Result<bool>;

    /// Reads what the implementation sent: none at the end of the stream.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize>;

    /// Queues TLS's close_notify, which the next flush writes, before the sending direction closes.
    fn close_notify(&mut self) {}
}

impl Transport for TcpStream {
    fn tcp(&self) -> &TcpStream {
        self
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        Write::write(self, bytes)
    }

    fn flush(&mut self) -> io::Result<bool> {
        Ok(true)
    }

    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        Read::read(self, buffer)
    }
}
