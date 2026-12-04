//! The module `kvik:fs` of kvik: files and folders, and its native module `kvik:internal/fs/native`. A host adds them to
//! a runtime with [`install`].

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
pub mod file;
mod fs;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `kvik:fs`.
pub const NATIVE: &str = "kvik:internal/fs/native";

/// The modules of `kvik:fs`. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "fs",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[fs::add],
    globals: None,
};

/// Add `kvik:fs` to `runtime`, before the first import of it.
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
