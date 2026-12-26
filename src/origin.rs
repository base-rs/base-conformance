// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::borrow::Cow;
use std::fmt;

/// Where a case comes from. Every case names its upstream, or carries the reason Base adds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Written from its reference's text, where no upstream suite has the case. The requirement is the specification's; only its encoding as a case is Base's.
    Specification,
    /// Ported from an upstream suite or corpus, such as Autobahn 5.1, h2spec `http2/6.9.2/1`, or hpack-test-case `nghttp2/story_00`.
    Upstream {
        /// The upstream, such as `Autobahn`, `h2spec` or `hpack-test-case`.
        upstream: Cow<'static, str>,
        /// The upstream's identifier for the case.
        identifier: Cow<'static, str>,
    },
    /// Beyond upstream: added by Base, for the reason given.
    Base {
        /// Why the case is needed where upstream is silent.
        reason: Cow<'static, str>,
    },
}

impl Origin {
    /// Ported from `upstream`, where it is named `identifier`.
    pub fn upstream(
        upstream: impl Into<Cow<'static, str>>,
        identifier: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::Upstream {
            upstream: upstream.into(),
            identifier: identifier.into(),
        }
    }

    /// Added by Base beyond upstream, for `reason`.
    pub fn base(reason: impl Into<Cow<'static, str>>) -> Self {
        Self::Base {
            reason: reason.into(),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Specification => formatter.write_str("specification"),
            Self::Upstream {
                upstream,
                identifier,
            } => write!(formatter, "{upstream} {identifier}"),
            Self::Base { .. } => formatter.write_str("Base"),
        }
    }
}
