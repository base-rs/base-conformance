// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Self-tests of the scaffolding, with a small line-based echo protocol defined here, so that the interpreter, reasons, expansion, driver, report and export are each exercised without a real protocol.

// A suite re-exports the scaffolding for its macros, as `$crate::__base_conformance`.
#[doc(hidden)]
pub use base_conformance as __base_conformance;

#[cfg(feature = "export")]
mod export;
mod generated;
mod grading;
mod in_process;
mod interpreter;
mod protocol;
#[cfg(feature = "runner")]
mod routed;
#[cfg(feature = "runner")]
mod runner;
mod suite;
#[cfg(feature = "network")]
mod tcp;
#[cfg(feature = "tls")]
mod tls;
#[cfg(feature = "network")]
mod wire;
