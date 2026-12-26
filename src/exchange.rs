// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Captures, Event, Protocol, Reason, Transcript, Transmission};
use std::time::{Duration, Instant};

/// The session's connection to the implementation under test, through which the interpreter runs a case.
///
/// The interpreter itself does no I/O and reads no clock: an exchange does both. The `network` feature's wire driver is the exchange for suites tested at the wire; a suite tested at its codec, such as HPACK, supplies an exchange of its own that hands frames to the codec under test in process.
pub trait Exchange<P: Protocol> {
    /// Opens the transport: connects to the server under test, or accepts the client under test.
    ///
    /// # Errors
    ///
    /// When the transport cannot be opened, which fails the case whatever the level of its requirement, since it cannot check what it states.
    fn connect(&mut self, transcript: &mut Transcript<P>) -> Result<(), Reason>;

    /// Sends what `transmission` holds, resolving the captures its frames use.
    ///
    /// # Errors
    ///
    /// [`SendError::Encoding`] when a frame cannot be encoded, such as for a capture that was not set, which ends the case as a failure; [`SendError::Transport`] when writing fails, which the interpreter notes before continuing, since an implementation may close the connection while the peer is still sending.
    fn send(
        &mut self,
        transmission: &Transmission<P>,
        captures: &Captures,
        transcript: &mut Transcript<P>,
    ) -> Result<(), SendError>;

    /// Closes the sending direction.
    ///
    /// # Errors
    ///
    /// When closing fails, which the interpreter notes before continuing.
    fn close_sending(&mut self, transcript: &mut Transcript<P>) -> Result<(), Reason>;

    /// Waits `duration`.
    fn wait(&mut self, duration: Duration);

    /// The deadline `duration` from now, for one expectation's window.
    fn deadline(&self, duration: Duration) -> Deadline;

    /// The next event, waiting no later than `deadline`, or `None` when the deadline passes first. Bytes are recorded in the transcript as they are read; the interpreter records the event.
    fn receive(&mut self, deadline: &Deadline, transcript: &mut Transcript<P>) -> Option<Event<P>>;

    /// The report of the client under test, waiting no later than `deadline`, or `None` when the deadline passes first or there is no report.
    fn report(&mut self, deadline: &Deadline) -> Option<P::Report> {
        let _ = deadline;
        None
    }

    /// Whether the transport is open, so that steps which use it can run: an exchange without a transport to open, such as one handing frames to a codec in process, is always connected.
    fn connected(&self) -> bool {
        true
    }

    /// The time since the case began, for an exchange that keeps time.
    fn elapsed(&self) -> Option<Duration> {
        None
    }
}

/// When an expectation's window ends, as an exchange that keeps time measures it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deadline(Option<Instant>);

impl Deadline {
    /// A deadline at `instant`.
    pub fn at(instant: Instant) -> Self {
        Self(Some(instant))
    }

    /// No deadline, for an exchange that keeps no time and answers at once.
    pub fn none() -> Self {
        Self(None)
    }

    /// The instant, if the deadline has one.
    pub fn instant(&self) -> Option<Instant> {
        self.0
    }
}

/// Why a send failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// A frame could not be encoded, such as for a capture that was not set: a mistake in the case or an expectation that should have ended it.
    Encoding(Reason),
    /// Writing failed, such as because the implementation closed the connection.
    Transport(Reason),
}

#[cfg(test)]
mod tests {
    use super::Deadline;
    use std::time::Instant;

    #[test]
    fn deadlines() {
        let now = Instant::now();
        assert_eq!(Deadline::at(now).instant(), Some(now));
        assert_eq!(Deadline::none().instant(), None);
    }
}
