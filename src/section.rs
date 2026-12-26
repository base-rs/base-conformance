// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::borrow::Cow;
use std::fmt;

/// A section of a document, such as RFC 6455 section 5.5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The document, such as `RFC 6455`.
    pub document: Cow<'static, str>,
    /// The section's number, such as `5.5`.
    pub number: Cow<'static, str>,
}

impl Section {
    /// Section `number` of `document`.
    pub fn new(
        document: impl Into<Cow<'static, str>>,
        number: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            document: document.into(),
            number: number.into(),
        }
    }
}

impl fmt::Display for Section {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} §{}", self.document, self.number)
    }
}
