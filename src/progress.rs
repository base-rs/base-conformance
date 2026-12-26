// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Reason, Value};

/// What a pattern made of an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Not matched yet: the pattern ignored the event, or needs more.
    Pending,
    /// Matched, with the value a capture step stores, if the pattern yields one.
    Matched(Option<Value>),
    /// Cannot match, and why.
    Mismatched(Reason),
}
