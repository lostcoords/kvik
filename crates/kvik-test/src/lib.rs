//! The test runner of kvik, as `deno test`: the modules `kvik:test` and `kvik:assert`, and the run of test files. Each
//! file gets its own runtime from the host, and its tests run in the order of their registration.

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod runner;

pub use runner::{Options, Summary, find_files, run};

use kvik_core::{Error, Extension, Runtime};

/// The modules `kvik:test` and `kvik:assert`. `equal` of `kvik:assert` compares `URL` values, so they need the web
/// globals.
const EXTENSION: Extension = Extension {
    name: "test",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: "kvik:internal/test/native",
    groups: &[],
    globals: None,
};

/// Add `kvik:test` and `kvik:assert` to `runtime`, before the first import of a test file.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
