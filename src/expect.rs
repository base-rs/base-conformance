// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::step::Seconds;
use crate::{Alternative, Otherwise, Protocol};
use std::fmt;
use std::time::Duration;

/// An expectation: within a duration, what the implementation sends must match one of several alternatives, each of which either ends the case with the verdict it earns or lets the case continue.
pub struct Expect<P: Protocol> {
    /// How long to wait; the protocol's [`TIMEOUT`](Protocol::TIMEOUT) when none is given.
    pub window: Option<Duration>,
    /// What is accepted, tried in order for each event.
    pub alternatives: Vec<Alternative<P>>,
    /// What happens when no alternative has matched by the end of the window.
    pub otherwise: Otherwise,
}

impl<P: Protocol> fmt::Display for Expect<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.window {
            Some(window) => write!(
                formatter,
                "within {}, {}",
                Seconds(window),
                Alternatives(&self.alternatives)
            ),
            None => write!(formatter, "{}", Alternatives(&self.alternatives)),
        }
    }
}

/// Displays an expectation's alternatives: the one alternative, or `one of: a; b`.
pub(crate) struct Alternatives<'a, P: Protocol>(pub(crate) &'a [Alternative<P>]);

impl<P: Protocol> fmt::Display for Alternatives<'_, P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let [alternative] = self.0 {
            return write!(formatter, "{alternative}");
        }
        let alternatives: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        write!(formatter, "one of: {}", alternatives.join("; "))
    }
}

impl<P: Protocol> fmt::Debug for Expect<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Expect")
            .field("window", &self.window)
            .field("alternatives", &self.alternatives)
            .field("otherwise", &self.otherwise)
            .finish()
    }
}
