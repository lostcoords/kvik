//! The handle of the context.

use std::any::TypeId;
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

/// The handle of the context of an [`Engine`](crate::Engine). It is `Copy`: a copy holds no reference.
#[derive(Clone, Copy)]
pub struct Ctx<'js> {
    raw: NonNull<qjs::JSContext>,
    /// Makes `'js` invariant. It ties a value to a borrow of an engine. It cannot tell two engines apart, so
    /// [`Engine::new`](crate::Engine::new) panics on a second live engine on a thread, and `Ctx` is not `Send`.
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
        if qjs::JS_IsException(raw) {
            Err(Thrown)
        } else {
            // SAFETY: the caller gives an owned value of this context.
            Ok(unsafe { self.value(raw) })
        }
    }

    /// `undefined`.
    pub fn undefined(self) -> Value<'js> {
        // SAFETY: `undefined` holds no reference.
        unsafe { self.value(qjs::JS_UNDEFINED) }
    }

    /// `null`.
    pub fn null(self) -> Value<'js> {
        // SAFETY: `null` holds no reference.
        unsafe { self.value(qjs::JS_MKVAL(qjs::JS_TAG_NULL, 0)) }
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
        self.eval_flags(source.to_owned(), file, qjs::JS_EVAL_TYPE_GLOBAL)
    }

    /// The value of the JSON text `text`, as `JSON.parse` gives it. `file` names the text in a `SyntaxError`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] with a `SyntaxError` when `text` is not JSON.
    pub fn parse_json(self, text: &str, file: &str) -> Result<Value<'js>> {
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
        let file = c_string(file);
        // SAFETY: QuickJS reads `text.len()` bytes, which end with the zero byte that it needs.
        unsafe {
            self.check(qjs::JS_ParseJSON(
                self.as_ptr(),
                bytes.as_ptr().cast(),
                text.len(),
                file.as_ptr(),
            ))
        }
    }

    /// Run or compile `source` with the name `file`, as the `JS_EVAL_*` `flags` say.
    pub(crate) fn eval_flags(self, source: String, file: &str, flags: u32) -> Result<Value<'js>> {
        let mut bytes = source.into_bytes();
        let length = bytes.len();
        bytes.push(0);
        let file = c_string(file);
        // SAFETY: QuickJS reads `length` bytes of the source, which ends with the zero byte that QuickJS needs.
        unsafe {
            self.check(qjs::JS_Eval(
                self.as_ptr(),
                bytes.as_ptr().cast(),
                length,
                file.as_ptr(),
                flags.cast_signed(),
            ))
        }
    }

    /// The bytes that the engine allocated, and the bytes that its values use, as `JS_ComputeMemoryUsage` counts
    /// them: the `heapTotal` and the `heapUsed` of `process.memoryUsage` of Node.
    pub fn memory_usage(self) -> (u64, u64) {
        let mut usage = std::mem::MaybeUninit::<qjs::JSMemoryUsage>::zeroed();
        // SAFETY: the context is alive, and QuickJS fills each field of the zeroed record.
        let usage = unsafe {
            qjs::JS_ComputeMemoryUsage(qjs::JS_GetRuntime(self.as_ptr()), usage.as_mut_ptr());
            usage.assume_init()
        };
        let bytes = |count: i64| u64::try_from(count).unwrap_or(0);
        (bytes(usage.malloc_size), bytes(usage.memory_used_size))
    }

    /// Keep `value` in the engine as the data of its type `T`, for the natives that read it with
    /// [`Ctx::userdata`]. A later value of the type replaces it. The engine drops the data before it frees its
    /// objects, so a [`Persistent`](crate::Persistent) in it frees its value.
    pub fn set_userdata<T: 'static>(self, value: T) {
        let replaced = self
            .shared()
            .userdata
            .borrow_mut()
            .insert(TypeId::of::<T>(), Rc::new(value));
        drop(replaced);
    }

    /// The data of type `T` that [`Ctx::set_userdata`] keeps, or `None` when the engine has none.
    pub fn userdata<T: 'static>(self) -> Option<Rc<T>> {
        let data = self.shared().userdata.borrow().get(&TypeId::of::<T>()).cloned()?;
        data.downcast().ok()
    }

    /// Throw `value`.
    pub fn throw(self, value: Value<'js>) -> Thrown {
        // SAFETY: `JS_Throw` takes the reference of the value.
        unsafe { qjs::JS_Throw(self.as_ptr(), value.into_raw()) };
        Thrown
    }

    /// Throw a `TypeError` with `message`.
    pub fn throw_type_error(self, message: &str) -> Thrown {
        self.throw_new("TypeError", message)
    }

    /// Throw a `RangeError` with `message`.
    pub fn throw_range_error(self, message: &str) -> Thrown {
        self.throw_new("RangeError", message)
    }

    /// Throw a `SyntaxError` with `message`.
    pub fn throw_syntax_error(self, message: &str) -> Thrown {
        self.throw_new("SyntaxError", message)
    }

    /// Throw an `Error` with `message`.
    pub fn throw_error(self, message: &str) -> Thrown {
        self.throw_new("Error", message)
    }

    /// A new `Error` with `message`, which holds the stack of the call.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn new_error(self, message: &str) -> Result<Object<'js>> {
        self.construct_error("Error", message).map(Object::from_value_unchecked)
    }

    /// `new <class>(message)`, with the global error class `class`. The constructor keeps the whole message, where the
    /// `JS_Throw*Error` functions of QuickJS cut it at 255 bytes.
    pub(crate) fn construct_error(self, class: &str, message: &str) -> Result<Value<'js>> {
        self.globals()
            .get::<crate::Function<'js>>(class)
            .and_then(|class| class.construct(&[crate::IntoJs::into_js(message, self)?]))
    }

    /// Throw `new <class>(message)`, as [`Ctx::construct_error`] makes it.
    fn throw_new(self, class: &str, message: &str) -> Thrown {
        match self.construct_error(class, message) {
            Ok(error) => self.throw(error),
            Err(thrown) => thrown,
        }
    }

    /// Take the exception that waits in the context: the value of the last [`Thrown`].
    pub fn catch(self) -> Value<'js> {
        // SAFETY: QuickJS gives the exception with its reference, and `JS_UNINITIALIZED`, which holds none, when none
        // waits.
        let raw = unsafe { qjs::JS_GetException(self.as_ptr()) };
        if qjs::JS_VALUE_GET_TAG(raw) == qjs::JS_TAG_UNINITIALIZED {
            return self.undefined();
        }
        // SAFETY: the exception is a value of this context with its reference.
        unsafe { self.value(raw) }
    }
}

/// `text` as a C string, cut at its first zero byte.
pub(crate) fn c_string(text: &str) -> std::ffi::CString {
    let end = text.find('\0').unwrap_or(text.len());
    std::ffi::CString::new(&text[..end]).unwrap_or_default()
}
