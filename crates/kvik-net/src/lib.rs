//! The module `node:net` of kvik: TCP and Unix sockets, with its native module `kvik:internal/net/native`, and the bare
//! name `net`. A host adds them to a runtime with [`install`], after the modules of `kvik_node`, which give its streams.

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod net;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `node:net`.
pub const NATIVE: &str = "kvik:internal/net/native";

/// The modules of `node:net`. They build on `node:stream` of `kvik_node`.
const EXTENSION: Extension = Extension {
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[net::add],
    globals: None,
};

/// Add `node:net` to `runtime`, before the first import of it.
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
