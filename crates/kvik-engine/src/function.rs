//! Functions: calls of JavaScript functions, and native functions written in Rust.

use std::ffi::c_int;
use std::fmt;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;

use kvik_engine_sys as qjs;

use crate::args::Args;
use crate::class::CLOSURE_CLASS;
use crate::convert::IntoJs;
use crate::ctx::{Ctx, c_string};
use crate::error::{Result, Thrown};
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
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn new<F>(ctx: Ctx<'js>, name: &str, length: u32, f: F) -> Result<Self>
    where
        F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>> + 'static,
    {
        let length = c_int::try_from(length).unwrap_or(c_int::MAX);
        if size_of::<F>() == 0 {
            std::mem::forget(f);
            let name = c_string(name);
            // SAFETY: the trampoline makes the closure of `F`, which has no state.
            let function = unsafe {
                ctx.check(qjs::JS_NewCFunction2(
                    ctx.as_ptr(),
                    Some(stateless::<F>),
                    name.as_ptr(),
                    length,
                    qjs::JSCFunctionEnum_JS_CFUNC_generic,
                    0,
                ))?
            };
            return Ok(Self(Object::from_value_unchecked(function)));
        }

        // SAFETY: the holder object owns the boxed closure from here on, and its finalizer drops it.
        unsafe {
            let holder = ctx.check(qjs::JS_NewObjectClass(ctx.as_ptr(), CLOSURE_CLASS))?;
            let boxed = Box::into_raw(Box::new(Holder {
                drop: drop_holder::<F>,
                f,
            }));
            qjs::JS_SetOpaque(holder.as_raw(), boxed.cast());
            let mut data = [holder.as_raw()];
            let function = ctx.check(qjs::JS_NewCFunctionData(
                ctx.as_ptr(),
                Some(stateful::<F>),
                length,
                0,
                1,
                data.as_mut_ptr(),
            ))?;
            let function = Self(Object::from_value_unchecked(function));
            let status = qjs::JS_DefinePropertyValueStr(
                ctx.as_ptr(),
                function.as_raw(),
                c"name".as_ptr(),
                name.into_js(ctx)?.into_raw(),
                qjs::JS_PROP_CONFIGURABLE.cast_signed(),
            );
            if status < 0 {
                return Err(Thrown);
            }
            Ok(function)
        }
    }

    /// The function of `value`, or `None` when `value` cannot be called.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        (value.type_of() == Type::Function).then(|| Self(Object::from_value_unchecked(value)))
    }

    /// Call the function with `this` as `undefined`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the function throws.
    pub fn call(&self, args: &[Value<'js>]) -> Result<Value<'js>> {
        self.call_with_this(&self.ctx().undefined(), args)
    }

    /// Call the function with `this`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the function throws.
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

/// The boxed closure of a native function with state. `drop` comes first, so the finalizer finds it without the type.
#[repr(C)]
struct Holder<F> {
    drop: unsafe fn(*mut ()),
    f: F,
}

/// Drop the boxed [`Holder`] at `holder`.
///
/// # Safety
///
/// `holder` came from `Box::into_raw` of a `Holder<F>`, and nothing uses it after.
unsafe fn drop_holder<F>(holder: *mut ()) {
    // SAFETY: the caller gives the box of a `Holder<F>`.
    drop(unsafe { Box::from_raw(holder.cast::<Holder<F>>()) });
}

/// The finalizer of the holder class: drop the closure.
pub(crate) unsafe extern "C" fn finalize_closure(_runtime: *mut qjs::JSRuntime, value: qjs::JSValue) {
    // SAFETY: `Function::new` sets the opaque pointer of each holder to the box of its closure, which starts with its
    // drop function.
    unsafe {
        let holder = qjs::JS_GetOpaque(value, CLOSURE_CLASS);
        let drop_function = holder.cast::<unsafe fn(*mut ())>().read();
        drop_function(holder.cast());
    }
}

/// Call the closure `F`, which has no state.
unsafe extern "C" fn stateless<F>(
    ctx: *mut qjs::JSContext,
    _this: qjs::JSValue,
    count: c_int,
    values: *mut qjs::JSValue,
) -> qjs::JSValue
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>> + 'static,
{
    // SAFETY: `Function::new` uses this trampoline only when `F` has no state, and any aligned non-null pointer is the
    // place of a value of a type with no bytes. QuickJS calls with a live context and `count` live arguments.
    unsafe { invoke(NonNull::<F>::dangling().as_ref(), ctx, count, values) }
}

/// Call the closure `F` that the holder in `data` keeps.
unsafe extern "C" fn stateful<F>(
    ctx: *mut qjs::JSContext,
    _this: qjs::JSValue,
    count: c_int,
    values: *mut qjs::JSValue,
    _magic: c_int,
    data: *mut qjs::JSValue,
) -> qjs::JSValue
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>> + 'static,
{
    // SAFETY: the function data holds the holder of an `F`, which lives while the function does.
    unsafe {
        let holder = qjs::JS_GetOpaque(*data, CLOSURE_CLASS).cast::<Holder<F>>();
        invoke(&(*holder).f, ctx, count, values)
    }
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
