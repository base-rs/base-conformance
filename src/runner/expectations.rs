// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's expectations file: the verdicts other than a pass an implementation expects, each with its reason, as the suite macros' `expect` entries give them, naming cases of the run's role.
//!
//! ```json
//! {"answers_size": {"non_strict": "answers SIZE? late"}, "echoes_a_line": {"failing": "reverses each line"}}
//! ```

use crate::{ExpectedVerdict, Reason};
use serde::de::{self, Deserialize, Deserializer, MapAccess};
use serde_json::Value as Json;
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::Path;

/// The file's entries in their order, with any case listed twice, which a map of them would collapse to its last entry.
struct Entries(Vec<(String, Json)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl<'de> de::Visitor<'de> for Visitor {
            type Value = Entries;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object of expected verdicts by case")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0));
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(Visitor)
    }
}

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
    let Entries(entries) = fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .map_err(|error| {
            Reason::new(format!("the expectations in {}", path.display())).with_observed(error)
        })?;
    let mut listed = HashSet::with_capacity(entries.len());
    entries
        .iter()
        .map(|(case, value)| {
            if listed.insert(case.as_str()) {
                entry(case, value)
            } else {
                Err(Reason::new(format!("`{case}` is listed more than once")))
            }
        })
        .collect()
}
