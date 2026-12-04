//! The module `kvik:process` of kvik: child programs, and its native module `kvik:internal/process/native`. A host adds
//! them to a runtime with [`install`]. [`programs`] starts and stops the programs, also for the natives of a host.

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod process;
pub mod programs;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `kvik:process`.
pub const NATIVE: &str = "kvik:internal/process/native";

/// The modules of `kvik:process`. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "process",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[process::add],
    globals: None,
};

/// Add `kvik:process` to `runtime`, before the first import of it.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
