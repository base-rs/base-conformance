// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use crate::metadata::{Dependency, Metadata};
use bake::{Error, Result};
use serde::Serialize;
use std::path::Path;

/// The result of checking that a workspace's conformance suites are independent of the implementations they test.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Independence {
    /// The workspace's suites, each checked against the packages it names in `[package.metadata.conformance]`.
    pub suites: Vec<String>,
}

/// The name of a dependency's kind.
fn kind_name(kind: Option<&str>) -> &str {
    kind.unwrap_or("normal")
}

/// Whether the dependency is only a development dependency.
fn development_only(dependency: &Dependency) -> bool {
    dependency
        .dep_kinds
        .iter()
        .all(|kind| kind.kind.as_deref() == Some("dev"))
}

impl Independence {
    /// Checks the workspace at `manifest`, resolving its graph with all features:
    ///
    /// - no suite reaches a package it names in `forbidden`, through its normal, build or development dependencies, or through the normal and build dependencies of the packages they reach;
    /// - no package other than a suite depends on a suite except as a development dependency, as an implementation depends on its suite.
    ///
    /// Every member's features are enabled and unified across the workspace, so a path may pass through an optional dependency that some member's feature enables, which `cargo tree -p SUITE --all-features` does not show. The check errs towards failing: such a path is how the suite reaches the package in a build of the workspace with that feature.
    ///
    /// # Errors
    ///
    /// With every dependency that breaks a rule and the path by which the suite reaches it; and when no package declares `[package.metadata.conformance]`, when one declares it malformed, or when `cargo metadata` fails.
    pub fn check(manifest: &Path) -> Result<Self> {
        let metadata = Metadata::read(manifest, true)?;
        let resolve = metadata
            .resolve
            .as_ref()
            .expect("cargo metadata resolves the graph without `--no-deps`");
        let node = |id: &str| {
            resolve
                .nodes
                .iter()
                .find(|node| node.id == id)
                .expect("the resolved graph has a node for every package it reaches")
        };
        let mut suites = metadata.suites()?;
        suites.sort_by(|(suite, _), (other, _)| suite.name.cmp(&other.name));
        if !resolve.nodes.iter().any(|node| metadata.is_suite(&node.id)) {
            return Err(Error::new(
                "no package declares `[package.metadata.conformance]`, naming the packages a suite must not reach",
            ));
        }
        let mut problems = Vec::new();
        for (suite, conformance) in &suites {
            // Breadth-first, so that each package is reported by a shortest path; a development dependency counts only as the suite's own.
            let mut reached: Vec<(&str, Vec<&str>)> = vec![(&suite.id, vec![&suite.name])];
            let mut index = 0;
            while let Some((id, path)) = reached.get(index).cloned() {
                index += 1;
                for dependency in node(id)
                    .deps
                    .iter()
                    .filter(|dependency| path.len() == 1 || !development_only(dependency))
                {
                    if !reached.iter().any(|(id, _)| *id == dependency.pkg) {
                        let package = metadata.package(&dependency.pkg);
                        let path = [path.as_slice(), &[package.name.as_str()]].concat();
                        if conformance.forbidden.contains(&package.name) {
                            problems.push(format!(
                                "`{}` reaches `{}`, which it names as forbidden: {}",
                                suite.name,
                                package.name,
                                path.join(" → ")
                            ));
                        }
                        reached.push((&dependency.pkg, path));
                    }
                }
            }
        }
        for node in resolve
            .nodes
            .iter()
            .filter(|node| !metadata.is_suite(&node.id))
        {
            for dependency in node
                .deps
                .iter()
                .filter(|dependency| metadata.is_suite(&dependency.pkg))
            {
                for kind in dependency
                    .dep_kinds
                    .iter()
                    .filter(|kind| kind.kind.as_deref() != Some("dev"))
                {
                    problems.push(format!(
						"`{}` depends on the suite `{}` as a {} dependency; an implementation depends on its suite only as a development dependency",
						metadata.package(&node.id).name,
						metadata.package(&dependency.pkg).name,
						kind_name(kind.kind.as_deref())
					));
                }
            }
        }
        if problems.is_empty() {
            Ok(Self {
                suites: suites.iter().map(|(suite, _)| suite.name.clone()).collect(),
            })
        } else {
            Err(Error::new(format!(
                "the conformance suites are not independent:\n- {}",
                problems.join("\n- ")
            )))
        }
    }
}
