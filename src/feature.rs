// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::fmt;

/// An optional feature of a protocol, one per extension or capability and without parameters, such as permessage-deflate or extended CONNECT.
///
/// A suite defines its features as a closed set, usually an enumeration, and defines what supporting each means, following upstream.
pub trait Feature: Copy + Eq + fmt::Debug + Send + Sync + 'static {
    /// Every feature of the protocol, so that a runner's configuration can name them.
    const ALL: &'static [Self];

    /// The feature's name in reports and messages, such as `permessage-deflate`.
    fn name(&self) -> &'static str;
}

/// The features of a protocol that has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoFeature {}

impl Feature for NoFeature {
    const ALL: &'static [Self] = &[];

    fn name(&self) -> &'static str {
        match *self {}
    }
}
