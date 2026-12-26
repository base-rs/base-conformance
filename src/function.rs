// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Protocol, Session, Verdict};
use std::borrow::Cow;
use std::sync::Arc;

/// A fallback case's function over the session, and why the model cannot express it.
pub struct Function<P: Protocol> {
    pub(crate) reason: Cow<'static, str>,
    pub(crate) function: Arc<SessionFunction<P>>,
}

impl<P: Protocol> Function<P> {
    /// Why the case model cannot express this case.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub(crate) fn call(&self, session: &mut Session<'_, P>) -> Verdict {
        (self.function)(session)
    }
}

/// A fallback case's function over the session.
type SessionFunction<P> = dyn Fn(&mut Session<'_, P>) -> Verdict + Send + Sync;
