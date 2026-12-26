// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Bake tasks for the conformance suites built on `base-conformance`, for each suite's repository to add to its `bake/` package:
//!
//! - `corpus:update NAME --revision REVISION` vendors an upstream corpus at a revision, as the suite declares it in `[package.metadata.conformance.corpus.NAME]`, and writes its record and its case list; see [`Corpus`].
//! - `conformance:check` checks that each suite in the workspace is independent of the implementations it tests, as it names them in `[package.metadata.conformance]`; see [`Independence`].
#![forbid(unsafe_code)]

mod corpus;
mod independence;
mod metadata;
mod pattern;
mod process;
mod update;

pub use corpus::Corpus;
pub use independence::Independence;
pub use update::Update;

use bake::{Context, Result};

/// Vendor the corpus NAME at REVISION, as its suite declares it in `[package.metadata.conformance.corpus.NAME]`: fetch it into `target/` in the workspace root, replace the vendored files, their licence file and record, and write the case list.
#[bake::task(name = "corpus:update")]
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
#[bake::task]
pub fn check(context: &mut Context) -> Result<Independence> {
    Independence::check(&context.root().join("Cargo.toml"))
}
