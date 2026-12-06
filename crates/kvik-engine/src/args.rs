//! The arguments of a native call.

use std::fmt;
use std::mem::ManuallyDrop;

use kvik_engine_sys as qjs;

use crate::convert::FromJs;
use crate::ctx::Ctx;
use crate::error::Result;
use crate::value::Value;

/// The arguments of a call of a native function. A missing argument reads as `undefined`.
pub struct Args<'a, 'js> {
    ctx: Ctx<'js>,
    values: &'a [qjs::JSValue],
}

impl<'a, 'js> Args<'a, 'js> {
    /// The arguments of a call.
    ///
    /// # Safety
    ///
    /// Each value of `values` is a value of `ctx` that stays alive for `'a`.
    pub(crate) unsafe fn new(ctx: Ctx<'js>, values: &'a [qjs::JSValue]) -> Self {
        Self { ctx, values }
    }

    /// A view of the argument at `index`, which is `undefined` when the caller gave none.
    fn view(&self, index: usize) -> ManuallyDrop<Value<'js>> {
        let raw = self.values.get(index).copied().unwrap_or(qjs::JS_UNDEFINED);
        // SAFETY: the caller of `new` keeps the arguments alive for the call.
        unsafe { Value::borrowed(self.ctx, raw) }
    }

    /// How many arguments the caller gave.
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
        T::from_js(&self.view(index))
    }

    /// The argument at `index`, or `undefined` when the caller gave none.
    pub fn value(&self, index: usize) -> Value<'js> {
        Value::clone(&self.view(index))
    }
}

impl fmt::Debug for Args<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Args").field("len", &self.values.len()).finish()
    }
}
