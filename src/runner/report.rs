// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The runner's records: the JSON Lines report, its summary, and JUnit XML.

use super::configuration::{Configuration, Routed, Target};
use crate::counted::Counted;
use crate::export::node::{self, Node};
use crate::{ExpectedVerdict, Feature, Metadata, Reason, Verdict, VerdictKind};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The version of the report's records, which changes whenever their form does.
pub const VERSION: u64 = 3;

/// The JSON Schema of the report's records, `schema/report.json`, which refers to the export's schema, [`export::SCHEMA`](crate::export::SCHEMA), for what the two share.
pub const SCHEMA: &str = include_str!("../../schema/report.json");

/// One case's result in a run.
pub(super) struct CaseResult<F> {
    pub(super) metadata: Metadata<F>,
    /// The verdict, or `None` when the case does not apply.
    pub(super) verdict: Option<Verdict>,
    pub(super) not_applicable: Option<Reason>,
    pub(super) expected: Option<ExpectedVerdict>,
    /// Why the verdict was not the one expected.
    pub(super) unexpected: Option<Reason>,
    pub(super) duration: Option<Duration>,
    /// The case's transcript, kept for the JUnit report when its verdict was unexpected.
    pub(super) transcript: Option<String>,
    pub(super) transcript_path: Option<PathBuf>,
}

/// The report's file, to which each record is written as its case finishes, so that a run that stops partway keeps what it found. A write that fails, or another failure that ends the run, is kept, and the report is written no more, so that the run stops and gives it, and any later check gives it again.
pub(super) struct ReportFile {
    file: File,
    failure: Option<Reason>,
}

impl ReportFile {
    pub(super) fn create(path: &Path) -> Result<Self, Reason> {
        File::create(path)
            .map(|file| Self {
                file,
                failure: None,
            })
            .map_err(|error| Reason::new("writing the report").with_observed(error))
    }

    /// Writes `record`, unless a write has failed.
    pub(super) fn write(&mut self, record: &str) {
        if self.failure.is_none() {
            self.failure = self
                .file
                .write_all(record.as_bytes())
                .map_err(|error| Reason::new("writing the report").with_observed(error))
                .err();
        }
    }

    /// Stops the report for `reason`, a failure that ends the run, such as a transcript's, unless a write has already failed: nothing more is written, and every later check gives it.
    pub(super) fn stop(&mut self, reason: Reason) {
        self.failure.get_or_insert(reason);
    }

    /// Whether a write has failed, or the run has been stopped.
    pub(super) fn failed(&self) -> bool {
        self.failure.is_some()
    }

    /// The failure that stopped the report, if one did.
    pub(super) fn check(&self) -> Result<(), Reason> {
        self.failure.clone().map_or(Ok(()), Err)
    }
}

fn line(node: &Node<'_, ()>) -> String {
    let mut line = serde_json::to_string(node).expect("a report record serialises");
    line.push('\n');
    line
}

/// The report's first record: the suite, the target, the declared features, and whether the run was filtered, in which case the report is partial and not evidence.
pub(super) fn header(suite: &str, configuration: &Configuration, features: &[&str]) -> String {
    let target = match &configuration.target {
        Target::Server { url, addresses } => Node::Map(vec![
            ("role", Node::text("server")),
            ("url", Node::text(url.to_string())),
            (
                "addresses",
                Node::Array(
                    addresses
                        .iter()
                        .map(|address| Node::text(address.to_string()))
                        .collect(),
                ),
            ),
        ]),
        Target::Client {
            routed: Some(Routed { url, routing }),
            ..
        } => Node::Map(vec![
            ("role", Node::text("client")),
            ("url", Node::text(url)),
            ("routing", Node::text(routing)),
        ]),
        Target::Client {
            command,
            routed: None,
        } => Node::Map(vec![
            ("role", Node::text("client")),
            (
                "command",
                Node::Array(command.iter().map(Node::text).collect()),
            ),
        ]),
    };
    line(&Node::Map(vec![
        ("record", Node::text("run")),
        ("version", Node::Unsigned(VERSION)),
        ("suite", Node::text(suite)),
        ("target", target),
        ("tls", Node::Bool(configuration.tls)),
        (
            "features",
            Node::Array(
                features
                    .iter()
                    .map(|&feature| Node::text(feature))
                    .collect(),
            ),
        ),
        ("partial", Node::Bool(!configuration.cases.is_empty())),
        (
            "cases",
            Node::Array(configuration.cases.iter().map(Node::text).collect()),
        ),
    ]))
}

/// One case's record.
fn optional_reason(reason: Option<&Reason>) -> Node<'_, ()> {
    reason.map_or(Node::Null, node::reason)
}

pub(super) fn record<F: Feature>(suite: &str, result: &CaseResult<F>) -> String {
    let mut entries = vec![("record", Node::text("case")), ("suite", Node::text(suite))];
    entries.extend(node::metadata(&result.metadata));

    let expected = result.expected.as_ref().map_or(Node::Null, |entry| {
        Node::Map(vec![
            ("kind", Node::text(entry.verdict.name())),
            ("reason", Node::text(&*entry.reason)),
        ])
    });
    entries.extend([
        (
            "verdict",
            result.verdict.as_ref().map_or(Node::Null, node::verdict),
        ),
        (
            "not_applicable",
            optional_reason(result.not_applicable.as_ref()),
        ),
        ("expected", expected),
        ("unexpected", optional_reason(result.unexpected.as_ref())),
        (
            "duration_seconds",
            result
                .duration
                .map_or(Node::Null, |duration| Node::Float(duration.as_secs_f64())),
        ),
        (
            "transcript",
            result
                .transcript_path
                .as_ref()
                .map_or(Node::Null, |path| Node::text(path.display().to_string())),
        ),
    ]);
    line(&Node::Map(entries))
}

