//! The fetch of kvik: the globals `fetch`, `Headers`, `Request`, and `Response` on a [`kvik_http::Client`], with the
//! native module `kvik:internal/fetch/native` and the modules `kvik:internal/fetch/*`. A host adds them to a runtime
//! with [`install`].

// `MODULES` and `modules()`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod http;

use std::sync::Arc;

use kvik_core::{Error, NativeGroup, Runtime};

/// The name of the native module of `fetch`.
pub const NATIVE: &str = "kvik:internal/fetch/native";

/// The module that installs the globals.
const GLOBALS: &str = "kvik:internal/fetch/globals";

/// The native groups of [`NATIVE`].
const GROUPS: [NativeGroup; 1] = [http::add];

/// Add the globals of `fetch` to `runtime`, before the first script. `fetch` sends each request with `client`, so a host
/// shares its own client and its user agent.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives or the globals do not
/// start.
pub async fn install(runtime: &Runtime, client: Arc<kvik_http::Client>) -> Result<(), Error> {
    runtime.set_app_data(client);
    runtime.register_modules(baked::modules())?;
    runtime.register_native_module(NATIVE, &GROUPS).await?;
    runtime.import(GLOBALS).await
}
