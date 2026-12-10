//! The core of kvik, a small JavaScript and TypeScript runtime for CLIs and TUIs, on QuickJS-NG (kvik-engine) and
//! tokio.
//!
//! A [`Runtime`] turns the event loop of its engine on a local tokio task. The core adds the module loader with the
//! TypeScript strip cache, the resolution of Node with `node_modules`, the CommonJS loader with `node:module`, the
//! timer globals, the general natives of `kvik:internal/native`, the console and fault
//! sinks, and the futures of the natives ([`native::spawn_promise`]). Everything else is the `Ctx` API of kvik-engine:
//! [`Runtime::with`] gives the context. A crate adds its built-in modules and its natives as an [`Extension`] with
//! [`Runtime::install`], and its state with [`Runtime::set_app_data`]. The crates `kvik-web`, `kvik-fetch`, `kvik-fs`,
//! `kvik-net`, `kvik-process`, and `kvik-tui` add their modules this way, and so does a host.
//!
//! A deep recursion in the JavaScript throws. The
//! thread needs [`THREAD_STACK`]. It sets no heap limit and no default time limit.

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}

extern crate self as kvik_core;
pub mod error;
mod extension;
mod json;
mod loader;
pub mod native;
pub mod os;
mod program;
mod resolve;
mod runtime;
#[cfg(feature = "testing")]
mod settled;
mod strip;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod timers;

pub use error::{Error, Level, ScriptError};
pub use extension::Extension;
pub use loader::BakedModules;
pub use program::{CompileError, Program};
pub use runtime::{Handle, NativeGroup, Options, Runtime, THREAD_STACK, cache_folder};
pub use strip::sha256_hex;

/// The engine API, for the natives of a host.
pub use kvik_engine as engine;
#[cfg(feature = "testing")]
pub use settled::wait_for_settled;
