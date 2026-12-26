// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The comparison of a runner's report with upstream's, by origin.

use super::{Disagreement, UpstreamVerdict};
use crate::{Reason, VerdictKind};
use serde_json::Value as Json;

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

/// The verdicts of the cases in `report`, a runner's JSON Lines report, that were ported from `upstream`, by upstream's identifier: `None` for a case that did not apply.
fn ported(upstream: &str, report: &str) -> Result<Vec<(String, Option<VerdictKind>)>, Reason> {
    let mut ported = Vec::new();
    for (index, line) in report.lines().enumerate() {
        let record: Json = serde_json::from_str(line).map_err(|error| {
            Reason::new(format!("report line {}", index + 1)).with_observed(error)
        })?;
        if record["record"] == "run" && record["partial"] == true {
            return Err(Reason::new(
                "the report is partial: only the cases named by `--case` ran, so it is not evidence to compare",
            ));
        }
        let origin = &record["origin"];
        if record["record"] != "case"
            || origin["kind"] != "upstream"
            || origin["upstream"] != upstream
        {
            continue;
        }
        let identifier = origin["identifier"].as_str().unwrap_or_default().to_owned();
        let verdict = match record["verdict"]["kind"].as_str() {
            None => None,
            Some(name) => Some(kind(name).ok_or_else(|| {
                Reason::new(format!("report line {}", index + 1))
                    .with_expected("a verdict")
                    .with_observed(name)
            })?),
        };
        ported.push((identifier, verdict));
    }
    Ok(ported)
}

/// Every case on which `report` and upstream's `verdicts` disagree: upstream's cases in their order, then the ported cases upstream's report does not have.
pub(super) fn compare(
    upstream: &str,
    report: &str,
    verdicts: &[UpstreamVerdict],
) -> Result<Vec<Disagreement>, Reason> {
    let ported = ported(upstream, report)?;
    let ours = |identifier: &str| {
        ported
            .iter()
            .find(|(ported, _)| ported == identifier)
            .and_then(|(_, verdict)| *verdict)
    };
    let mut disagreements: Vec<Disagreement> = verdicts
        .iter()
        .filter(|verdict| ours(&verdict.identifier) != Some(verdict.verdict))
        .map(|verdict| Disagreement {
            identifier: verdict.identifier.clone(),
            ours: ours(&verdict.identifier),
            upstream: Some(verdict.verdict),
        })
        .collect();
    disagreements.extend(
        ported
            .iter()
            .filter(|(identifier, _)| {
                !verdicts
                    .iter()
                    .any(|verdict| verdict.identifier == *identifier)
            })
            .map(|(identifier, verdict)| Disagreement {
                identifier: identifier.clone(),
                ours: *verdict,
                upstream: None,
            }),
    );
    Ok(disagreements)
}
