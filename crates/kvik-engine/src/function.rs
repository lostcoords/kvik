//! Functions: calls of JavaScript functions, and native functions written in Rust.

use std::ffi::{c_int, c_void};
use std::fmt;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

use kvik_engine_sys as qjs;

use crate::args::Args;
use crate::ctx::{Ctx, c_string};
use crate::error::Result;
use crate::object::Object;
use crate::value::{Type, Value};

/// A JavaScript function.
#[derive(Clone)]
pub struct Function<'js>(Object<'js>);

impl<'js> Function<'js> {
    /// The native function `f`, with the name `name` and `length` as the number of its parameters. `f` runs at each
    /// call with the arguments; its `Err` throws the exception that waits in the context.
    ///
    /// A function that captures nothing costs no allocation: QuickJS calls it as a plain C function. A capture lives
    /// in an object of the function, and drops with it. A panic of `f` throws an `Error`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn new<F>(ctx: Ctx<'js>, name: &str, length: u16, f: F) -> Result<Self>
    where
        F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>> + 'static,
    {
        let name = c_string(name);
        let closure = Box::into_raw(Box::new(f));
        // SAFETY: the function owns the boxed closure, and QuickJS calls `drop_closure` once when the function dies.
        // When the call fails before the function exists, the box leaks: only an engine out of memory fails there.
        unsafe {
            ctx.check(qjs::JS_NewCClosure(
                ctx.as_ptr(),
                Some(call::<F>),
                name.as_ptr(),
                Some(drop_closure::<F>),
                c_int::from(length),
                0,
                closure.cast(),
            ))
            .map(Self::from_value_unchecked)
        }
    }

    /// The function of `value`, which can be called.
    pub(crate) fn from_value_unchecked(value: Value<'js>) -> Self {
        Self(Object::from_value_unchecked(value))
    }

    /// The function of `value`, or `None` when `value` cannot be called.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        (value.type_of() == Type::Function).then(|| Self(Object::from_value_unchecked(value)))
    }

    /// Call the function with `this` as `undefined`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the function throws.
    pub fn call(&self, args: &[Value<'js>]) -> Result<Value<'js>> {
        self.call_with_this(&self.ctx().undefined(), args)
    }

    /// Call the function with `this`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the function throws.
    pub fn call_with_this(&self, this: &Value<'js>, args: &[Value<'js>]) -> Result<Value<'js>> {
        let ctx = self.ctx();
        let mut raw: Vec<qjs::JSValue> = args.iter().map(Value::as_raw).collect();
        let count = c_int::try_from(raw.len()).unwrap_or(c_int::MAX);
        // SAFETY: `JS_Call` borrows the function, `this`, and the arguments, and gives an owned result.
        unsafe {
            ctx.check(qjs::JS_Call(
                ctx.as_ptr(),
                self.as_raw(),
                this.as_raw(),
                count,
                raw.as_mut_ptr(),
            ))
        }
    }

    /// Call the function as a constructor, as `new` does.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the function is no constructor or throws.
    pub fn construct(&self, args: &[Value<'js>]) -> Result<Value<'js>> {
        let ctx = self.ctx();
        let mut raw: Vec<qjs::JSValue> = args.iter().map(Value::as_raw).collect();
        let count = c_int::try_from(raw.len()).unwrap_or(c_int::MAX);
        // SAFETY: `JS_CallConstructor` borrows the function and the arguments, and gives an owned result.
        unsafe {
            ctx.check(qjs::JS_CallConstructor(
                ctx.as_ptr(),
                self.as_raw(),
                count,
                raw.as_mut_ptr(),
            ))
        }
    }

    /// The value of the function.
    pub fn into_value(self) -> Value<'js> {
        self.0.into_value()
    }
}

impl<'js> Deref for Function<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

impl fmt::Debug for Function<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Function").finish_non_exhaustive()
    }
}

/// Drop the boxed closure `F` of a function that dies.
unsafe extern "C" fn drop_closure<F>(closure: *mut c_void) {
    // SAFETY: `Function::new` gave the box of an `F`, and QuickJS frees it once.
    drop(unsafe { Box::from_raw(closure.cast::<F>()) });
}

/// Call the boxed closure `F` of a function.
unsafe extern "C" fn call<F>(
    ctx: *mut qjs::JSContext,
    _this: qjs::JSValue,
    count: c_int,
    values: *mut qjs::JSValue,
    _magic: c_int,
    closure: *mut c_void,
) -> qjs::JSValue
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>> + 'static,
{
    // SAFETY: the function keeps the box of its `F` while it can be called, and QuickJS gives `count` live arguments.
    unsafe { invoke(&*closure.cast::<F>(), ctx, count, values) }
}

/// Run `f` with the arguments of a call, and give its result to QuickJS.
///
/// # Safety
///
/// `ctx` is a live context, and `values` holds `count` live arguments.
unsafe fn invoke<F>(f: &F, ctx: *mut qjs::JSContext, count: c_int, values: *mut qjs::JSValue) -> qjs::JSValue
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>>,
{
    // SAFETY: QuickJS gives a live context and live arguments for the call.
    unsafe {
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        let values = match usize::try_from(count) {
            Ok(count) if count > 0 => std::slice::from_raw_parts(values, count),
            _ => &[],
        };
        let args = Args::new(ctx, values);
        guarded(ctx, "a native function", || f(ctx, &args)).map_or(qjs::JS_EXCEPTION, Value::into_raw)
    }
}

/// Run `f`, a callback of the host. A panic of `f` throws an `Error` in place of an unwind through C.
pub(crate) fn guarded<T>(ctx: Ctx<'_>, what: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no message");
        Err(ctx.throw_error(&format!("{what} panicked: {message}")))
    })
}
