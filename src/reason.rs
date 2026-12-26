// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use std::borrow::Cow;
use std::fmt;

/// Why a case did not pass, nested as sus's expectations are: the case, the step that failed, the expectation within it, and any sub-expectation, each with what was expected and what was observed.
///
/// A reason displays as an indented tree, one line per reason:
///
/// ```text
/// fragmented_ping (Autobahn 5.1, RFC 6455 §5.5)
///   step 3: expect a close by the peer
///     close code: expected one of [1002], observed 1000
///   Autobahn's grade: WRONG CODE
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    subject: Cow<'static, str>,
    expected: Option<String>,
    observed: Option<String>,
    upstream_grade: Option<Cow<'static, str>>,
    nested: Vec<Reason>,
}

impl Reason {
    /// A reason about `subject`, such as `close code` or `step 3: expect a close by the peer`.
    pub fn new(subject: impl Into<Cow<'static, str>>) -> Self {
        Self {
            subject: subject.into(),
            expected: None,
            observed: None,
            upstream_grade: None,
            nested: Vec::new(),
        }
    }

    /// Records what was expected.
    pub fn with_expected(mut self, expected: impl fmt::Display) -> Self {
        self.expected = Some(expected.to_string());
        self
    }

    /// Records what was observed.
    pub fn with_observed(mut self, observed: impl fmt::Display) -> Self {
        self.observed = Some(observed.to_string());
        self
    }

    /// Records the grade the case's upstream gives this failure, such as Autobahn's `WRONG CODE` or `UNCLEAN`. The interpreter names it beneath the case of a ported case, as "Autobahn's grade: WRONG CODE".
    pub fn with_upstream_grade(mut self, grade: impl Into<Cow<'static, str>>) -> Self {
        self.upstream_grade = Some(grade.into());
        self
    }

    /// Adds a nested reason beneath this one.
    pub fn with_nested(mut self, reason: Reason) -> Self {
        self.nested.push(reason);
        self
    }

    /// Adds a nested reason beneath this one.
    pub fn push(&mut self, reason: Reason) {
        self.nested.push(reason);
    }

    /// What the reason is about.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// What was expected, if recorded.
    pub fn expected(&self) -> Option<&str> {
        self.expected.as_deref()
    }

    /// What was observed, if recorded.
    pub fn observed(&self) -> Option<&str> {
        self.observed.as_deref()
    }

    /// The upstream grade recorded on this reason itself.
    pub fn upstream_grade(&self) -> Option<&str> {
        self.upstream_grade.as_deref()
    }

    /// The reasons nested beneath this one.
    pub fn nested(&self) -> &[Reason] {
        &self.nested
    }

    /// The first upstream grade recorded on this reason or any reason nested beneath it, depth first.
    pub fn find_upstream_grade(&self) -> Option<&str> {
        self.upstream_grade()
            .or_else(|| self.nested.iter().find_map(Reason::find_upstream_grade))
    }

    fn render(&self, output: &mut String, depth: usize) {
        if depth > 0 {
            output.push('\n');
        }
        output.extend(std::iter::repeat_n(' ', depth * 2));
        output.push_str(&self.subject);
        match (&self.expected, &self.observed) {
            (Some(expected), Some(observed)) => {
                output.push_str(&format!(": expected {expected}, observed {observed}"))
            }
            (Some(expected), None) => output.push_str(&format!(": expected {expected}")),
            (None, Some(observed)) => output.push_str(&format!(": observed {observed}")),
            (None, None) => {}
        }
        for reason in &self.nested {
            reason.render(output, depth + 1);
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut output = String::new();
        self.render(&mut output, 0);
        formatter.write_str(&output)
    }
}

#[cfg(test)]
mod tests {
    use super::Reason;

    #[test]
    fn displays_a_nested_tree() {
        let reason = Reason::new("fragmented_ping (Autobahn 5.1, RFC 6455 §5.5)")
            .with_nested(
                Reason::new("step 3: expect a close by the peer").with_nested(
                    Reason::new("close code")
                        .with_expected("one of [1002]")
                        .with_observed(1000)
                        .with_upstream_grade("WRONG CODE"),
                ),
            )
            .with_nested(Reason::new("expected only").with_expected("x"))
            .with_nested(Reason::new("observed only").with_observed("y"));
        assert_eq!(
            reason.to_string(),
            "fragmented_ping (Autobahn 5.1, RFC 6455 §5.5)\n  step 3: expect a close by the peer\n    close code: expected one of [1002], observed 1000\n  expected only: expected x\n  observed only: observed y"
        );
        assert_eq!(reason.find_upstream_grade(), Some("WRONG CODE"));
        assert_eq!(reason.upstream_grade(), None);
        assert_eq!(reason.nested().len(), 3);
        let close = &reason.nested()[0].nested()[0];
        assert_eq!(
            (close.subject(), close.expected(), close.observed()),
            ("close code", Some("one of [1002]"), Some("1000"))
        );
    }

    #[test]
    fn pushes_nested_reasons() {
        let mut reason = Reason::new("outer");
        reason.push(Reason::new("inner"));
        assert_eq!(reason.to_string(), "outer\n  inner");
        assert_eq!(reason.find_upstream_grade(), None);
    }
}
