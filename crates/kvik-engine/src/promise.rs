//! Promises: a promise that Rust settles, and the state of a promise.

use std::fmt;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, wrong_type};
use crate::ctx::Ctx;
use crate::error::Result;
use crate::function::Function;
use crate::object::Object;
use crate::value::Value;

/// Where a promise stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromiseState {
    /// The promise waits for its value.
    Pending,
    /// The promise holds its value.
    Fulfilled,
    /// The promise holds its reason.
    Rejected,
}

/// A JavaScript promise.
#[derive(Clone)]
pub struct Promise<'js>(Object<'js>);

impl<'js> Promise<'js> {
    /// A new pending promise, with its functions `resolve` and `reject`. The first settle wins: a later call changes
    /// nothing, as in JavaScript.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn new(ctx: Ctx<'js>) -> Result<(Self, Function<'js>, Function<'js>)> {
        let mut functions = [qjs::JS_UNDEFINED; 2];
        // SAFETY: QuickJS gives a new promise or the exception marker, and writes the two functions on success.
        let promise = unsafe { ctx.check(qjs::JS_NewPromiseCapability(ctx.as_ptr(), functions.as_mut_ptr()))? };
        // SAFETY: each function is a new value that the caller owns.
        let [resolve, reject] = functions.map(|raw| Function::from_value_unchecked(unsafe { ctx.value(raw) }));
        Ok((Self(Object::from_value_unchecked(promise)), resolve, reject))
    }

    /// The promise of `value`, or `None` when `value` is no promise.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the check reads only the class of the value.
        unsafe { qjs::JS_IsPromise(value.as_raw()) }.then(|| Self(Object::from_value_unchecked(value)))
    }

    /// Where the promise stands.
    pub fn state(&self) -> PromiseState {
        // SAFETY: the call reads only the promise, which is one.
        let state = unsafe { qjs::JS_PromiseState(self.ctx().as_ptr(), self.0.as_raw()) };
        match state {
            qjs::JSPromiseStateEnum_JS_PROMISE_FULFILLED => PromiseState::Fulfilled,
            qjs::JSPromiseStateEnum_JS_PROMISE_REJECTED => PromiseState::Rejected,
            _ => PromiseState::Pending,
        }
    }

    /// Call `then` of the promise with the two reactions, as a script does: one of them runs in a later job with the
    /// value or the reason.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when `then` throws.
    pub fn then(&self, fulfilled: &Function<'js>, rejected: &Function<'js>) -> Result<()> {
        let then: Function<'js> = self.0.get("then")?;
        then.call_with_this(
            self.as_value(),
            &[fulfilled.as_value().clone(), rejected.as_value().clone()],
        )
        .map(drop)
    }

    /// The value of a fulfilled promise, the reason of a rejected one, and `undefined` while it is pending.
    pub fn result(&self) -> Value<'js> {
        let ctx = self.ctx();
        // SAFETY: QuickJS gives the result with a new reference.
        unsafe { ctx.value(qjs::JS_PromiseResult(ctx.as_ptr(), self.0.as_raw())) }
    }

    /// Mark the promise as handled so QuickJS does not report it to the host rejection tracker.
    pub fn mark_handled(&self) {
        // SAFETY: `self.0` is a live promise value owned by this context.
        unsafe { qjs::JS_PromiseMarkAsHandled(self.ctx().as_ptr(), self.0.as_raw()) };
    }
}

crate::object::object_type!(Promise);

impl fmt::Debug for Promise<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Promise").field("state", &self.state()).finish()
    }
}

impl<'js> FromJs<'js> for Promise<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Self::from_value(value.clone()).ok_or_else(|| wrong_type(value, "a promise"))
    }
}
