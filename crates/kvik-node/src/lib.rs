//! The modules of Node that need no system call: `node:buffer`, `node:path`, and `node:url`, and the globals `Buffer`
//! and `global`. A host adds them to a runtime with [`install`].

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod process;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of the modules of Node.
pub const NATIVE: &str = "kvik:internal/node/native";

/// The modules of Node that need no system call. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "node",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[process::add],
    globals: Some("kvik:internal/node/globals"),
};

/// Add the modules and the globals of Node to `runtime`, before the first script.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the globals do not start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
