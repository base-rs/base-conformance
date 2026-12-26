// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Bake tasks for the conformance suites built on `base-conformance`, for each suite's repository to add to its `bake/` package:
//!
//! - `conformance:corpus:update NAME --revision REVISION` vendors an upstream corpus at a revision, as the suite declares it in `[package.metadata.conformance.corpus.NAME]`, and writes its record and its case list; see [`Corpus`].
//! - `conformance:check` checks that each suite in the workspace is independent of the implementations it tests, as it names them in `[package.metadata.conformance]`; see [`Independence`].
#![forbid(unsafe_code)]

mod corpus;
mod identifier;
mod independence;
mod list;
mod metadata;
mod pattern;
mod process;
mod update;

pub use corpus::Corpus;
pub use independence::Independence;
pub use update::Update;

use bake::{Context, Result};

/// Vendor the corpus NAME at REVISION, as its suite declares it in `[package.metadata.conformance.corpus.NAME]`: fetch it into `target/` in the workspace root, replace the vendored files in `fixtures/NAME`, their licence file and record, and write the case list.
#[bake::task(name = "conformance:corpus:update")]
pub fn corpus_update(
    context: &mut Context,
    #[bake(help = "The corpus, as its suite names it.")] name: String,
    #[bake(
        named,
        help = "The commit, tag or branch to take the files at; the record keeps the commit."
    )]
    revision: String,
) -> Result<Update> {
    Corpus::find(&context.root().join("Cargo.toml"), &name)?.update(&revision)
}

/// Check that each conformance suite in the workspace is independent: that it reaches none of the packages it names in `[package.metadata.conformance]`, with all features, and that no implementation depends on it except as a development dependency.
///
/// The proposal resolves each suite's graph with `cargo metadata`, with all features. `cargo metadata --all-features` resolves one graph for the whole workspace: every feature of every member is enabled, and features are unified across the members. A package the suite reaches therefore has every optional dependency that any member's features enable, and a path through one may be reported though `cargo tree -p SUITE --all-features`, which enables only the suite's features, shows none. The check errs towards failing. To read such a report, find the step on the path that is an optional dependency, and the member or feature that enables it: the suite reaches the forbidden package in any build of the workspace that enables it, such as `cargo test --workspace --all-features`. The path goes away when the package on it no longer has that dependency, or the suite no longer depends on the package; the suite's own features do not change it.
#[bake::task]
pub fn check(context: &mut Context) -> Result<Independence> {
    Independence::check(&context.root().join("Cargo.toml"))
}
