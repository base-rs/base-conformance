// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! An in-process exchange with echo servers, correct and deliberately broken, so that the interpreter is tested without a network and without time.

use crate::protocol::{Echo, Observation, decode, encode};
use base_conformance::{
    Captures, Closure, Deadline, Event, Exchange, Payload, Reason, Record, SendError, Transcript,
    Transmission,
};
use std::collections::VecDeque;
use std::time::Duration;

/// How an echo server misbehaves, if at all.
#[derive(Clone, Copy, Debug, Default)]
pub struct Faults {
    /// Answers a `HELLO upper` with a plain `WELCOME`, though it supports upper case.
    pub declines_upper: bool,
    /// Accepts upper case though it does not support it.
    pub accepts_upper: bool,
    /// Echoes lines reversed.
    pub reverses: bool,
    /// Sends nothing at all.
    pub silent: bool,
    /// Refuses the connection.
    pub refuses: bool,
    /// Fails every write after the first.
    pub breaks_writes: bool,
    /// Fails to close.
    pub breaks_close: bool,
    /// Sends a line before it is asked anything.
    pub chatters: bool,
    /// Closes the connection after its first reply.
    pub hangs_up: bool,
}

/// An echo server, run in process.
pub struct EchoServer {
    supports_upper: bool,
    faults: Faults,
    upper: bool,
    buffer: Vec<u8>,
    replies: VecDeque<Event<Echo>>,
    closed: bool,
    writes: usize,
    report: Option<String>,
}

impl EchoServer {
    pub fn new(supports_upper: bool, faults: Faults) -> Self {
        let mut replies = VecDeque::new();
        if faults.chatters {
            replies.push_back(Event::Observed(Observation::Line("CHATTER".into())));
        }
        Self {
            supports_upper,
            faults,
            upper: false,
            buffer: Vec::new(),
            replies,
            closed: false,
            writes: 0,
            report: None,
        }
    }

    /// The server behind a connection the case opens, as a wire exchange has; without one, the exchange is always connected, as an exchange handing frames to a codec is.
    pub fn connecting(self) -> Connecting {
        Connecting {
            server: self,
            connected: false,
        }
    }

    /// A correct server, supporting upper case.
    pub fn correct() -> Self {
        Self::new(true, Faults::default())
    }

    /// The report the exchange gives, as a client under test would.
    pub fn with_report(mut self, report: &str) -> Self {
        self.report = Some(report.to_owned());
        self
    }

    fn reply(&mut self, line: String) {
        if self.closed || self.faults.silent {
            return;
        }
        self.replies
            .push_back(Event::Observed(Observation::Line(line)));
        if self.faults.hangs_up {
            self.close();
        }
    }

    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.replies.push_back(Event::Closed(Closure::Finished));
        }
    }

    fn line(&mut self, line: &str) {
        match line {
            "HELLO" => self.reply("WELCOME".into()),
            "HELLO upper" => {
                self.upper = (self.supports_upper && !self.faults.declines_upper)
                    || self.faults.accepts_upper;
                let welcome = if self.upper {
                    "WELCOME upper"
                } else {
                    "WELCOME"
                };
                self.reply(welcome.into());
            }
            "SIZE?" => {
                let size = if self.faults.reverses {
                    "5 EZIS"
                } else {
                    "SIZE 5"
                };
                self.reply(size.into());
            }
            "QUIT" => self.close(),
            line => {
                let mut echo = if self.upper {
                    line.to_uppercase()
                } else {
                    line.to_owned()
                };
                if self.faults.reverses {
                    echo = echo.chars().rev().collect();
                }
                self.reply(echo);
            }
        }
    }
}

impl Exchange<Echo> for EchoServer {
    fn connect(&mut self, _transcript: &mut Transcript<Echo>) -> Result<(), Reason> {
        if self.faults.refuses {
            return Err(Reason::new("connection refused"));
        }
        Ok(())
    }

    fn send(
        &mut self,
        transmission: &Transmission<Echo>,
        captures: &Captures,
        transcript: &mut Transcript<Echo>,
    ) -> Result<(), SendError> {
        let mut bytes = Vec::new();
        for payload in &transmission.payloads {
            match payload {
                Payload::Frame(frame) => {
                    encode(frame, captures, &mut bytes).map_err(SendError::Encoding)?
                }
                Payload::Bytes(raw) => bytes.extend_from_slice(raw),
            }
        }
        self.writes += 1;
        if self.faults.breaks_writes && self.writes > 1 {
            return Err(SendError::Transport(
                Reason::new("write").with_observed("broken pipe"),
            ));
        }
        transcript.push(None, Record::Sent(bytes.clone()));
        self.buffer.extend_from_slice(&bytes);
        while let Some((Observation::Line(line), used)) = decode(&self.buffer) {
            self.buffer.drain(..used);
            self.line(&line);
        }
        Ok(())
    }

    fn close_sending(&mut self, _transcript: &mut Transcript<Echo>) -> Result<(), Reason> {
        if self.faults.breaks_close {
            return Err(Reason::new("shutdown").with_observed("not connected"));
        }
        self.close();
        Ok(())
    }

    fn wait(&mut self, _duration: Duration) {}

    fn deadline(&self, _duration: Duration) -> Deadline {
        Deadline::none()
    }

    fn receive(
        &mut self,
        _deadline: &Deadline,
        _transcript: &mut Transcript<Echo>,
    ) -> Option<Event<Echo>> {
        self.replies.pop_front()
    }

    fn report(&mut self, _deadline: &Deadline) -> Option<String> {
        self.report.take()
    }
}

/// The in-process server behind a connection the case opens.
pub struct Connecting {
    server: EchoServer,
    connected: bool,
}

impl Exchange<Echo> for Connecting {
    fn connect(&mut self, transcript: &mut Transcript<Echo>) -> Result<(), Reason> {
        self.server.connect(transcript)?;
        self.connected = true;
        Ok(())
    }

    fn connected(&self) -> bool {
        self.connected
    }

    fn send(
        &mut self,
        transmission: &Transmission<Echo>,
        captures: &Captures,
        transcript: &mut Transcript<Echo>,
    ) -> Result<(), SendError> {
        self.server.send(transmission, captures, transcript)
    }

    fn close_sending(&mut self, transcript: &mut Transcript<Echo>) -> Result<(), Reason> {
        self.server.close_sending(transcript)
    }

    fn wait(&mut self, duration: Duration) {
        self.server.wait(duration);
    }

    fn deadline(&self, duration: Duration) -> Deadline {
        self.server.deadline(duration)
    }

    fn receive(
        &mut self,
        deadline: &Deadline,
        transcript: &mut Transcript<Echo>,
    ) -> Option<Event<Echo>> {
        self.server.receive(deadline, transcript)
    }
}
