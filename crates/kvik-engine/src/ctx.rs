//! The handle of the context.

use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;

use kvik_engine_sys as qjs;

use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

/// The handle of the context of an [`Engine`](crate::Engine). It is `Copy`: a copy holds no reference.
#[derive(Clone, Copy)]
pub struct Ctx<'js> {
    raw: NonNull<qjs::JSContext>,
    /// Makes `'js` invariant, so a value of one engine borrow never passes as a value of another.
    _scope: PhantomData<fn(&'js ()) -> &'js ()>,
}

impl fmt::Debug for Ctx<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ctx").finish_non_exhaustive()
    }
}

impl<'js> Ctx<'js> {
    /// The handle of `raw`.
    ///
    /// # Safety
    ///
    /// `raw` is the live context of an engine, and stays alive for `'js`.
    pub(crate) unsafe fn from_raw(raw: NonNull<qjs::JSContext>) -> Self {
        Self {
            raw,
            _scope: PhantomData,
        }
    }

    /// The raw context.
    pub(crate) fn as_ptr(self) -> *mut qjs::JSContext {
        self.raw.as_ptr()
    }

    /// The value of `raw`, which gives its reference to the value.
    ///
    /// # Safety
    ///
    /// `raw` is a value of this context with one reference that the caller owns, and not an exception marker.
    pub(crate) unsafe fn value(self, raw: qjs::JSValue) -> Value<'js> {
        // SAFETY: the caller gives the reference.
        unsafe { Value::from_raw(self, raw) }
    }

    /// The value of `raw`, or [`Thrown`] when `raw` is the exception marker.
    ///
    /// # Safety
    ///
    /// `raw` is the owned result of a call of QuickJS in this context.
    pub(crate) unsafe fn check(self, raw: qjs::JSValue) -> Result<Value<'js>> {
        // SAFETY: the caller gives a result of QuickJS.
        unsafe {
            if qjs::JS_IsException(raw) {
                Err(Thrown)
            } else {
                Ok(self.value(raw))
            }
        }
    }

    /// `undefined`.
    pub fn undefined(self) -> Value<'js> {
        // SAFETY: `undefined` holds no reference.
        unsafe { self.value(qjs::JS_UNDEFINED) }
    }

    /// The global object.
    pub fn globals(self) -> Object<'js> {
        // SAFETY: QuickJS gives a new reference to the global object.
        unsafe { Object::from_value_unchecked(self.value(qjs::JS_GetGlobalObject(self.as_ptr()))) }
    }

    /// Run `source` as a script with the name `file`, and give the value of its last statement.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the script does not parse or throws.
    pub fn eval(self, source: &str, file: &str) -> Result<Value<'js>> {
        let terminated = [source.as_bytes(), b"\0"].concat();
        let file = c_string(file);
        // SAFETY: QuickJS reads `source.len()` bytes of the source, which `terminated` ends with the zero byte that
        // QuickJS needs.
        unsafe {
            self.check(qjs::JS_Eval(
                self.as_ptr(),
                terminated.as_ptr().cast(),
                source.len() as u64,
                file.as_ptr(),
                qjs::JS_EVAL_TYPE_GLOBAL.cast_signed(),
            ))
        }
    }

    /// Throw `value`.
    pub fn throw(self, value: Value<'js>) -> Thrown {
        // SAFETY: `JS_Throw` takes the reference of the value.
        unsafe { qjs::JS_Throw(self.as_ptr(), value.into_raw()) };
        Thrown
    }

    /// Throw a `TypeError` with `message`.
    pub fn throw_type_error(self, message: &str) -> Thrown {
        // SAFETY: the format reads one C string.
        unsafe { qjs::JS_ThrowTypeError(self.as_ptr(), c"%s".as_ptr(), c_string(message).as_ptr()) };
        Thrown
    }

    /// Throw a `RangeError` with `message`.
    pub fn throw_range_error(self, message: &str) -> Thrown {
        // SAFETY: the format reads one C string.
        unsafe { qjs::JS_ThrowRangeError(self.as_ptr(), c"%s".as_ptr(), c_string(message).as_ptr()) };
        Thrown
    }

    /// Throw an `Error` with `message`.
    pub fn throw_error(self, message: &str) -> Thrown {
        // SAFETY: `JS_NewError` gives a new error object.
        let error = unsafe { Object::from_value_unchecked(self.value(qjs::JS_NewError(self.as_ptr()))) };
        match error.define("message", message, false) {
            Ok(()) => self.throw(error.into_value()),
            Err(thrown) => thrown,
        }
    }

    /// Take the exception that waits in the context: the value of the last [`Thrown`].
    pub fn catch(self) -> Value<'js> {
        // SAFETY: QuickJS gives the exception with its reference, and `undefined` when none waits.
        unsafe { self.value(qjs::JS_GetException(self.as_ptr())) }
    }
}

/// `text` as a C string, cut at its first zero byte.
pub(crate) fn c_string(text: &str) -> std::ffi::CString {
    let end = text.find('\0').unwrap_or(text.len());
    std::ffi::CString::new(&text[..end]).unwrap_or_default()
}
