// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;

/// Why a send failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// A frame could not be encoded, such as for a capture that was not set: a mistake in the case or an expectation that should have ended it.
    Encoding(Reason),
    /// Writing failed, such as because the implementation closed the connection.
    Transport(Reason),
}
