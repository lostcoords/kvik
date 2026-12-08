//! The modules of Node that need no file, network, or child process: `node:assert` with `node:assert/strict`,
//! `node:async_hooks`, `node:buffer`, `node:events`, `node:os`, `node:path` with `node:path/posix` and
//! `node:path/win32`, `node:stream` with `node:stream/promises`, `node:string_decoder`, `node:timers` with
//! `node:timers/promises`, `node:url`, and `node:util` with `node:util/types`, their bare names, and the globals
//! `Buffer` and `global`, and the timers of Node with their `Timeout` and `Immediate` handles. They read the working
//! folder for `path.resolve`, and the facts of the machine and the user for `node:os`. A host adds them to a runtime
//! with [`install`].

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod system;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of the modules of Node.
pub const NATIVE: &str = "kvik:internal/node/native";

/// The modules of Node that need no file, network, or child process. They build on the web globals.
const EXTENSION: Extension = Extension {
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[system::add],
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
