//! The test runner of kvik: the module `node:test`, and `kvik:internal/test/cli`, the program of `kvik test`, which
//! runs test files as `node --test` does. A test file runs in its own `kvik <file>`, as a child of the runner.

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}

use kvik_core::{Error, Extension, Runtime};

/// The program of `kvik test`, which a host runs as its main module with `internal_imports`.
pub const RUNNER: &str = "kvik:internal/test/cli";

/// `node:test` and the runner. They build on the modules of Node and on the global `process`.
const EXTENSION: Extension = Extension {
    modules: baked::MODULES,
    native: "kvik:internal/test/native",
    groups: &[],
    globals: None,
};

/// Add `node:test` and the runner to `runtime`, before the first import of a test file.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the modules of `kvik_node` and `kvik_process`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.install(&EXTENSION).await
}
