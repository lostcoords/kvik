//! The JavaScript engine of kvik: a safe API over QuickJS-NG, for kvik only. It has one runtime with one context on
//! one thread, and no API for other uses.
//!
//! - An [`Engine`] owns the runtime and the context. [`Engine::ctx`] gives a [`Ctx`], the handle that every call
//!   takes.
//! - A [`Value`] holds one reference of a JavaScript value: a clone adds a reference, and a drop frees one. Its
//!   lifetime `'js` borrows the engine, so no value outlives it. [`Object`], [`Function`], and [`Array`] are values of
//!   a known type.
//! - A failure is [`Thrown`]: the exception waits in the context, and [`Ctx::catch`] takes it.
//! - A native function is a Rust function of `(Ctx, &Args)`; [`Function::new`] makes it a JavaScript function.
//! - The event loop of Node is a set of queues that the host turns with [`Engine::turn`]; the module documentation of
//!   `event_loop` has its phases and its checkpoint.
//!
//! The `unsafe` code of kvik stays in this crate: each other crate uses only its safe API.

#![expect(unsafe_code, reason = "the crate is the safe layer over the C API of QuickJS-NG")]

mod args;
mod bytes;
mod class;
mod convert;
mod ctx;
mod engine;
mod error;
mod event_loop;
mod function;
mod hooks;
mod module;
mod object;
mod persistent;
mod promise;
mod string;
mod value;

pub use args::Args;
pub use bytes::{Int32Array, Uint8Array};
pub use class::{Class, Instance, Tracer};
pub use convert::{FromJs, IntoJs};
pub use ctx::Ctx;
pub use engine::{Engine, EngineError};
pub use error::{Result, Thrown};
pub use event_loop::{Completion, Hold, ImmediateId, Poster, TimerId, Turn};
pub use function::Function;
pub use hooks::JobResult;
pub use module::{Code, CompileError, Compiler, Loader, Source};
pub use object::{Array, Object};
pub use persistent::{Persist, Persistent, Restore};
pub use promise::{Promise, PromiseState, Resolvers};
pub use string::Str;
pub use value::{Type, Value};

/// The release of QuickJS-NG that the engine runs: its commit, with the release that it follows. Bytecode runs only on
/// the build that wrote it, so a store of bytecode keeps it.
pub const QUICKJS_VERSION: &str = kvik_engine_sys::VERSION;
