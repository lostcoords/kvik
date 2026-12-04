//! The web globals of kvik: `console`, `performance`, the events and `AbortController`, `ReadableStream`,
//! `TextEncoder` and `TextDecoder`, and `URL`, with the native module `kvik:internal/web/native` and the modules
//! `kvik:internal/web/*`. A host adds them to a runtime with [`install`], before each other module of kvik: the other
//! modules build on them.

// `MODULES` and `modules()`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod encoding;
mod url;

use kvik_core::{Error, NativeGroup, Runtime};

/// The name of the native module of the web globals.
pub const NATIVE: &str = "kvik:internal/web/native";

/// The module that installs the globals.
const GLOBALS: &str = "kvik:internal/web/globals";

/// The native groups of [`NATIVE`].
const GROUPS: [NativeGroup; 2] = [encoding::add, url::add];

/// Add the web globals to `runtime`, before the first script.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives or the globals do not
/// start.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.register_modules(baked::modules())?;
    runtime.register_native_module(NATIVE, &GROUPS).await?;
    runtime.import(GLOBALS).await
}
