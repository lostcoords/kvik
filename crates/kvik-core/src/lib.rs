//! The core of kvik, a small JavaScript and TypeScript runtime for CLIs and TUIs, on QuickJS (rquickjs) and tokio.
//!
//! A [`Runtime`] runs its engine on a local tokio task. The core gives what rquickjs lacks: the event loop (timers,
//! promise jobs, rejections), the module loader with the TypeScript strip cache, the general natives of
//! `kvik:internal/native`, and the console and fault sinks. Everything else is the `Ctx` API of rquickjs:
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
pub mod bytes;
pub mod error;
mod extension;
pub mod json;
mod loader;
pub mod native;
pub mod os;
mod program;
mod runtime;
mod settled;
mod strip;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod timers;

pub use error::{Error, Level, ScriptError};
pub use extension::Extension;
pub use loader::BakedModules;
pub use program::{CompileError, Program};
pub use runtime::{Handle, NativeGroup, Options, Runtime, THREAD_STACK};
pub use settled::wait_for_settled;
