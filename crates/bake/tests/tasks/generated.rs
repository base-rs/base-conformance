// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A suite built on a generated case list, and an implementation running it: each vendored file is a named test of the implementation, with the file's contents compiled into the suite, and the suite's own self-test checks the list against its directory.

use crate::fixture::{Upstream, call, declaration, package};
use std::path::Path;
use std::process::{Command, Output};

const SUITE: &str = r#"
#[doc(hidden)]
pub use base_conformance as __base_conformance;
use base_conformance::*;

pub mod stories;

#[derive(Debug)]
pub enum Lines {}

#[derive(Debug)]
pub struct Line;

impl std::fmt::Display for Line {
	fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		formatter.write_str("a line")
	}
}

impl Pattern<Lines> for Line {
	type State = ();

	fn observe(&self, _: &mut (), _: &Event<Lines>, _: &Captures) -> Progress {
		Progress::Pending
	}
}

impl Protocol for Lines {
	const NAME: &'static str = "lines";
	const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
	type Feature = NoFeature;
	type Handshake = ();
	type Frame = ();
	type Observation = ();
	type Report = ();
	type Pattern = Line;

	fn handshake(_: &(), _: Role, _: &[NoFeature]) -> Vec<Step<Self>> {
		Vec::new()
	}
}

/// A story passes when its file is one.
pub fn story(file: CorpusFile) -> Case<Lines> {
	Case::server(file.identifier).origin(Origin::upstream("stories", file.path)).function("reads the file", move |_| {
		if file.contents.starts_with("story") { Verdict::Pass } else { Verdict::Fail(Reason::new(file.path)) }
	})
}

#[doc(hidden)]
#[macro_export]
macro_rules! __cases {
	($($mode:tt)*) => {
		$crate::__stories_corpus! { ($crate::__base_conformance::expand_cases) ($($mode)*) protocol: $crate::Lines; }
	};
}

#[macro_export]
macro_rules! tests {
	(run: $($run:tt)::+) => {
		$crate::__cases! { tests { run: $($run)::+, features: [], expect: {} } }
	};
}

pub fn cases() -> Vec<Case<Lines>> {
	__cases!(list)
}
"#;

const IMPLEMENTATION: &str = r#"
use base_conformance::*;
use suite::Lines;

struct Nothing;

impl Exchange<Lines> for Nothing {
	fn connect(&mut self, _: &mut Transcript<Lines>) -> Result<(), Reason> {
		Ok(())
	}
	fn send(&mut self, _: &Transmission<Lines>, _: &Captures, _: &mut Transcript<Lines>) -> Result<(), SendError> {
		Ok(())
	}
	fn close_sending(&mut self, _: &mut Transcript<Lines>) -> Result<(), Reason> {
		Ok(())
	}
	fn wait(&mut self, _: std::time::Duration) {}
	fn deadline(&self, _: std::time::Duration) -> Deadline {
		Deadline::none()
	}
	fn receive(&mut self, _: &Deadline, _: &mut Transcript<Lines>) -> Option<Event<Lines>> {
		None
	}
}

fn run(run: CaseRun<Lines>) -> Completed<Lines> {
	run.run(&mut Nothing)
}

mod conformance {
	suite::tests!(run: super::run);
}

#[test]
fn lists_the_corpus() {
	let cases: Vec<Case<Lines>> = suite::__cases!(list);
	let identifiers: Vec<&str> = cases.iter().map(|case| case.identifier()).collect();
	assert_eq!(identifiers, suite::cases().iter().map(|case| case.identifier()).collect::<Vec<_>>());
	assert_eq!(identifiers, ["a_story_00", "a_story_01", "b_story_00"]);
	assert_eq!(suite::stories::FILES[1].contents, "story a1\n");
	assert_eq!(cases[1].metadata().origin, Origin::upstream("stories", "a/story_01.txt"));
}
"#;

/// Runs `cargo test` in the workspace at `root`, with only the environment a build needs, so that an instrumented run of these tests does not instrument it.
fn cargo_test(root: &Path, arguments: &[&str]) -> Output {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env_clear()
        .args(["test", "--offline", "--quiet"])
        .args(arguments);
    for name in ["PATH", "HOME", "CARGO_HOME", "RUSTUP_HOME"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.output().unwrap()
}

#[test]
fn runs_each_vendored_file_as_a_named_test() {
    let root = tempfile::tempdir().unwrap();
    let upstream = Upstream::new(root.path());
    let base_conformance = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    std::fs::write(
        root.path().join("Cargo.toml"),
        "[workspace]\nmembers = [\"implementation\", \"suite\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    package(
        root.path(),
        "suite",
        &format!(
            "[dependencies]\nbase-conformance = {{ path = {:?} }}\n{}",
            base_conformance.display().to_string(),
            declaration(&upstream, &[])
        ),
        SUITE,
    );
    package(
        root.path(),
        "implementation",
        &format!(
            "[dev-dependencies]\nbase-conformance = {{ path = {:?} }}\nsuite = {{ path = \"../suite\" }}\n",
            base_conformance.display().to_string()
        ),
        "",
    );
    std::fs::create_dir_all(root.path().join("implementation/tests")).unwrap();
    std::fs::write(
        root.path().join("implementation/tests/conformance.rs"),
        IMPLEMENTATION,
    )
    .unwrap();
    call(
        root.path(),
        "corpus:update",
        &["stories", "--revision", &upstream.first],
    )
    .unwrap();

    let output = cargo_test(root.path(), &["--workspace"]);
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let listed = cargo_test(root.path(), &["--workspace", "--", "--list"]);
    let listed = String::from_utf8_lossy(&listed.stdout);
    for test in [
        "conformance::stories::a_story_00: test",
        "conformance::stories::b_story_00: test",
        "conformance::listed_verdicts: test",
        "lists_the_corpus: test",
        "stories::tests::lists_every_vendored_file: test",
    ] {
        assert!(listed.contains(test), "{test} in {listed}");
    }

    // A file vendored without the list fails the suite's self-test.
    std::fs::write(
        root.path().join("suite/fixtures/stories/a/story_02.txt"),
        "story a2\n",
    )
    .unwrap();
    let output = cargo_test(root.path(), &["--package", "suite"]);
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&format!("the files vendored in `fixtures/stories` are not those listed; run `cargo bake corpus:update stories --revision {}`", upstream.first)), "{stdout}");
}
