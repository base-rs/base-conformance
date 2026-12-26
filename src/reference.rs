// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::{Level, Section};
use std::borrow::Cow;

/// The requirement a case checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The document and section, such as RFC 6455 section 5.5.
    pub section: Section,
    /// The requirement's level.
    pub level: Level,
    /// The requirement's text.
    pub text: Cow<'static, str>,
}
