//! The web globals of kvik: `console`, `performance`, the events and `AbortController`, `ReadableStream`,
//! `TextEncoder` and `TextDecoder`, and `URL`, with the native module `kvik:internal/web/native` and the modules
//! `kvik:internal/web/*`. A host adds them to a runtime with [`install`], before each other module of kvik: the other
//! modules build on them.

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod encoding;
mod url;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of the web globals.
pub const NATIVE: &str = "kvik:internal/web/native";

/// The web globals. Each other extension of kvik builds on them.
const EXTENSION: Extension = Extension {
    name: "web",
    dependencies: &[],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[encoding::add, url::add],
    globals: Some("kvik:internal/web/globals"),
};

/// Add the web globals to `runtime`, before the first script.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives or the globals do not
/// start.
///
/// # Panics
///
/// Panics when `runtime` has the web globals already.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
