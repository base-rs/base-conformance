// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Event, Protocol};
use std::borrow::Cow;
use std::fmt;
use std::time::Duration;

/// What a session exchanged: every byte sent and received, with its time since the case began where the exchange keeps time, each event as the reference model decoded it, and the steps that produced them.
pub struct Transcript<P: Protocol> {
    entries: Vec<Entry<P>>,
}

impl<P: Protocol> Transcript<P> {
    /// An empty transcript.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Appends a record, at `at` since the case began, when the exchange keeps time.
    pub fn push(&mut self, at: Option<Duration>, record: Record<P>) {
        self.entries.push(Entry { at, record });
    }

    /// The entries, in order.
    pub fn entries(&self) -> &[Entry<P>] {
        &self.entries
    }

    /// Records `event` at `at`, returning the recorded event.
    pub(crate) fn push_event(&mut self, at: Option<Duration>, event: Event<P>) -> &Event<P> {
        self.push(at, Record::Observed(event));
        match self.entries.last() {
            Some(Entry {
                record: Record::Observed(event),
                ..
            }) => event,
            _ => unreachable!("the event was just recorded"),
        }
    }
}

impl<P: Protocol> Default for Transcript<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Protocol> fmt::Debug for Transcript<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(&self.entries).finish()
    }
}

/// Displays one entry per line, with bytes escaped and long runs of bytes shortened.
impl<P: Protocol> fmt::Display for Transcript<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines: Vec<String> = self.entries.iter().map(ToString::to_string).collect();
        formatter.write_str(&lines.join("\n"))
    }
}

/// One record of a transcript and when it happened.
pub struct Entry<P: Protocol> {
    /// The time since the case began, when the exchange keeps time.
    pub at: Option<Duration>,
    /// What happened.
    pub record: Record<P>,
}

impl<P: Protocol> fmt::Debug for Entry<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Entry")
            .field("at", &self.at)
            .field("record", &self.record)
            .finish()
    }
}

impl<P: Protocol> fmt::Display for Entry<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = match self.at {
            Some(at) => format!("{:>10.6} s", at.as_secs_f64()),
            None => String::new(),
        };
        match &self.record {
            Record::Step { label, number } => write!(formatter, "{at:>12}  {label} {number}"),
            Record::Sent(bytes) => write!(
                formatter,
                "{at:>12}  sent {} bytes: {}",
                bytes.len(),
                EscapedBytes(bytes)
            ),
            Record::Received(bytes) => write!(
                formatter,
                "{at:>12}  received {} bytes: {}",
                bytes.len(),
                EscapedBytes(bytes)
            ),
            Record::Observed(event) => {
                write!(formatter, "{at:>12}  observed {}", EventDescription(event))
            }
            Record::Note(note) => write!(formatter, "{at:>12}  note: {note}"),
        }
    }
}

/// What a transcript records.
pub enum Record<P: Protocol> {
    /// The start of a step: `step 3`, or `handshake step 1` within an open step.
    Step {
        /// `step` or `handshake step`.
        label: &'static str,
        /// The step's number, from 1.
        number: usize,
    },
    /// Bytes the test peer wrote, one record per write.
    Sent(Vec<u8>),
    /// Bytes the test peer read, one record per read.
    Received(Vec<u8>),
    /// An event, as the reference model decoded it.
    Observed(Event<P>),
    /// Something else worth knowing, such as a write that failed because the implementation had closed the connection.
    Note(Cow<'static, str>),
}

impl<P: Protocol> fmt::Debug for Record<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Step { label, number } => formatter
                .debug_struct("Step")
                .field("label", label)
                .field("number", number)
                .finish(),
            Self::Sent(bytes) => formatter.debug_tuple("Sent").field(bytes).finish(),
            Self::Received(bytes) => formatter.debug_tuple("Received").field(bytes).finish(),
            Self::Observed(event) => formatter.debug_tuple("Observed").field(event).finish(),
            Self::Note(note) => formatter.debug_tuple("Note").field(note).finish(),
        }
    }
}

/// Displays an event in transcripts and reasons: an observation as the reference model decoded it, the transport closing, or a client's report.
pub(crate) struct EventDescription<'a, P: Protocol>(pub(crate) &'a Event<P>);

impl<P: Protocol> fmt::Display for EventDescription<'_, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Event::Observed(observation) => write!(formatter, "{observation:?}"),
            Event::Closed(closure) => write!(formatter, "{closure}"),
            Event::Report(report) => write!(formatter, "the report {report:?}"),
        }
    }
}

/// How many bytes of one record a transcript displays before shortening it.
const DISPLAYED_SIZE_LIMIT: usize = 256;

/// Displays bytes as a quoted string with escapes, shortened after [`DISPLAYED_SIZE_LIMIT`] bytes.
pub(crate) struct EscapedBytes<'a>(pub(crate) &'a [u8]);

impl fmt::Display for EscapedBytes<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = &self.0[..self.0.len().min(DISPLAYED_SIZE_LIMIT)];
        let mut escaped = String::with_capacity(shown.len() + 2);
        for chunk in shown.utf8_chunks() {
            escaped.extend(chunk.valid().chars().flat_map(char::escape_debug));
            for byte in chunk.invalid() {
                escaped.push_str(&format!("\\x{byte:02x}"));
            }
        }
        let rest = self.0.len() - shown.len();
        if rest == 0 {
            write!(formatter, "\"{escaped}\"")
        } else {
            write!(formatter, "\"{escaped}\"… ({rest} more bytes)")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EscapedBytes;

    #[test]
    fn escapes_and_shortens_bytes() {
        assert_eq!(EscapedBytes(b"a\n\"\xff").to_string(), "\"a\\n\\\"\\xff\"");
        let long = vec![b'x'; 300];
        let shown = EscapedBytes(&long).to_string();
        assert!(shown.ends_with("\"… (44 more bytes)"), "{shown}");
    }
}
