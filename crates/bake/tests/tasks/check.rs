// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::fixture::{call, workspace};
use bake_conformance::Independence;
use serde_json::json;

const SUITE: &str =
    "\n[package.metadata.conformance]\nforbidden = [\"implementation\", \"tool\"]\n";

#[test]
fn accepts_independent_suites() {
    let root = tempfile::tempdir().unwrap();
    workspace(
        root.path(),
        &[
            // A dependency's development dependency does not reach the suite.
            (
                "helper",
                "[dependencies]\ncommon = { path = \"../common\" }\n[dev-dependencies]\nimplementation = { path = \"../implementation\" }\n",
            ),
            // Reached twice, directly and through `helper`.
            ("common", ""),
            (
                "implementation",
                "[dev-dependencies]\nsuite = { path = \"../suite\" }\n",
            ),
            // A suite may depend on another for its reference model.
            (
                "reference",
                "\n[package.metadata.conformance]\nforbidden = []\n",
            ),
            (
                "suite",
                &format!(
                    "[dependencies]\ncommon = {{ path = \"../common\" }}\nhelper = {{ path = \"../helper\" }}\nreference = {{ path = \"../reference\" }}\n{SUITE}"
                ),
            ),
        ],
    );
    assert_eq!(
        call(root.path(), "conformance:check", &[]),
        Ok(json!({"suites": ["reference", "suite"]}))
    );
    assert_eq!(
        Independence::check(&root.path().join("Cargo.toml")).unwrap(),
        Independence {
            suites: vec!["reference".to_owned(), "suite".to_owned()]
        }
    );
}

#[test]
fn refuses_a_suite_reaching_what_it_forbids_and_an_implementation_depending_on_its_suite() {
    let root = tempfile::tempdir().unwrap();
    workspace(
        root.path(),
        &[
            (
                "helper",
                "[dependencies]\nimplementation = { path = \"../implementation\" }\n",
            ),
            ("implementation", ""),
            (
                "suite",
                &format!(
                    "[dependencies]\nhelper = {{ path = \"../helper\" }}\n[dev-dependencies]\ntool = {{ path = \"../tool\" }}\n{SUITE}"
                ),
            ),
            ("tool", ""),
            (
                "user",
                "[dependencies]\nsuite = { path = \"../suite\" }\n[build-dependencies]\nsuite = { path = \"../suite\" }\n",
            ),
        ],
    );
    assert_eq!(
		call(root.path(), "conformance:check", &[]),
		Err("the conformance suites are not independent:\n\
			- `suite` reaches `tool`, which it names as forbidden: suite → tool\n\
			- `suite` reaches `implementation`, which it names as forbidden: suite → helper → implementation\n\
			- `user` depends on the suite `suite` as a normal dependency; an implementation depends on its suite only as a development dependency\n\
			- `user` depends on the suite `suite` as a build dependency; an implementation depends on its suite only as a development dependency"
			.to_owned())
	);
}

#[test]
fn refuses_a_workspace_without_suites() {
    let root = tempfile::tempdir().unwrap();
    workspace(root.path(), &[("implementation", "")]);
    assert_eq!(call(root.path(), "conformance:check", &[]), Err("no package declares `[package.metadata.conformance]`, naming the packages a suite must not reach".to_owned()));
}

#[test]
fn refuses_malformed_metadata() {
    let root = tempfile::tempdir().unwrap();
    workspace(
        root.path(),
        &[(
            "suite",
            "\n[package.metadata.conformance]\nforbidden = \"implementation\"\n",
        )],
    );
    let error = call(root.path(), "conformance:check", &[]).unwrap_err();
    assert!(error.starts_with("`[package.metadata.conformance]` of `suite`: invalid type: string \"implementation\", expected a sequence"), "{error}");
}

#[test]
fn refuses_a_workspace_cargo_cannot_read() {
    let root = tempfile::tempdir().unwrap();
    let error = call(root.path(), "conformance:check", &[]).unwrap_err();
    assert!(
        error.starts_with("cargo metadata: error: manifest path"),
        "{error}"
    );
}
