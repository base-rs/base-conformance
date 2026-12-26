// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::time::Instant;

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
