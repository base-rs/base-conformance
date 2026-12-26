// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the TLS client and server share: the handshake, and TLS as a connection's byte stream.

use super::failure;
use super::wire_exchange::Transport;
use crate::Reason;
use rustls::{ConnectionCommon, SideData, StreamOwned};
use std::io::Write;
use std::net::TcpStream;
use std::ops::{Deref, DerefMut};
use std::time::Duration;

/// Completes the TLS handshake before the case's first step after connecting, so that a failed handshake fails the connect step.
pub(super) fn handshake<C, S>(
    mut stream: StreamOwned<C, TcpStream>,
    timeout: Duration,
) -> Result<Box<dyn Transport>, Reason>
where
    S: SideData,
    C: Deref<Target = ConnectionCommon<S>> + DerefMut,
    StreamOwned<C, TcpStream>: Transport + 'static,
{
    stream
        .sock
        .set_read_timeout(Some(timeout))
        .and_then(|()| {
            while stream.conn.is_handshaking() {
                stream.conn.complete_io(&mut stream.sock)?;
            }
            Ok(())
        })
        .map_err(failure("the TLS handshake"))?;
    Ok(Box::new(stream))
}

impl<C, S> Transport for StreamOwned<C, TcpStream>
where
    C: Deref<Target = ConnectionCommon<S>> + DerefMut + Send,
    S: SideData,
{
    fn tcp(&self) -> &TcpStream {
        &self.sock
    }

    fn close_notify(&mut self) {
        self.conn.send_close_notify();
        // A failure to write the alert shows when the sending direction closes or the next read.
        let _ = self.flush();
    }
}
