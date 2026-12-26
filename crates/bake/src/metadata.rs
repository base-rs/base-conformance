// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the tasks read from `cargo metadata`: the workspace's packages, their `[package.metadata.conformance]`, and the resolved graph.

use crate::process;
use bake::Result;
use serde::Deserialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Deserialize)]
pub(crate) struct Metadata {
    pub(crate) packages: Vec<Package>,
    pub(crate) workspace_members: Vec<String>,
    pub(crate) resolve: Option<Resolve>,
    pub(crate) workspace_root: PathBuf,
}

#[derive(Deserialize)]
pub(crate) struct Package {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) metadata: Json,
}

#[derive(Deserialize)]
pub(crate) struct Resolve {
    pub(crate) nodes: Vec<Node>,
}

#[derive(Deserialize)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) deps: Vec<Dependency>,
}

#[derive(Deserialize)]
pub(crate) struct Dependency {
    pub(crate) pkg: String,
    pub(crate) dep_kinds: Vec<DependencyKind>,
}

#[derive(Deserialize)]
pub(crate) struct DependencyKind {
    /// `None` for a normal dependency, otherwise `dev` or `build`.
    pub(crate) kind: Option<String>,
}

/// A suite's `[package.metadata.conformance]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Conformance {
    /// The packages the suite must not reach, by normal or development dependency, directly or through another crate: the implementations it tests, and what it must stay independent of.
    pub(crate) forbidden: Vec<String>,
    /// The corpora the suite vendors, by name.
    #[serde(default)]
    pub(crate) corpus: BTreeMap<String, Declaration>,
}

/// A vendored corpus, as a suite declares it in `[package.metadata.conformance.corpus.NAME]`; its files are vendored in `fixtures/NAME` in the suite's package. An unknown key, such as a `directory`, is refused rather than ignored.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Declaration {
    /// The upstream repository, as `git fetch` takes it.
    pub(crate) repository: String,
    /// The corpus's licence, as an SPDX expression.
    pub(crate) license: String,
    /// The licence file in the upstream repository, copied beside the vendored files.
    pub(crate) license_file: String,
    /// The files to take, as patterns of paths in the upstream repository.
    pub(crate) include: Vec<String>,
    /// The generated case list, a module of the suite's library, such as `src/hpack_test_case.rs`.
    pub(crate) list: String,
    /// The suite's function from a `CorpusFile` to its case, by its path in the suite's crate, such as `stories::story`.
    pub(crate) case: String,
    /// What the record says beyond what the declaration gives, such as a conversion or a notice.
    pub(crate) note: Option<String>,
}

impl Metadata {
    /// Reads the metadata of the workspace at `manifest`, with the Cargo that runs the tasks, as `CARGO` names it, or otherwise the one on the path: with `resolve`, the graph resolved with all features, and otherwise the workspace's packages alone.
    pub(crate) fn read(manifest: &Path, resolve: bool) -> Result<Self> {
        let mut command = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
        command
            .args([
                "metadata",
                "--color",
                "never",
                "--format-version",
                "1",
                "--manifest-path",
            ])
            .arg(manifest)
            .arg(if resolve {
                "--all-features"
            } else {
                "--no-deps"
            });
        process::output(command, "cargo metadata").map(|output| {
            serde_json::from_str(&output).expect("cargo metadata writes its JSON form")
        })
    }

    /// Whether the package `id` is a suite, declaring `[package.metadata.conformance]`.
    pub(crate) fn is_suite(&self, id: &str) -> bool {
        self.packages
            .iter()
            .any(|package| package.id == id && !package.metadata["conformance"].is_null())
    }

    /// The package `id`.
    pub(crate) fn package(&self, id: &str) -> &Package {
        self.packages
            .iter()
            .find(|package| package.id == id)
            .expect("cargo metadata describes every package it resolves")
    }

    /// The workspace's suites, each with its `[package.metadata.conformance]`.
    pub(crate) fn suites(&self) -> Result<Vec<(&Package, Conformance)>> {
        self.workspace_members
            .iter()
            .filter(|id| self.is_suite(id))
            .map(|id| {
                let package = self.package(id);
                serde_json::from_value(package.metadata["conformance"].clone())
                    .map(|conformance| (package, conformance))
                    .map_err(process::failed(format!(
                        "`[package.metadata.conformance]` of `{}`",
                        package.name
                    )))
            })
            .collect()
    }
}
