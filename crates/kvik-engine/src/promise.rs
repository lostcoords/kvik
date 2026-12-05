//! Promises: a promise that Rust settles, and the state of a promise.

use std::fmt;
use std::ops::Deref;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs, wrong_type};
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
    /// A new pending promise, and the [`Resolvers`] that settle it.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn new(ctx: Ctx<'js>) -> Result<(Self, Resolvers<'js>)> {
        let mut functions = [qjs::JS_UNDEFINED; 2];
        // SAFETY: QuickJS gives a new promise or the exception marker, and writes the two functions on success.
        let promise = unsafe { ctx.check(qjs::JS_NewPromiseCapability(ctx.as_ptr(), functions.as_mut_ptr()))? };
        // SAFETY: each function is a new value that the caller owns.
        let [resolve, reject] = functions.map(|raw| unsafe { ctx.value(raw) });
        let functions = Function::from_value(resolve).zip(Function::from_value(reject));
        let (resolve, reject) = functions.ok_or_else(|| ctx.throw_error("a promise has no resolving function"))?;
        Ok((
            Self(Object::from_value_unchecked(promise)),
            Resolvers { resolve, reject },
        ))
    }

    /// The promise of `value`, or `None` when `value` is no promise.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the check reads only the class of the value.
        unsafe { qjs::JS_IsPromise(value.as_raw()) }.then(|| Self(Object::from_value_unchecked(value)))
    }

    /// Where the promise stands.
    pub fn state(&self) -> PromiseState {
        // SAFETY: the call reads only the promise, which is one.
        let state = unsafe { qjs::JS_PromiseState(self.ctx().as_ptr(), self.as_raw()) };
        match state {
            qjs::JSPromiseStateEnum_JS_PROMISE_FULFILLED => PromiseState::Fulfilled,
            qjs::JSPromiseStateEnum_JS_PROMISE_REJECTED => PromiseState::Rejected,
            _ => PromiseState::Pending,
        }
    }

    /// The value of a fulfilled promise, the reason of a rejected one, and `undefined` while it is pending.
    pub fn result(&self) -> Value<'js> {
        let ctx = self.ctx();
        // SAFETY: QuickJS gives the result with a new reference.
        unsafe { ctx.value(qjs::JS_PromiseResult(ctx.as_ptr(), self.as_raw())) }
    }

    /// The object of the promise.
    pub fn into_object(self) -> Object<'js> {
        self.0
    }
}

impl<'js> Deref for Promise<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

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

impl<'js> IntoJs<'js> for Promise<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.0.into_value())
    }
}

/// The functions that settle a promise. The first settle wins: a later call changes nothing, as in JavaScript.
#[derive(Clone)]
pub struct Resolvers<'js> {
    resolve: Function<'js>,
    reject: Function<'js>,
}

impl<'js> Resolvers<'js> {
    /// Fulfill the promise with `value`. A promise or a thenable `value` makes the promise follow it.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when `value` does not convert.
    pub fn resolve(&self, value: impl IntoJs<'js>) -> Result<()> {
        let value = value.into_js(self.resolve.ctx())?;
        self.resolve.call(&[value]).map(drop)
    }

    /// Reject the promise with `reason`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when `reason` does not convert.
    pub fn reject(&self, reason: impl IntoJs<'js>) -> Result<()> {
        let reason = reason.into_js(self.reject.ctx())?;
        self.reject.call(&[reason]).map(drop)
    }

    /// The functions `resolve` and `reject`, to keep them in [`Persistent`](crate::Persistent)s.
    pub fn into_functions(self) -> (Function<'js>, Function<'js>) {
        (self.resolve, self.reject)
    }
}

impl fmt::Debug for Resolvers<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolvers").finish_non_exhaustive()
    }
}
