// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Function, Protocol, Step};
use std::fmt;

/// A case's steps, or its fallback function.
pub enum Body<P: Protocol> {
    /// What the test peer does and accepts, in order, as data.
    Steps(Vec<Step<P>>),
    /// A function over the session, for what the model cannot express.
    Function(Function<P>),
}

impl<P: Protocol> fmt::Debug for Body<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Steps(steps) => formatter.debug_tuple("Steps").field(steps).finish(),
            Self::Function(function) => formatter
                .debug_tuple("Function")
                .field(&function.reason)
                .finish(),
        }
    }
}
