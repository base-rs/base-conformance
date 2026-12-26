// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::Reason;
use std::borrow::Cow;
use std::fmt;

/// What a case earns, graded as Autobahn grades it, with its failures as one.
///
/// | Verdict | Meaning | Autobahn | h2spec |
/// | --- | --- | --- | --- |
/// | Pass | Every expectation met in the preferred way. | `OK` | passed |
/// | Non-strict | Conforms to every `MUST`, but a `SHOULD` was not met, or a weaker alternative the RFC allows was taken. | `NON-STRICT` | a strict case failed |
/// | Informational | No requirement applies; behaviour is recorded. | `INFORMATIONAL` | — |
/// | Unimplemented | The case needs an optional feature the implementation does not declare; it is not run. | `UNIMPLEMENTED` | skipped |
/// | Fail | A `MUST` was violated. | `FAILED`, `WRONG CODE`, `UNCLEAN`, `FAILED BY CLIENT` | failed |
///
/// Every verdict other than a pass carries its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every expectation met in the preferred way.
    Pass,
    /// Conforms to every `MUST`, but a `SHOULD` was not met, or a weaker alternative the specification allows was taken.
    NonStrict(Reason),
    /// No requirement applies; the behaviour is recorded.
    Informational(Reason),
    /// The case needs an optional feature the implementation does not declare, and was not run.
    Unimplemented(Reason),
    /// A `MUST` was violated.
    Fail(Reason),
}

impl Verdict {
    /// A non-strict verdict, for the reason given.
    pub fn non_strict(reason: impl Into<Cow<'static, str>>) -> Self {
        Self::NonStrict(Reason::new(reason))
    }

    /// An informational verdict, for the reason given.
    pub fn informational(reason: impl Into<Cow<'static, str>>) -> Self {
        Self::Informational(Reason::new(reason))
    }

    /// A failing verdict, for the reason given.
    pub fn fail(reason: impl Into<Cow<'static, str>>) -> Self {
        Self::Fail(Reason::new(reason))
    }

    /// The kind of verdict, without its reason.
    pub fn kind(&self) -> VerdictKind {
        match self {
            Self::Pass => VerdictKind::Pass,
            Self::NonStrict(_) => VerdictKind::NonStrict,
            Self::Informational(_) => VerdictKind::Informational,
            Self::Unimplemented(_) => VerdictKind::Unimplemented,
            Self::Fail(_) => VerdictKind::Fail,
        }
    }

    /// The reason, for every verdict other than a pass.
    pub fn reason(&self) -> Option<&Reason> {
        match self {
            Self::Pass => None,
            Self::NonStrict(reason)
            | Self::Informational(reason)
            | Self::Unimplemented(reason)
            | Self::Fail(reason) => Some(reason),
        }
    }

    /// Replaces the reason, if there is one, with what `wrap` makes of it.
    pub(crate) fn map_reason(self, wrap: impl FnOnce(Reason) -> Reason) -> Self {
        match self {
            Self::Pass => Self::Pass,
            Self::NonStrict(reason) => Self::NonStrict(wrap(reason)),
            Self::Informational(reason) => Self::Informational(wrap(reason)),
            Self::Unimplemented(reason) => Self::Unimplemented(wrap(reason)),
            Self::Fail(reason) => Self::Fail(wrap(reason)),
        }
    }

    /// The worse of two verdicts, keeping `self` when they are as bad as each other.
    pub(crate) fn worse(self, other: Self) -> Self {
        if other.kind().severity() > self.kind().severity() {
            other
        } else {
            self
        }
    }
}

/// The kind of a [`Verdict`], without its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerdictKind {
    /// See [`Verdict::Pass`].
    Pass,
    /// See [`Verdict::NonStrict`].
    NonStrict,
    /// See [`Verdict::Informational`].
    Informational,
    /// See [`Verdict::Unimplemented`].
    Unimplemented,
    /// See [`Verdict::Fail`].
    Fail,
}

impl VerdictKind {
    /// The verdict's name in reports: `pass`, `non-strict`, `informational`, `unimplemented` or `fail`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::NonStrict => "non-strict",
            Self::Informational => "informational",
            Self::Unimplemented => "unimplemented",
            Self::Fail => "fail",
        }
    }

    // How bad a verdict is when a case earns several: a later verdict replaces an earlier one only when it is worse.
    pub(crate) fn severity(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Informational => 1,
            Self::Unimplemented => 2,
            Self::NonStrict => 3,
            Self::Fail => 4,
        }
    }
}

impl fmt::Display for VerdictKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::{Verdict, VerdictKind};
    use crate::Reason;

    #[test]
    fn kinds_and_reasons() {
        let cases = [
            (Verdict::Pass, VerdictKind::Pass, "pass"),
            (
                Verdict::non_strict("a"),
                VerdictKind::NonStrict,
                "non-strict",
            ),
            (
                Verdict::informational("b"),
                VerdictKind::Informational,
                "informational",
            ),
            (
                Verdict::Unimplemented(Reason::new("c")),
                VerdictKind::Unimplemented,
                "unimplemented",
            ),
            (Verdict::fail("d"), VerdictKind::Fail, "fail"),
        ];
        for (verdict, kind, name) in cases {
            assert_eq!(verdict.kind(), kind);
            assert_eq!(kind.to_string(), name);
            assert_eq!(verdict.reason().is_some(), kind != VerdictKind::Pass);
            let wrapped = verdict.map_reason(|reason| Reason::new("outer").with_nested(reason));
            assert_eq!(wrapped.kind(), kind);
            if let Some(reason) = wrapped.reason() {
                assert_eq!(reason.subject(), "outer");
            }
        }
    }

    #[test]
    fn keeps_the_worse_verdict() {
        assert_eq!(
            Verdict::Pass.worse(Verdict::non_strict("a")),
            Verdict::non_strict("a")
        );
        assert_eq!(
            Verdict::non_strict("a").worse(Verdict::non_strict("b")),
            Verdict::non_strict("a")
        );
        assert_eq!(
            Verdict::fail("a").worse(Verdict::non_strict("b")),
            Verdict::fail("a")
        );
        assert_eq!(
            Verdict::informational("a").worse(Verdict::Pass),
            Verdict::informational("a")
        );
        assert_eq!(
            Verdict::Unimplemented(Reason::new("a")).worse(Verdict::fail("b")),
            Verdict::fail("b")
        );
    }
}
