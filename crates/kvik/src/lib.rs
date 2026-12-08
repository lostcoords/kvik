//! kvik: a small JavaScript and TypeScript runtime for CLIs and TUIs, on QuickJS-NG (kvik-engine) and tokio.
//!
//! This crate gathers the crates of kvik. It re-exports the core, [`kvik_core`], and each module crate of its features,
//! and [`install`] adds the modules of the features to a runtime. A host that needs another order or its own settings,
//! such as its own HTTP client, calls the `install` function of each crate itself.
//!
//! - [`web`]: the web globals. Each other module builds on them.
//! - [`node`]: the modules of Node that need no file, network, or process, such as `node:buffer`, `node:events`,
//!   `node:path`, `node:stream`, and `node:url`, and the globals `Buffer` and `global`.
//! - [`fetch`] (feature `fetch`, default): the globals `fetch`, `Headers`, `Request`, and `Response`.
//! - [`fs`] (feature `fs`): the modules `node:fs` and `node:fs/promises`.
//! - [`net`] (feature `net`): the module `node:net`, TCP and Unix sockets.
//! - [`process`] (feature `process`): `node:process`, `node:child_process`, `node:tty`, and the global `process`.
//! - [`test`](mod@test) (feature `test`): the module `node:test`. It needs the feature `process`.
//! - [`tui`] (feature `tui`): the module `kvik:tui`. The host installs it.

pub use kvik_core::*;
#[cfg(feature = "fetch")]
pub use kvik_fetch as fetch;
#[cfg(feature = "fs")]
pub use kvik_fs as fs;
#[cfg(feature = "net")]
pub use kvik_net as net;
pub use kvik_node as node;
#[cfg(feature = "process")]
pub use kvik_process as process;
#[cfg(feature = "test")]
pub use kvik_test as test;
#[cfg(feature = "tui")]
pub use kvik_tui as tui;
pub use kvik_web as web;

/// Add the web globals, the modules of Node, and the modules of the features to `runtime`, before the first script. `fetch` gets a new client
/// with the user agent `kvik/<version>`.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when a module does not start.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    web::install(runtime).await?;
    node::install(runtime).await?;
    #[cfg(feature = "fetch")]
    {
        let agent = concat!("kvik/", env!("CARGO_PKG_VERSION"));
        let client = kvik_http::Client::new(kvik_http::http::HeaderValue::from_static(agent));
        fetch::install(runtime, std::sync::Arc::new(client)).await?;
    }
    #[cfg(feature = "fs")]
    fs::install(runtime).await?;
    #[cfg(feature = "net")]
    net::install(runtime).await?;
    #[cfg(feature = "process")]
    process::install(runtime).await?;
    #[cfg(feature = "test")]
    test::install(runtime).await?;
    Ok(())
}
