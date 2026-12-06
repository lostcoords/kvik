//! The native modules: Rust functions for the built-in modules. `kvik:internal/native` holds the general natives, and a
//! host adds its own module with [`crate::Runtime::install`]. A native reads its state from the app data at each call.
//!
//! A native that waits for the system, such as a read of a file, gives a promise: [`spawn_promise`] runs a future on
//! the local task set of the runtime, and settles the promise with its output as a macrotask of the event loop. The
//! future holds no JavaScript value: `settle` turns its output into one on the engine thread.

mod console;

use kvik_engine::{Ctx, FromJs, Function, IntoJs, Object, Persistent, Promise, Thrown, Value};
/// A cancellation token for native work that can stop at its next await.
pub use tokio_util::sync::CancellationToken;

use crate::runtime::NativeGroup;

/// Throw `record`, the value that the promise of a native rejects with.
pub fn reject<'js>(ctx: Ctx<'js>, record: impl IntoJs<'js>) -> Thrown {
    match record.into_js(ctx) {
        Ok(value) => ctx.throw(value),
        Err(thrown) => thrown,
    }
}

/// The token that the runtime cancels when it stops: each future of [`spawn_promise`] ends with it.
#[derive(Debug, Default)]
pub(crate) struct Stopping(pub(crate) CancellationToken);

/// Run `future` on the local task set of the runtime, and give the promise of its output: `settle` turns the output
/// into the value of the promise, as a macrotask of the event loop. An `Err` of `settle` rejects the promise with the
/// exception, such as the record of [`reject`]. The loop stays alive until the future ends. A runtime that stops drops
/// the future at its next await.
///
/// # Errors
///
/// Returns [`Thrown`] when the engine is out of memory.
///
/// # Panics
///
/// Panics outside a [`tokio::task::LocalSet`] or a local runtime.
pub fn spawn_promise<'js, T, F, S>(ctx: Ctx<'js>, future: F, settle: S) -> Result<Promise<'js>, Thrown>
where
    F: Future<Output = T> + 'static,
    T: 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    let (promise, resolve, reject) = Promise::new(ctx)?;
    let (resolve, reject) = (Persistent::save(&resolve), Persistent::save(&reject));
    let completion = ctx.completion(move |ctx, output| {
        let (function, value) = match settle(ctx, output) {
            Ok(value) => (resolve.restore(ctx), value),
            Err(Thrown { .. }) => (reject.restore(ctx), ctx.catch()),
        };
        Function::from_js(&function)?.call(&[value]).map(drop)
    });
    let stopping = ctx
        .userdata::<Stopping>()
        .map_or_else(CancellationToken::new, |stopping| stopping.0.clone());
    tokio::task::spawn_local(async move {
        tokio::select! {
            output = future => {
                completion.complete(output);
            }
            () = stopping.cancelled() => {}
        }
    });
    Ok(promise)
}

/// Run `future` as [`spawn_promise`] does, and give its promise: an `Ok` fulfills it with the value, and an `Err`
/// rejects it with the record.
///
/// # Errors
///
/// Returns [`Thrown`] when the engine is out of memory.
pub fn spawn_result<'js, F, T, E>(ctx: Ctx<'js>, future: F) -> Result<Value<'js>, Thrown>
where
    F: Future<Output = Result<T, E>> + 'static,
    T: for<'v> IntoJs<'v> + 'static,
    E: for<'v> IntoJs<'v> + 'static,
{
    spawn_promise(ctx, future, |ctx, result| match result {
        Ok(value) => value.into_js(ctx),
        Err(record) => Err(reject(ctx, record)),
    })
    .map(Promise::into_value)
}

/// The name of the native module of the general natives.
pub const GENERAL: &str = "kvik:internal/native";

/// The general native groups.
pub(crate) const GENERAL_GROUPS: &[NativeGroup] = &[console::add];

/// A copy of the app data of type `T`, which the host stored with [`crate::Runtime::set_app_data`]. A native reads it
/// at each call and keeps no copy, as a Deno op reads its `OpState`: the engine drops the app data before it frees its
/// objects, and a copy in a function would live until then.
///
/// # Errors
///
/// Throws an `Error` when the app data holds no value of type `T`.
pub fn state<T: Clone + 'static>(ctx: Ctx<'_>) -> Result<T, Thrown> {
    match ctx.userdata::<T>() {
        Some(stored) => Ok(T::clone(&stored)),
        None => Err(ctx.throw_error(&format!("the engine has no state {}", std::any::type_name::<T>()))),
    }
}

/// The export object of a native module, which `groups` fill.
pub(crate) fn exports<'js>(ctx: Ctx<'js>, groups: &[NativeGroup]) -> Result<Object<'js>, Thrown> {
    let object = Object::new(ctx)?;
    for add in groups {
        add(ctx, &object)?;
    }
    Ok(object)
}
