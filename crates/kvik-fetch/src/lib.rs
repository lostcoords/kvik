//! The fetch of kvik: the globals `fetch`, `Headers`, `Request`, and `Response` on a [`kvik_http::Client`], with the
//! native module `kvik:internal/fetch/native` and the modules `kvik:internal/fetch/*`. A host adds them to a runtime
//! with [`install`].

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod http;

use std::sync::Arc;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `fetch`.
pub const NATIVE: &str = "kvik:internal/fetch/native";

/// The globals of `fetch`. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "fetch",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[http::add],
    globals: Some("kvik:internal/fetch/globals"),
};

/// Add the globals of `fetch` to `runtime`, before the first script. `fetch` sends each request with `client`, so a host
/// shares its own client and its user agent.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives or the globals do not
/// start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime, client: Arc<kvik_http::Client>) -> Result<(), Error> {
    runtime.set_app_data(client);
    runtime.install(&EXTENSION).await
}
