//! The native modules: Rust functions for the built-in modules. `kvik:internal/native` holds the general natives, and a
//! host adds its own module with [`crate::Runtime::install`]. A native reads its state from the app data at each call.
//!
//! A native that waits for the system gives a promise: [`spawn_promise`] runs a future on the local task set of the
//! runtime, and [`spawn_blocking`] runs blocking work, such as a read of a file, on a blocking thread of tokio. Each
//! settles the promise with its output as a macrotask of the event loop. The work holds no JavaScript value: `settle`
//! turns its output into one on the engine thread. A future that drops
//! before its output, because [`Operations::close`] aborted it or the runtime stopped, rejects its promise with
//! `Interrupted`.

mod console;
mod workers;

use std::cell::{Cell, RefCell};
use std::io;

use kvik_engine::{
    Completion, CompletionId, Ctx, FromJs, Function, IntoJs, Object, Persistent, Promise, Thrown, Value,
};
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

use crate::os::OsError;
use crate::runtime::NativeGroup;

pub(crate) use self::workers::Workers;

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

/// The completion of a native future. A drop before [`Settle::complete`] completes it with `None`, so the promise
/// rejects.
struct Settle<T: Send + 'static>(Option<Completion<Option<T>>>);

impl<T: Send + 'static> Settle<T> {
    fn complete(mut self, output: T) {
        if let Some(completion) = self.0.take() {
            completion.complete(Some(output));
        }
    }
}

impl<T: Send + 'static> Drop for Settle<T> {
    fn drop(&mut self) {
        if let Some(completion) = self.0.take() {
            completion.complete(None);
        }
    }
}

/// Run `future` on the local task set of the runtime, and give the promise of its output: `settle` turns the output
/// into the value of the promise, as a macrotask of the event loop. An `Err` of `settle` rejects the promise with the
/// exception, such as the record of [`reject`]. The loop stays alive until the future ends. A future that drops
/// before its output rejects the promise with `Interrupted`: a runtime that stops drops it at its next await.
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
    spawn(ctx, future, settle).map(|(promise, _task, _id)| promise)
}

/// Run `future` as [`spawn_promise`] does, and give its promise with the id of the completion that keeps the loop
/// alive, which [`Ctx::reference_completion`](kvik_engine::Ctx::reference_completion) references and unreferences, as
/// `ref` and `unref` of a child process of Node do.
///
/// # Errors
///
/// Returns [`Thrown`] when the engine is out of memory.
///
/// # Panics
///
/// Panics outside a [`tokio::task::LocalSet`] or a local runtime.
pub fn spawn_promise_with_id<'js, T, F, S>(
    ctx: Ctx<'js>,
    future: F,
    settle: S,
) -> Result<(Promise<'js>, CompletionId), Thrown>
where
    F: Future<Output = T> + 'static,
    T: Send + 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    spawn(ctx, future, settle).map(|(promise, _task, id)| (promise, id))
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
    T: for<'v> IntoJs<'v> + Send + 'static,
    E: for<'v> IntoJs<'v> + Send + 'static,
{
    spawn(ctx, future, settle_result).map(|(promise, _task, _id)| promise.into_value())
}

/// The value of an `Ok`, or the throw of the record of an `Err`.
fn settle_result<'v, T, E>(ctx: Ctx<'v>, result: Result<T, E>) -> Result<Value<'v>, Thrown>
where
    T: for<'a> IntoJs<'a>,
    E: for<'a> IntoJs<'a>,
{
    match result {
        Ok(value) => value.into_js(ctx),
        Err(record) => Err(reject(ctx, record)),
    }
}

/// Run `work` on a blocking thread, and give the promise of its output: `settle` turns the output into the value of the
/// promise, as [`spawn_promise`] says. The work runs on one of the few runners of the runtime, as in the pool of libuv;
/// work after the first of a turn starts when the turn ends. The thread sends the output straight to the event loop. A
/// panic of `work` rejects the promise with `Interrupted`.
///
/// # Errors
///
/// Returns [`Thrown`] when the engine is out of memory, and throws an `Error` outside a [`crate::Runtime`].
///
/// # Panics
///
/// Panics outside a tokio runtime.
pub fn spawn_blocking<'js, T, W, S>(ctx: Ctx<'js>, work: W, settle: S) -> Result<Promise<'js>, Thrown>
where
    W: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    let workers = ctx
        .userdata::<Workers>()
        .ok_or_else(|| ctx.throw_error("the engine has no runtime to run blocking work"))?;
    let (promise, settle, _id) = promise(ctx, settle)?;
    workers.run(Box::new(move || settle.complete(work())));
    Ok(promise)
}

