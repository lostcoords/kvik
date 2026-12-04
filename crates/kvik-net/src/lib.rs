//! The module `kvik:net` of kvik: Unix sockets, with its native module `kvik:internal/net/native` and the connections of
//! `kvik:internal/net/connection`. A host adds them to a runtime with [`install`].

// `MODULES` and `modules()`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod net;

use kvik_core::{Error, NativeGroup, Runtime};

/// The name of the native module of `kvik:net`.
pub const NATIVE: &str = "kvik:internal/net/native";

/// The native groups of [`NATIVE`].
const GROUPS: [NativeGroup; 1] = [net::add];

/// Add `kvik:net` to `runtime`, before the first import of it.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.register_modules(baked::modules())?;
    runtime.register_native_module(NATIVE, &GROUPS).await
}
