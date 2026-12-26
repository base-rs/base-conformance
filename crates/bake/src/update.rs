// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use serde::Serialize;
use std::path::PathBuf;

/// What `conformance:corpus:update` vendored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Update {
    /// The corpus's name.
    pub corpus: String,
    /// The suite that declares it.
    pub package: String,
    /// The upstream repository.
    pub repository: String,
    /// The commit the revision named, at which the files were taken.
    pub revision: String,
    /// How many files were taken, each a case.
    pub file_count: usize,
    /// Where they were vendored.
    pub directory: PathBuf,
    /// The generated case list.
    pub list: PathBuf,
}
