// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's `list` command: each case with its reference, steps and accepted alternatives, without running it.

use crate::counted::Counted;
use crate::{Body, Case, Feature, FeatureCondition, Otherwise, Protocol, Step};

fn otherwise<P: Protocol>(step: &Step<P>) -> String {
    match step {
        Step::Expect(expect) | Step::Report(expect) => match &expect.otherwise {
            Otherwise::Requirement => String::new(),
            Otherwise::Continue => ", otherwise continuing".to_owned(),
            Otherwise::End(verdict) => format!(", otherwise ending with {}", verdict.kind()),
        },
        _ => String::new(),
    }
}

/// Lists `cases`, counting the fallback cases, which are listed with the reason the model cannot express them.
pub(super) fn list<P: Protocol>(cases: &[Case<P>]) -> String {
    let mut listing = String::new();
    let mut fallback_count = 0;
    for case in cases {
        let metadata = case.metadata();
        let condition = match metadata.feature {
            Some(FeatureCondition::Requires(feature)) => format!(", needing {}", feature.name()),
            Some(FeatureCondition::Undeclared(feature)) => {
                format!(", when {} is not declared", feature.name())
            }
            None => String::new(),
        };
        listing.push_str(&format!(
            "{}\n  {} case{condition}\n",
            metadata.heading(),
            metadata.role
        ));
        if let Some(reference) = &metadata.reference {
            listing.push_str(&format!("  {}: {}\n", reference.level, reference.text));
        }
        match case.body() {
            Body::Steps(steps) => {
                for (index, step) in steps.iter().enumerate() {
                    listing.push_str(&format!("  {}. {step}{}\n", index + 1, otherwise(step)));
                }
            }
            Body::Function(function) => {
                fallback_count += 1;
                listing.push_str(&format!(
                    "  a function over the session: {}\n",
                    function.reason()
                ));
            }
        }
        listing.push('\n');
    }
    listing.push_str(&format!(
        "{}, {} over the session\n",
        Counted(cases.len(), "case", "cases"),
        Counted(
            fallback_count,
            "written as a function",
            "written as functions"
        )
    ));
    listing
}
