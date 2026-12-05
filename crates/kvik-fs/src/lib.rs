//! The modules `node:fs` and `node:fs/promises` of kvik: files and folders, and their native module
//! `kvik:internal/fs/native`. A host adds them to a runtime with [`install`].

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod fs;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `node:fs`.
pub const NATIVE: &str = "kvik:internal/fs/native";

/// The modules of `node:fs`. They build on the web globals and the modules of Node of `kvik_node`.
const EXTENSION: Extension = Extension {
    name: "fs",
    dependencies: &["web", "node"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[fs::add],
    globals: None,
};

/// Add `node:fs` and `node:fs/promises` to `runtime`, before the first import of them.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web` or the modules of `kvik_node`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
