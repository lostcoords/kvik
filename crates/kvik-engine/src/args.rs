//! The arguments of a native call.

use std::fmt;

use kvik_engine_sys as qjs;

use crate::convert::FromJs;
use crate::ctx::Ctx;
use crate::error::Result;
use crate::value::Value;

/// The arguments and `this` of a call of a native function. A missing argument reads as `undefined`.
pub struct Args<'a, 'js> {
    ctx: Ctx<'js>,
    this: qjs::JSValue,
    values: &'a [qjs::JSValue],
}

impl<'a, 'js> Args<'a, 'js> {
    /// The arguments of a call.
    ///
    /// # Safety
    ///
    /// `this` and each value of `values` are values of `ctx` that stay alive for `'a`.
    pub(crate) unsafe fn new(ctx: Ctx<'js>, this: qjs::JSValue, values: &'a [qjs::JSValue]) -> Self {
        Self { ctx, this, values }
    }

    /// The handle of the context.
    pub fn ctx(&self) -> Ctx<'js> {
        self.ctx
    }

    /// The number of arguments that the caller gave.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether the caller gave no argument.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// The argument at `index`, as `T`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` that names the argument when it is no `T`.
    pub fn get<T: FromJs<'js>>(&self, index: usize) -> Result<T> {
        let raw = self.values.get(index).copied().unwrap_or(qjs::JS_UNDEFINED);
        // SAFETY: the caller keeps the arguments alive for the call.
        let view = unsafe { Value::borrowed(self.ctx, raw) };
        T::from_js(&view)
    }

    /// The argument at `index`, or `undefined` when the caller gave none.
    pub fn value(&self, index: usize) -> Value<'js> {
        self.get(index).unwrap_or_else(|_| self.ctx.undefined())
    }

    /// The arguments from `start` on.
    pub fn rest(&self, start: usize) -> Vec<Value<'js>> {
        (start..self.values.len()).map(|index| self.value(index)).collect()
    }

    /// `this` of the call.
    pub fn this(&self) -> Value<'js> {
        // SAFETY: the caller keeps `this` alive for the call.
        let view = unsafe { Value::borrowed(self.ctx, self.this) };
        Value::clone(&view)
    }
}

impl fmt::Debug for Args<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Args").field("len", &self.values.len()).finish()
    }
}
