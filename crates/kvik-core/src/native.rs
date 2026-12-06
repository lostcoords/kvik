//! The native modules: Rust functions for the built-in modules. `kvik:internal/native` holds the general natives, and a
//! host adds its own module with [`crate::Runtime::install`]. A native reads its state from the app data at each call.
//!
//! A native that waits for the system, such as a read of a file, gives a promise: [`spawn_promise`] runs a future on
//! the local task set of the runtime, and settles the promise with its output as a macrotask of the event loop. The
//! future holds no JavaScript value: `settle` turns its output into one on the engine thread.

mod console;

use std::cell::RefCell;
use std::collections::HashMap;

use kvik_engine::{Ctx, FromJs, Function, IntoJs, Object, Persistent, Promise, Thrown, Value};
use tokio_util::sync::CancellationToken;

use crate::error::{ErrorClass, throw};
use crate::runtime::NativeGroup;

/// Throw `record`, the value that the promise of a native rejects with.
pub fn reject<'js>(ctx: Ctx<'js>, record: impl IntoJs<'js>) -> Thrown {
    match record.into_js(ctx) {
        Ok(value) => ctx.throw(value),
        Err(thrown) => thrown,
    }
}

/// Throw the record `{ cancelled: true }`, which the promise of a native rejects with after a call of `cancel`.
pub fn cancelled(ctx: Ctx<'_>) -> Thrown {
    let record = Object::new(ctx).and_then(|record| {
        record.set("cancelled", true)?;
        Ok(record)
    });
    match record {
        Ok(record) => reject(ctx, record),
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
    T: Send + 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    let (promise, resolvers) = Promise::new(ctx)?;
    let (resolve, reject) = resolvers.into_functions();
    let (resolve, reject) = (Persistent::save(&resolve), Persistent::save(&reject));
    let completion = ctx.completion(move |ctx, output| match settle(ctx, output) {
        Ok(value) => resolve.restore(ctx).call(&[value]).map(drop),
        Err(Thrown { .. }) => reject.restore(ctx).call(&[ctx.catch()]).map(drop),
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

/// A started operation: the promise of its value, and the function that stops it. Rust gives one to JavaScript for a
/// native, and JavaScript gives one to Rust for work that the host starts in JavaScript.
#[derive(Clone)]
pub struct Operation<'js> {
    /// Settles with the value of the operation.
    pub promise: Promise<'js>,
    /// Stops the operation.
    pub cancel: Function<'js>,
}

impl std::fmt::Debug for Operation<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Operation").finish_non_exhaustive()
    }
}

impl<'js> Operation<'js> {
    /// Start the future that `run` makes with a new token, as [`spawn_promise`] does. A call of `cancel` cancels the
    /// token, and the future decides how it ends.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine cannot make the promise or the cancel function.
    pub fn start<T, F, S>(ctx: Ctx<'js>, run: impl FnOnce(CancellationToken) -> F, settle: S) -> Result<Self, Thrown>
    where
        F: Future<Output = T> + 'static,
        T: Send + 'static,
        S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
    {
        let token = CancellationToken::new();
        let promise = spawn_promise(ctx, run(token.clone()), settle)?;
        let cancel = Function::new(ctx, "cancel", 0, move |ctx, _args| {
            token.cancel();
            Ok(ctx.undefined())
        })?;
        Ok(Self { promise, cancel })
    }
}

impl<'js> IntoJs<'js> for Operation<'js> {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let object = Object::new(ctx)?;
        object.set("promise", self.promise)?;
        object.set("cancel", self.cancel)?;
        Ok(object.into_value())
    }
}

impl<'js> FromJs<'js> for Operation<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self, Thrown> {
        let object = Object::from_js(value)?;
        Ok(Self {
            promise: object.get("promise")?,
            cancel: object.get("cancel")?,
        })
    }
}

/// The name of the native module of the general natives.
pub const GENERAL: &str = "kvik:internal/native";

/// The general native groups.
pub(crate) const GENERAL_GROUPS: &[NativeGroup] = &[console::add];

/// The export object of each native module, by the name of the module.
#[derive(Debug, Default)]
pub(crate) struct NativeExports(RefCell<HashMap<String, Persistent<Object<'static>>>>);

/// The export object that [`install`] built for the native module `module`.
pub(crate) fn exports<'js>(ctx: Ctx<'js>, module: &str) -> Result<Object<'js>, Thrown> {
    ctx.userdata::<NativeExports>()
        .and_then(|exports| exports.0.borrow().get(module).map(|object| object.restore(ctx)))
        .ok_or_else(|| {
            throw(
                ctx,
                ErrorClass::Error,
                &format!("the native module {module} has no exports"),
            )
        })
}

/// The names of the exports of the native module `module`.
///
/// # Errors
///
/// Returns [`Thrown`] when no native module has the name `module`.
pub fn names(ctx: Ctx<'_>, module: &str) -> Result<Vec<String>, Thrown> {
    exports(ctx, module)?.keys()
}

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
        None => Err(throw(
            ctx,
            ErrorClass::Error,
            &format!("the engine has no state {}", std::any::type_name::<T>()),
        )),
    }
}

/// Build the export object of the native module `module` from `groups`.
pub(crate) fn install(ctx: Ctx<'_>, module: &str, groups: &[NativeGroup]) -> Result<(), Thrown> {
    let object = Object::new(ctx)?;
    for add in groups {
        add(ctx, &object)?;
    }
    if ctx.userdata::<NativeExports>().is_none() {
        ctx.set_userdata(NativeExports::default());
    }
    if let Some(exports) = ctx.userdata::<NativeExports>() {
        exports
            .0
            .borrow_mut()
            .insert(module.to_owned(), Persistent::save(&object));
    }
    Ok(())
}
