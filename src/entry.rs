// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::counted::Counted;
use crate::{Event, Protocol, Record};
use std::fmt;
use std::time::Duration;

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
                "{at:>12}  sent {}: {}",
                Counted(bytes.len(), "byte", "bytes"),
                EscapedBytes(bytes)
            ),
            Record::Received(bytes) => write!(
                formatter,
                "{at:>12}  received {}: {}",
                Counted(bytes.len(), "byte", "bytes"),
                EscapedBytes(bytes)
            ),
            Record::Observed(event) => {
                write!(formatter, "{at:>12}  observed {}", EventDescription(event))
            }
            Record::Note(note) => write!(formatter, "{at:>12}  note: {note}"),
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
            write!(
                formatter,
                "\"{escaped}\"… ({})",
                Counted(rest, "more byte", "more bytes")
            )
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
        let shown = EscapedBytes(&long[..257]).to_string();
        assert!(shown.ends_with("\"… (1 more byte)"), "{shown}");
    }
}