/// Counts the results of a run against `target` by verdict, lists every unexpected verdict, and says when the run was partial.
pub(super) fn summary<F>(
    suite: &str,
    target: &Target,
    results: &[CaseResult<F>],
    partial: bool,
) -> String {
    let count = |kind: Option<VerdictKind>| {
        results
            .iter()
            .filter(|result| result.verdict.as_ref().map(Verdict::kind) == kind)
            .count()
    };
    let kinds = [
        VerdictKind::Pass,
        VerdictKind::NonStrict,
        VerdictKind::Informational,
        VerdictKind::Unimplemented,
        VerdictKind::Fail,
    ];
    let mut counts: Vec<String> = kinds
        .iter()
        .map(|&kind| format!("{}: {}", kind.name(), count(Some(kind))))
        .collect();
    counts.push(format!("not applicable: {}", count(None)));
    let unexpected: Vec<&CaseResult<F>> = results
        .iter()
        .filter(|result| result.unexpected.is_some())
        .collect();
    let against = match target {
        Target::Server { url, .. } => format!("the server at {url}"),
        Target::Client {
            routed: Some(Routed { url, .. }),
            ..
        } => format!("a client connecting to {url}"),
        Target::Client { routed: None, .. } => "a client".to_owned(),
    };
    let mut summary = format!(
        "{suite}: {} against {against}\n{}\n{} unexpected\n",
        Counted(results.len(), "case", "cases"),
        counts.join(", "),
        unexpected.len()
    );
    for result in unexpected {
        let reason = result
            .unexpected
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        summary.push_str(&format!("\n{}: {reason}\n", result.metadata.identifier));
    }
    if partial {
        summary.push_str(
            "\npartial: only the cases named by `--case` ran, so the report is not evidence\n",
        );
    }
    summary
}

/// `text` as XML character data or an attribute's value. XML 1.0 has no form at all for most control characters, not even a reference, so they are written as Rust writes them escaped, as reasons write the bytes an implementation sent.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\t' | '\n' | '\r' => escaped.push(character),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                escaped.extend(character.escape_unicode())
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

/// The results of a run against `target` as JUnit XML, as h2spec writes it: an unexpected verdict is a failure, with its reason and transcript, and otherwise a case that did not run is skipped. A server's URL, or that of the suite's listener for a client it routes, is the test suite's `url` property.
pub(super) fn junit<F>(suite: &str, target: &Target, results: &[CaseResult<F>]) -> String {
    let failure_count = results
        .iter()
        .filter(|result| result.unexpected.is_some())
        .count();
    let skipped_count = results
        .iter()
        .filter(|result| result.unexpected.is_none() && result.duration.is_none())
        .count();
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failure_count}\" skipped=\"{skipped_count}\">\n",
        escape(suite),
        results.len()
    );
    let url = match target {
        Target::Server { url, .. } => Some(url.to_string()),
        Target::Client { .. } => target.routed().map(|routed| routed.url.clone()),
    };
    if let Some(url) = url {
        xml.push_str(&format!(
            "    <properties>\n      <property name=\"url\" value=\"{}\"/>\n    </properties>\n",
            escape(&url)
        ));
    }
    for result in results {
        let time = result
            .duration
            .map(|duration| format!(" time=\"{:.6}\"", duration.as_secs_f64()))
            .unwrap_or_default();
        xml.push_str(&format!(
            "    <testcase name=\"{}\" classname=\"{}.{}\"{time}",
            escape(&result.metadata.identifier),
            escape(suite),
            result.metadata.role
        ));
        let skipped = result
            .verdict
            .as_ref()
            .and_then(Verdict::reason)
            .filter(|_| result.duration.is_none())
            .or(result.not_applicable.as_ref());
        match (&result.unexpected, skipped) {
            (Some(reason), _) => {
                let message = reason.subject();
                let transcript = result.transcript.as_deref().unwrap_or_default();
                xml.push_str(&format!(">\n      <failure message=\"{}\">{}\n\ntranscript:\n{}</failure>\n    </testcase>\n", escape(message), escape(&reason.to_string()), escape(transcript)));
            }
            (None, Some(reason)) => xml.push_str(&format!(
                ">\n      <skipped message=\"{}\"/>\n    </testcase>\n",
                escape(&reason.to_string())
            )),
            (None, None) => xml.push_str("/>\n"),
        }
    }
    xml.push_str("  </testsuite>\n</testsuites>\n");
    xml
}

#[cfg(test)]
mod tests {
    use super::escape;

    #[test]
    fn escapes_what_xml_cannot_hold() {
        assert_eq!(
            escape("a\u{1}b\t\n\r<&>\"\u{fffe}\u{ffff}\u{1b}é"),
            "a\\u{1}b\t\n\r&lt;&amp;&gt;&quot;\\u{fffe}\\u{ffff}\\u{1b}é"
        );
    }
}
