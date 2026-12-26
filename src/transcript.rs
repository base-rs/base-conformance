// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Entry, Event, Protocol, Record};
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
