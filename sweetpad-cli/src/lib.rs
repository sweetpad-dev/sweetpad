//! The `sweetpad` command-line interface.
//!
//! A frontend over [`sweetpad_core`] / [`sweetpad_lib`]. Two halves share the
//! one binary: the standalone resource-first command tree ([`cli`], see
//! `CLI_DESIGN.md`) and the [`vscode_cli`] JSON-RPC client for the running
//! SweetPad extension.

pub mod cli;
#[cfg(all(target_os = "linux", feature = "embedded-swiftpm"))]
pub mod swiftpm;
pub mod vscode_cli;
