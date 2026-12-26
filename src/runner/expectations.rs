// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's expectations file: the verdicts other than a pass an implementation expects, each with its reason, as the suite macros' `expect` entries give them, by the role the implementation plays, since a case is named by its role and identifier. Either role may be left out.
//!
//! ```json
//! {
//!   "server": {"answers_size": {"non_strict": "answers SIZE? late"}, "echoes_a_line": {"failing": "reverses each line"}},
//!   "client": {"echoes_a_line": {"failing": "reverses each line"}}
//! }
//! ```

use crate::{ExpectedVerdict, Reason, Role};
use serde::de::{self, Deserialize, Deserializer, MapAccess};
use serde_json::Value as Json;
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::Path;

/// An object's entries in their order, with any key given twice, which a map of them would collapse to its last entry: the file's roles, each of a role's cases.
struct Entries<V>(Vec<(String, V)>);

/// What an object of entries holds, as a reading error says it expected.
trait Held {
    const DESCRIPTION: &'static str;
}

/// A case's entry.
impl Held for Json {
    const DESCRIPTION: &'static str = "an object of expected verdicts by case";
}

/// A role's cases.
impl Held for Entries<Json> {
    const DESCRIPTION: &'static str = "an object of expected verdicts by role";
}

impl<'de, V: Deserialize<'de> + Held> Deserialize<'de> for Entries<V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor<V>(std::marker::PhantomData<V>);

        impl<'de, V: Deserialize<'de> + Held> de::Visitor<'de> for Visitor<V> {
            type Value = Entries<V>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(V::DESCRIPTION)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries<V>, A::Error> {
                let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0));
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(Visitor(std::marker::PhantomData))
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

/// Reads the expectations file at `path`: each role's expected verdicts, for the roles it lists.
pub(super) fn read(path: &Path) -> Result<Vec<(Role, Vec<ExpectedVerdict>)>, Reason> {
    let Entries::<Entries<Json>>(roles) = fs::read_to_string(path)
        .map_err(|error| error.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string()))
        .map_err(|error| {
            Reason::new(format!("the expectations in {}", path.display())).with_observed(error)
        })?;
    let mut read: Vec<(Role, Vec<ExpectedVerdict>)> = Vec::with_capacity(roles.len());
    for (name, Entries(entries)) in roles {
        let role = [Role::Server, Role::Client]
            .into_iter()
            .find(|role| role.name() == name)
            .ok_or_else(|| {
                Reason::new(format!("`{name}` in the expectations"))
                    .with_expected("`server` or `client`")
            })?;
        if read.iter().any(|(listed, _)| *listed == role) {
            return Err(Reason::new(format!(
                "`{role}` is listed more than once in the expectations"
            )));
        }
        let mut listed = HashSet::with_capacity(entries.len());
        let entries = entries
            .iter()
            .map(|(case, value)| {
                if listed.insert(case.as_str()) {
                    entry(case, value)
                } else {
                    Err(Reason::new(format!(
                        "`{case}` is listed more than once for a {role}"
                    )))
                }
            })
            .collect::<Result<_, _>>()?;
        read.push((role, entries));
    }
    Ok(read)
}
