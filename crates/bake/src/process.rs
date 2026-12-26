// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use bake::{Error, Result};
use std::fmt::Display;
use std::process::Command;

/// Turns an error into the task's, saying what failed.
pub(crate) fn failed<E: Display>(subject: impl Display) -> impl FnOnce(E) -> Error {
    let subject = subject.to_string();
    move |error| Error::new(format!("{subject}: {error}"))
}

/// Runs `command`, returning its standard output, or its standard error when it fails.
pub(crate) fn output(mut command: Command, subject: &str) -> Result<String> {
    command
        .output()
        .map_err(failed(subject))
        .and_then(|output| {
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).into_owned())
            } else {
                Err(Error::new(format!(
                    "{subject}: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )))
            }
        })
}
