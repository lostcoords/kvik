//! The hooks of the host in the engine: the interrupt handler, the tracker of promise rejections, the promise hook,
//! and the jobs that the event loop runs.
//!
//! Each callback is a `'static` closure. A panic of a callback aborts the process, as a panic of any `extern "C"`
//! function does: no JavaScript caller can receive it.

use std::ffi::{c_int, c_void};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;
use crate::engine::{Engine, shared};
use crate::error::Result;
use crate::function::Function;
use crate::value::Value;

/// The interrupt handler of the host.
pub(crate) type InterruptFn = dyn Fn() -> bool;

/// The tracker of promise rejections of the host.
pub(crate) type RejectionTrackerFn = dyn for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>, bool);

/// The promise hook of the host.
pub(crate) type PromiseHookFn = dyn for<'v> Fn(Ctx<'v>, PromiseEvent, &Value<'v>, &Value<'v>);

/// What a [`Engine::set_promise_hook`] callback reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromiseEvent {
    /// A new promise exists. The parent is the promise that `then` was called on, or `undefined`.
    Init,
    /// The `then` of a thenable that resolves the promise is about to run. QuickJS-NG emits this and [`After`](Self::After)
    /// only for that job, and not around the reactions of a promise.
    Before,
    /// The `then` of the thenable has run.
    After,
    /// The promise resolved. A rejected promise does not emit it.
    Resolve,
}

/// The result of [`Engine::run_job`].
#[derive(Debug)]
pub enum JobResult<'js> {
    /// No job was pending.
    Idle,
    /// A job ran.
    Ran,
    /// A job ran and threw this exception. A promise reaction never throws: it rejects its promise. A job of
    /// [`Ctx::enqueue_job`] throws here.
    Threw(Value<'js>),
}

impl Engine {
    /// Run the oldest pending job of the engine: a promise reaction, a dynamic import, or a job of
    /// [`Ctx::enqueue_job`]. It does not run the jobs that the job adds: call it again.
    pub fn run_job(&self) -> JobResult<'_> {
        self.ctx().run_job()
    }

    /// Whether a job waits to run.
    pub fn has_pending_job(&self) -> bool {
        // SAFETY: the runtime is alive.
        unsafe { qjs::JS_IsJobPending(self.runtime_ptr()) }
    }

    /// Ask `f` at regular steps of the running JavaScript, and stop it when `f` gives `true`: the running call
    /// fails with an `InternalError` that no `catch` of the script takes. The engine keeps the failure until
    /// [`Ctx::catch`] takes it. A later call replaces `f`.
    pub fn set_interrupt(&self, f: impl Fn() -> bool + 'static) {
        // SAFETY: the shared state belongs to the live runtime, and the trampoline reads it.
        unsafe {
            *shared(self.ctx().as_ptr()).interrupt.borrow_mut() = Some(Rc::new(f));
            qjs::JS_SetInterruptHandler(self.runtime_ptr(), Some(interrupt), ptr::null_mut());
        }
    }

    /// Call `f` when a promise is rejected with no handler, with the promise, the reason, and `false`; and when a
    /// handler comes later to a promise that `f` saw, with the same promise, its reason, and `true`. The event loop
    /// tracks the rejections for [`Engine::set_unhandled`] on its own: `f` is for a host that also wants the late
    /// handlers, such as `rejectionHandled`. A later call replaces `f`.
    pub fn set_rejection_tracker<F>(&self, f: F)
    where
        F: for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>, bool) + 'static,
    {
        // SAFETY: the shared state belongs to the live runtime, and the trampoline reads it.
        unsafe { *shared(self.ctx().as_ptr()).rejection_tracker.borrow_mut() = Some(Rc::new(f)) };
    }

    /// Call `f` for each event of each promise, with the promise and its parent. A later call replaces `f`.
    pub fn set_promise_hook<F>(&self, f: F)
    where
        F: for<'v> Fn(Ctx<'v>, PromiseEvent, &Value<'v>, &Value<'v>) + 'static,
    {
        // SAFETY: the shared state belongs to the live runtime, and the trampoline reads it.
        unsafe {
            *shared(self.ctx().as_ptr()).promise_hook.borrow_mut() = Some(Rc::new(f));
            qjs::JS_SetPromiseHook(self.runtime_ptr(), Some(hook_promise), ptr::null_mut());
        }
    }
}

