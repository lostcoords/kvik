//! The module `kvik:net` of kvik: Unix sockets, with its native module `kvik:internal/net/native` and the connections of
//! `kvik:internal/net/connection`. A host adds them to a runtime with [`install`].

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod net;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `kvik:net`.
pub const NATIVE: &str = "kvik:internal/net/native";

/// The modules of `kvik:net`. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "net",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[net::add],
    globals: None,
};

/// Add `kvik:net` to `runtime`, before the first import of it.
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
