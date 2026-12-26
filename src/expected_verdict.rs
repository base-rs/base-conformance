// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::VerdictKind;
use std::borrow::Cow;

/// A verdict other than a pass that an implementation expects for one case, with its reason.
///
/// A suite macro's `expect` entries are `name: non_strict("reason")` or `name: failing("reason")`:
///
/// ```
/// let entry = base_conformance::__expected_verdict!(answers_size: non_strict("answers SIZE? late"));
/// assert_eq!(entry, base_conformance::ExpectedVerdict::non_strict("answers_size", "answers SIZE? late"));
/// ```
///
/// An entry cannot mark a case unimplemented. An implementation says it does not support a feature by not declaring it, so the macro refuses the entry:
///
/// ```compile_fail
/// let entry = base_conformance::__expected_verdict!(upper_case: unimplemented("no upper case"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedVerdict {
    /// The case's identifier.
    pub case: Cow<'static, str>,
    /// The verdict expected: non-strict or fail.
    pub verdict: VerdictKind,
    /// Why, recorded where the deviation from strict grading is made.
    pub reason: Cow<'static, str>,
}

impl ExpectedVerdict {
    /// The case named `case` is expected to be non-strict, for `reason`.
    pub fn non_strict(
        case: impl Into<Cow<'static, str>>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            case: case.into(),
            verdict: VerdictKind::NonStrict,
            reason: reason.into(),
        }
    }

    /// The case named `case` is expected to fail, for `reason`.
    pub fn failing(
        case: impl Into<Cow<'static, str>>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            case: case.into(),
            verdict: VerdictKind::Fail,
            reason: reason.into(),
        }
    }
}
