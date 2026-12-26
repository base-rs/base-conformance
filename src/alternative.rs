// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Expected, Protocol, Then, Verdict};
use std::fmt;

/// One accepted alternative of an expectation.
pub struct Alternative<P: Protocol> {
    /// What is accepted.
    pub expected: Expected<P>,
    /// What happens when it is.
    pub then: Then,
    /// The name under which the matched value is captured, for a capture step.
    pub capture: Option<&'static str>,
}

impl<P: Protocol> fmt::Display for Alternative<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let capture = match self.capture {
            Some(name) => format!(", captured as `{name}`"),
            None => String::new(),
        };
        let then = match &self.then {
            Then::Continue(Verdict::Pass) => String::new(),
            Then::Continue(verdict) => format!(", earning {}", verdict.kind()),
            Then::End(verdict) => format!(", ending with {}", verdict.kind()),
        };
        write!(formatter, "{}{capture}{then}", self.expected)
    }
}

impl<P: Protocol> fmt::Debug for Alternative<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Alternative")
            .field("expected", &self.expected)
            .field("then", &self.then)
            .field("capture", &self.capture)
            .finish()
    }
}

/// An alternative accepting `pattern`, then doing `then`.
pub fn on<P: Protocol>(pattern: P::Pattern, then: Then) -> Alternative<P> {
    Alternative {
        expected: Expected::Pattern(pattern),
        then,
        capture: None,
    }
}

/// An alternative accepting the transport closing, then doing `then`.
pub fn on_closed<P: Protocol>(then: Then) -> Alternative<P> {
    Alternative {
        expected: Expected::Closed,
        then,
        capture: None,
    }
}
