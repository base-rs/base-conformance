// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the TLS client and server share: the handshake, and TLS as a connection's byte stream.

use super::failure;
use super::wire_exchange::{Transport, blocked};
use crate::Reason;
use rustls::{ConnectionCommon, SideData};
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::ops::DerefMut;
use std::time::{Duration, Instant};

/// TLS over a socket, driving rustls's connection directly rather than through its blocking stream, which reads and writes behind its caller: the wire exchange decides when the peer reads and when it writes.
struct TlsTransport<C> {
    connection: C,
    socket: TcpStream,
}

/// Completes the TLS handshake before the case's first step after connecting, so that a failed handshake fails the connect step.
pub(super) fn handshake<C, S>(
    connection: C,
    socket: TcpStream,
    timeout: Duration,
) -> Result<Box<dyn Transport>, Reason>
where
    S: SideData,
    C: DerefMut<Target = ConnectionCommon<S>> + Send + 'static,
{
    let mut transport = TlsTransport { connection, socket };
    let deadline = Instant::now() + timeout;
    let late = || {
        io::Error::new(
            ErrorKind::TimedOut,
            format!("not complete within {} ms", timeout.as_millis()),
        )
    };
    // Each write and read waits only for what remains of the handshake's time, so that an implementation trickling its handshake, or not reading it, cannot hold the case past it.
    let mut step = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or(io::Error::from(ErrorKind::TimedOut))
            .and_then(|remaining| {
                transport
                    .socket
                    .set_read_timeout(Some(remaining))
                    .and_then(|()| transport.socket.set_write_timeout(Some(remaining)))
            })
            .and_then(|()| transport.drain())
            .and_then(|()| {
                if !transport.connection.is_handshaking() {
                    return Ok(None);
                }
                transport
                    .connection
                    .read_tls(&mut transport.socket)
                    .map(Some)
            })
            .map_err(|error| if blocked(&error) { late() } else { error })
            .and_then(|read| match read {
                None => Ok(true),
                Some(read) => {
                    if read == 0 {
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                    let processed = transport.connection.process_new_packets();
                    // The alert TLS answers with for what it could not process goes out, as far as the socket takes it.
                    let _ = transport.drain();
                    processed
                        .map(|_| false)
                        .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))
                }
            })
    };
    while !step().map_err(failure("the TLS handshake"))? {}
    Ok(Box::new(transport))
}

impl<C, S> TlsTransport<C>
where
    S: SideData,
    C: DerefMut<Target = ConnectionCommon<S>>,
{
    /// Writes what TLS holds to the socket, as far as it takes it, failing as the socket does only when nothing moved.
    fn drain(&mut self) -> io::Result<()> {
        let mut moved = false;
        while self.connection.wants_write() {
            match self.connection.write_tls(&mut self.socket) {
                Ok(_) => moved = true,
                Err(error) if moved && blocked(&error) => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

impl<C, S> Transport for TlsTransport<C>
where
    S: SideData,
    C: DerefMut<Target = ConnectionCommon<S>> + Send,
{
    fn tcp(&self) -> &TcpStream {
        &self.socket
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // TLS takes more only once what it holds is out, so that an implementation which stops reading stops the peer's writes.
        self.drain()?;
        if self.connection.wants_write() {
            return Ok(0);
        }
        self.connection.writer().write(bytes)
    }

    fn flush(&mut self) -> io::Result<bool> {
        self.drain().map(|()| !self.connection.wants_write())
    }

    /// Reads from the socket once, so that each read waits no longer than the caller's timeout: until a whole record has arrived, a read gives nothing and blocks, and the caller reads again by its own deadline.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // None at close_notify; rustls reports a transport that closed without it as an unexpected end of the stream.
        match self.connection.reader().read(buffer) {
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            read => return read,
        }
        self.connection.read_tls(&mut self.socket)?;
        let processed = self.connection.process_new_packets();
        // What TLS answers, such as an alert for what it could not process, goes out as far as the socket takes it at once, so that a read never waits on a write; a failure to write it shows on the next write.
        if self.connection.wants_write() {
            let _ = self.socket.set_nonblocking(true).and_then(|()| {
                let drained = self.drain();
                self.socket.set_nonblocking(false).and(drained)
            });
        }
        processed.map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
        self.connection.reader().read(buffer)
    }

    fn close_notify(&mut self) {
        self.connection.send_close_notify();
    }
}
