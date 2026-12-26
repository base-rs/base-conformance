// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's expectations file: the verdicts other than a pass an implementation expects, each with its reason, as the suite macros' `expect` entries give them.
//!
//! ```json
//! {"answers_size": {"non_strict": "answers SIZE? late"}, "echoes_a_line": {"failing": "reverses each line"}}
//! ```

use crate::{ExpectedVerdict, Reason};
use serde_json::Value as Json;
use std::fs;
use std::path::Path;

fn entry(case: &str, entry: &Json) -> Result<ExpectedVerdict, Reason> {
    let invalid = || {
        Reason::new(format!("`{case}`"))
            .with_expected("{\"non_strict\": \"reason\"} or {\"failing\": \"reason\"}")
            .with_observed(entry)
    };
    let (verdict, reason) = entry
        .as_object()
        .filter(|entry| entry.len() == 1)
        .and_then(|entry| entry.iter().next())
        .and_then(|(verdict, reason)| Some((verdict.as_str(), reason.as_str()?)))
        .ok_or_else(invalid)?;
    match verdict {
        "non_strict" => Ok(ExpectedVerdict::non_strict(
            case.to_owned(),
            reason.to_owned(),
        )),
        "failing" => Ok(ExpectedVerdict::failing(case.to_owned(), reason.to_owned())),
        "unimplemented" => Err(Reason::new(format!(
            "`{case}` cannot be listed as unimplemented: an implementation says it does not support a feature by not declaring it"
        ))),
        _ => Err(invalid()),
    }
}

/// Reads the expectations file at `path`.
pub(super) fn read(path: &Path) -> Result<Vec<ExpectedVerdict>, Reason> {
    let subject = format!("the expectations in {}", path.display());
    let json: Json = fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .map_err(|error| Reason::new(subject.clone()).with_observed(error))?;
    let entries = json.as_object().ok_or_else(|| {
        Reason::new(subject).with_expected("an object of expected verdicts by case")
    })?;
    entries
        .iter()
        .map(|(case, value)| entry(case, value))
        .collect()
}
