// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Protocol, Transcript, Verdict};

/// What running a case produced: its verdict, with its reason, and its transcript.
#[derive(Debug)]
pub struct Outcome<P: Protocol> {
    /// The case's identifier.
    pub identifier: String,
    /// The verdict.
    pub verdict: Verdict,
    /// What was exchanged.
    pub transcript: Transcript<P>,
}