impl<'js> Ctx<'js> {
    /// Run the oldest pending job, as [`Engine::run_job`] does.
    pub(crate) fn run_job(self) -> JobResult<'js> {
        let mut context = ptr::null_mut();
        // SAFETY: the context has a live runtime, and QuickJS writes the context of the job.
        let status = unsafe { qjs::JS_ExecutePendingJob(qjs::JS_GetRuntime(self.as_ptr()), &raw mut context) };
        match status {
            0 => JobResult::Idle,
            1.. => JobResult::Ran,
            ..0 => JobResult::Threw(self.catch()),
        }
    }

    /// Add a job that calls `callback` with no argument. [`Engine::run_job`] runs it in its turn with the promise
    /// reactions, and a throw of the callback is the exception of the job.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn enqueue_job(self, callback: &Function<'js>) -> Result<()> {
        let mut argument = [callback.as_raw()];
        // SAFETY: QuickJS adds a reference to the argument for the job.
        let status = unsafe { qjs::JS_EnqueueJob(self.as_ptr(), Some(call_job), 1, argument.as_mut_ptr()) };
        if status < 0 { Err(crate::Thrown) } else { Ok(()) }
    }
}

/// The job of [`Ctx::enqueue_job`]: call the function in the first argument.
unsafe extern "C" fn call_job(ctx: *mut qjs::JSContext, _count: c_int, values: *mut qjs::JSValue) -> qjs::JSValue {
    // SAFETY: the job has the one argument that `enqueue_job` gave.
    unsafe { qjs::JS_Call(ctx, *values, qjs::JS_UNDEFINED, 0, ptr::null_mut()) }
}

/// The interrupt handler of QuickJS.
unsafe extern "C" fn interrupt(ctx: *mut qjs::JSContext, _opaque: *mut c_void) -> c_int {
    // SAFETY: QuickJS gives a live context, and the callback is stored before the handler.
    let callback = unsafe { shared(ctx).interrupt.borrow().clone() };
    callback.is_some_and(|callback| callback()).into()
}

/// The tracker of promise rejections of QuickJS: the event loop keeps its list, then the host sees the event.
pub(crate) unsafe extern "C" fn track_rejection(
    ctx: *mut qjs::JSContext,
    promise: qjs::JSValue,
    reason: qjs::JSValue,
    handled: bool,
    _opaque: *mut c_void,
) {
    // SAFETY: QuickJS gives a live context and two values that stay alive during the call.
    unsafe {
        let shared = shared(ctx);
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        let promise = Value::borrowed(ctx, promise);
        let reason = Value::borrowed(ctx, reason);
        shared.event_loop.track_rejection(&promise, &reason, handled);
        let callback = shared.rejection_tracker.borrow().clone();
        if let Some(callback) = callback {
            callback(ctx, &promise, &reason, handled);
        }
    }
}

/// The promise hook of QuickJS.
unsafe extern "C" fn hook_promise(
    ctx: *mut qjs::JSContext,
    kind: qjs::JSPromiseHookType,
    promise: qjs::JSValue,
    parent: qjs::JSValue,
    _opaque: *mut c_void,
) {
    // SAFETY: QuickJS gives a live context and two values that stay alive during the call.
    unsafe {
        let Some(callback) = shared(ctx).promise_hook.borrow().clone() else {
            return;
        };
        let event = match kind {
            qjs::JSPromiseHookType_JS_PROMISE_HOOK_INIT => PromiseEvent::Init,
            qjs::JSPromiseHookType_JS_PROMISE_HOOK_BEFORE => PromiseEvent::Before,
            qjs::JSPromiseHookType_JS_PROMISE_HOOK_AFTER => PromiseEvent::After,
            _ => PromiseEvent::Resolve,
        };
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        let promise = Value::borrowed(ctx, promise);
        let parent = Value::borrowed(ctx, parent);
        callback(ctx, event, &promise, &parent);
    }
}
