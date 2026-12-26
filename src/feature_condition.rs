// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

/// The feature a case needs, or checks is declined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureCondition<F> {
    /// The case runs only when the implementation declares the feature.
    Requires(F),
    /// The case checks the feature is declined, and runs only when the implementation does not declare it.
    Undeclared(F),
}