/// Run `future` as [`spawn_promise`] says, and give its promise and the handle that aborts it.
fn spawn<'js, T, F, S>(ctx: Ctx<'js>, future: F, settle: S) -> Result<(Promise<'js>, AbortHandle, CompletionId), Thrown>
where
    F: Future<Output = T> + 'static,
    T: Send + 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    let (promise, settle, id) = promise(ctx, settle)?;
    let stopping = ctx
        .userdata::<Stopping>()
        .map_or_else(CancellationToken::new, |stopping| stopping.0.clone());
    let task = tokio::task::spawn_local(async move {
        tokio::select! {
            output = future => settle.complete(output),
            () = stopping.cancelled() => {}
        }
    });
    Ok((promise, task.abort_handle(), id))
}

/// A new promise, and the [`Settle`] that settles it with the value that `settle` makes of an output.
fn promise<'js, T, S>(ctx: Ctx<'js>, settle: S) -> Result<(Promise<'js>, Settle<T>, CompletionId), Thrown>
where
    T: Send + 'static,
    S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
{
    let (promise, resolve, reject) = Promise::new(ctx)?;
    let (resolve, reject) = (Persistent::save(&resolve), Persistent::save(&reject));
    let completion = ctx.completion(move |ctx, output: Option<T>| {
        let settled = match output {
            Some(output) => settle(ctx, output),
            None => Err(self::reject(ctx, OsError::new(&interrupted()))),
        };
        let (function, value) = match settled {
            Ok(value) => (resolve.restore(ctx), value),
            Err(Thrown { .. }) => (reject.restore(ctx), ctx.catch()),
        };
        Function::from_js(&function)?.call(&[value]).map(drop)
    });
    let id = completion.id();
    Ok((promise, Settle(Some(completion)), id))
}

/// The error of a native future that dropped before its output.
fn interrupted() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "operation canceled")
}

/// The native futures of one resource, such as a socket. [`Operations::close`] and the drop abort each one in flight
/// and each later one, and its promise rejects with `Interrupted`.
#[derive(Debug, Default)]
pub struct Operations {
    tasks: RefCell<Vec<AbortHandle>>,
    closed: Cell<bool>,
}

impl Operations {
    /// Run `future` as [`spawn_promise`] does, as an operation of this resource.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn promise<'js, T, F, S>(&self, ctx: Ctx<'js>, future: F, settle: S) -> Result<Promise<'js>, Thrown>
    where
        F: Future<Output = T> + 'static,
        T: Send + 'static,
        S: for<'v> FnOnce(Ctx<'v>, T) -> Result<Value<'v>, Thrown> + 'static,
    {
        let (promise, task, _id) = spawn(ctx, future, settle)?;
        self.track(task);
        Ok(promise)
    }

    /// Run `future` as [`spawn_result`] does, as an operation of this resource.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn result<'js, F, T, E>(&self, ctx: Ctx<'js>, future: F) -> Result<Value<'js>, Thrown>
    where
        F: Future<Output = Result<T, E>> + 'static,
        T: for<'v> IntoJs<'v> + Send + 'static,
        E: for<'v> IntoJs<'v> + Send + 'static,
    {
        let (promise, task, _id) = spawn(ctx, future, settle_result)?;
        self.track(task);
        Ok(promise.into_value())
    }

    /// Abort each operation in flight, and each later one.
    pub fn close(&self) {
        self.closed.set(true);
        for task in self.tasks.take() {
            task.abort();
        }
    }

    /// Keep `task`, and forget the tasks that ended. A closed resource aborts it.
    fn track(&self, task: AbortHandle) {
        if self.closed.get() {
            task.abort();
            return;
        }
        let mut tasks = self.tasks.borrow_mut();
        tasks.retain(|task| !task.is_finished());
        tasks.push(task);
    }
}

impl Drop for Operations {
    fn drop(&mut self) {
        self.close();
    }
}

/// Add `importSync` to `object`, for built-in modules to load another synchronous module lazily.
fn add_modules<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "importSync",
        Function::new(ctx, "importSync", 1, |ctx, args| {
            let name = args.get::<String>(0)?;
            ctx.import_sync(&name)
        })?,
    )
}

/// The name of the native module of the general natives.
pub const GENERAL: &str = "kvik:internal/native";

/// The general native groups.
pub(crate) const GENERAL_GROUPS: &[NativeGroup] = &[console::add, crate::timers::add_loop, add_modules];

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
