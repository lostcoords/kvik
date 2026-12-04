//! The module `kvik:process` of kvik: child programs, and its native module `kvik:internal/process/native`. A host adds
//! them to a runtime with [`install`]. [`programs`] starts and stops the programs, also for the natives of a host.

// `MODULES` and `modules()`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod process;
pub mod programs;

use kvik_core::{Error, NativeGroup, Runtime};

/// The name of the native module of `kvik:process`.
pub const NATIVE: &str = "kvik:internal/process/native";

/// The native groups of [`NATIVE`].
const GROUPS: [NativeGroup; 1] = [process::add];

/// Add `kvik:process` to `runtime`, before the first import of it.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.register_modules(baked::modules())?;
    runtime.register_native_module(NATIVE, &GROUPS).await
}
