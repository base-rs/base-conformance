// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The comparison of a runner's report with upstream's, by origin.

use super::{Disagreement, UpstreamVerdict, VERSION};
use crate::{Reason, Role, VerdictKind};
use serde_json::Value as Json;

/// What the ported cases of an upstream case, by upstream's identifier, accept against a target of the role.
pub(super) type Describe<'a> = &'a dyn Fn(Role, &str) -> String;

/// The kind of the verdict named `name` in a report.
fn kind(name: &str) -> Option<VerdictKind> {
    [
        VerdictKind::Pass,
        VerdictKind::NonStrict,
        VerdictKind::Informational,
        VerdictKind::Unimplemented,
        VerdictKind::Fail,
    ]
    .into_iter()
    .find(|kind| kind.name() == name)
}

/// The ported cases of one upstream case: upstream's identifier, and the worst of their verdicts, `None` while none applied.
struct Ported {
    identifier: String,
    verdict: Option<VerdictKind>,
}

/// Checks that `header`, the first record of a report, is the header of a whole run of `suite` in this version of the report, returning the role of the target it ran against.
fn check_header(suite: &str, header: Option<&Json>) -> Result<Role, Reason> {
    let problem = || {
        Reason::new("the report's header").with_expected(format!(
            "a `run` record of the suite `{suite}`, version {VERSION}, against a server or a client"
        ))
    };
    let header = header.ok_or_else(|| problem().with_observed("an empty report"))?;
    let role = [Role::Server, Role::Client]
        .into_iter()
        .find(|role| header["target"]["role"] == role.name());
    let role = role
        .filter(|_| {
            header["record"] == "run" && header["suite"] == suite && header["version"] == VERSION
        })
        .ok_or_else(|| problem().with_observed(header))?;
    if header["partial"] == true {
        return Err(Reason::new(
            "the report is partial: only the cases named by `--case` ran, so it is not evidence to compare",
        ));
    }
    Ok(role)
}

/// The verdicts of the cases in `report`, a runner's JSON Lines report of `suite`, that were ported from `upstream`, by upstream's identifier in the order each first appears, the worst of them for an upstream case ported as several.
/// The role of the report's target comes first.
fn ported(suite: &str, upstream: &str, report: &str) -> Result<(Role, Vec<Ported>), Reason> {
    let mut ported: Vec<Ported> = Vec::new();
    let mut role = Role::Server;
    if report.is_empty() {
        check_header(suite, None)?;
    }
    for (index, line) in report.lines().enumerate() {
        let problem = || Reason::new(format!("report line {}", index + 1));
        let record: Json =
            serde_json::from_str(line).map_err(|error| problem().with_observed(error))?;
        if index == 0 {
            role = check_header(suite, Some(&record))?;
            continue;
        }
        let origin = &record["origin"];
        if record["record"] != "case"
            || origin["kind"] != "upstream"
            || origin["upstream"] != upstream
        {
            continue;
        }
        let identifier = origin["identifier"].as_str().unwrap_or_default();
        let verdict = match record["verdict"]["kind"].as_str() {
            None => None,
            Some(name) => Some(
                kind(name)
                    .ok_or_else(|| problem().with_expected("a verdict").with_observed(name))?,
            ),
        };
        match ported
            .iter_mut()
            .find(|ported| ported.identifier == identifier)
        {
            Some(ported) => {
                ported.verdict = match (ported.verdict, verdict) {
                    (Some(earlier), Some(later)) if later.severity() <= earlier.severity() => {
                        Some(earlier)
                    }
                    (earlier, later) => later.or(earlier),
                }
            }
            None => ported.push(Ported {
                identifier: identifier.to_owned(),
                verdict,
            }),
        }
    }
    Ok((role, ported))
}

/// Every case on which `report`, a report of `suite`, and upstream's `verdicts` disagree, upstream's cases in their order, then the ported cases upstream's report does not have. `accepts` describes what the ported cases of an upstream case for the report's role accept, when the suite compares that.
pub(super) fn compare(
    suite: &str,
    upstream: &str,
    report: &str,
    verdicts: &[UpstreamVerdict],
    accepts: Option<Describe<'_>>,
) -> Result<Vec<Disagreement>, Reason> {
    let (role, ported) = ported(suite, upstream, report)?;
    let mut disagreements = Vec::new();
    for verdict in verdicts {
        let ours = ported
            .iter()
            .find(|ported| ported.identifier == verdict.identifier)
            .and_then(|ported| ported.verdict);
        let accepts = accepts
            .zip(verdict.accepts.as_ref())
            .map(|(describe, theirs)| (describe(role, &verdict.identifier), theirs.clone()))
            .filter(|(ours, theirs)| ours != theirs);
        if ours != Some(verdict.verdict) || accepts.is_some() {
            disagreements.push(Disagreement {
                identifier: verdict.identifier.clone(),
                ours,
                upstream: Some(verdict.verdict),
                accepts,
            });
        }
    }
    disagreements.extend(
        ported
            .into_iter()
            .filter(|ported| {
                !verdicts
                    .iter()
                    .any(|verdict| verdict.identifier == ported.identifier)
            })
            .map(|ported| Disagreement {
                identifier: ported.identifier,
                ours: ported.verdict,
                upstream: None,
                accepts: None,
            }),
    );
    Ok(disagreements)
}
