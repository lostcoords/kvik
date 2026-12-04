//! The module `kvik:fs` of kvik: files and folders, and its native module `kvik:internal/fs/native`. A host adds them to
//! a runtime with [`install`].

// `MODULES` and `modules()`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
pub mod file;
mod fs;

use kvik_core::{Error, NativeGroup, Runtime};

/// The name of the native module of `kvik:fs`.
pub const NATIVE: &str = "kvik:internal/fs/native";

/// The native groups of [`NATIVE`].
const GROUPS: [NativeGroup; 1] = [fs::add];

/// Add `kvik:fs` to `runtime`, before the first import of it.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.register_modules(baked::modules())?;
    runtime.register_native_module(NATIVE, &GROUPS).await
}
