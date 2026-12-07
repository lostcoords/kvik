//! A JavaScript value with one reference.

use std::fmt;
use std::mem::ManuallyDrop;

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;

/// The type of a value, as `typeof` gives it, with `null` and arrays apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    /// `undefined`, and a missing argument.
    Undefined,
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool,
    /// A number: an integer or a float.
    Number,
    /// A `BigInt`.
    BigInt,
    /// A string.
    String,
    /// A symbol.
    Symbol,
    /// A function: an object that can be called.
    Function,
    /// An array.
    Array,
    /// Any other object.
    Object,
    /// A value that a script never sees, such as a compiled module.
    Other,
}

impl fmt::Display for Type {
    /// The name of the type as an error message gives it: the name of `typeof`, with `null` and `array` apart.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Undefined => "undefined",
            Self::Null => "null",
            Self::Bool => "boolean",
            Self::Number => "number",
            Self::BigInt => "bigint",
            Self::String => "string",
            Self::Symbol => "symbol",
            Self::Function => "function",
            Self::Array => "array",
            Self::Object => "object",
            Self::Other => "an engine value",
        })
    }
}

/// A JavaScript value that holds one reference. A clone adds a reference, and a drop frees one.
pub struct Value<'js> {
    ctx: Ctx<'js>,
    raw: qjs::JSValue,
}

impl<'js> Value<'js> {
    /// The value of `raw`, which gives its reference to the value.
    ///
    /// # Safety
    ///
    /// `raw` is a value of `ctx` with one reference that the caller owns, and not an exception marker.
    pub(crate) unsafe fn from_raw(ctx: Ctx<'js>, raw: qjs::JSValue) -> Self {
        Self { ctx, raw }
    }

    /// A view of `raw` that frees no reference: an argument or `this` of a native call.
    ///
    /// # Safety
    ///
    /// `raw` is a value of `ctx` that stays alive while the view does.
    pub(crate) unsafe fn borrowed(ctx: Ctx<'js>, raw: qjs::JSValue) -> ManuallyDrop<Self> {
        ManuallyDrop::new(Self { ctx, raw })
    }

    /// The raw value, which gives its reference to the caller.
    pub(crate) fn into_raw(self) -> qjs::JSValue {
        ManuallyDrop::new(self).raw
    }

    /// The raw value, still owned by `self`.
    pub(crate) fn as_raw(&self) -> qjs::JSValue {
        self.raw
    }

    /// Whether this value is a JavaScript `Proxy`.
    pub fn is_proxy(&self) -> bool {
        // SAFETY: `self.raw` is a live value owned by this context; `JS_IsProxy` inspects only its tag/class.
        unsafe { qjs::JS_IsProxy(self.raw) }
    }

    /// The handle of the context of the value.
    pub fn ctx(&self) -> Ctx<'js> {
        self.ctx
    }

    /// The type of the value.
    pub fn type_of(&self) -> Type {
        match qjs::JS_VALUE_GET_NORM_TAG(self.raw) {
            qjs::JS_TAG_UNDEFINED => Type::Undefined,
            qjs::JS_TAG_NULL => Type::Null,
            qjs::JS_TAG_BOOL => Type::Bool,
            qjs::JS_TAG_INT | qjs::JS_TAG_FLOAT64 => Type::Number,
            qjs::JS_TAG_BIG_INT | qjs::JS_TAG_SHORT_BIG_INT => Type::BigInt,
            qjs::JS_TAG_STRING | qjs::JS_TAG_STRING_ROPE => Type::String,
            qjs::JS_TAG_SYMBOL => Type::Symbol,
            // SAFETY: the check reads the live object of this context.
            qjs::JS_TAG_OBJECT if unsafe { qjs::JS_IsFunction(self.ctx.as_ptr(), self.raw) } => Type::Function,
            // SAFETY: the check reads the live object.
            qjs::JS_TAG_OBJECT if unsafe { qjs::JS_IsArray(self.raw) } => Type::Array,
            qjs::JS_TAG_OBJECT => Type::Object,
            _ => Type::Other,
        }
    }

    /// Whether the value is `undefined`.
    pub fn is_undefined(&self) -> bool {
        qjs::JS_IsUndefined(self.raw)
    }

    /// Whether the value is an object, a function included.
    pub fn is_object(&self) -> bool {
        qjs::JS_IsObject(self.raw)
    }

    /// The object of the value, with a new reference, or `None` when the value is no object.
    pub fn as_object(&self) -> Option<crate::Object<'js>> {
        crate::Object::from_value(self.clone())
    }

    /// Whether the value is an `Error`.
    pub fn is_error(&self) -> bool {
        // SAFETY: the check reads only the value.
        unsafe { qjs::JS_IsError(self.raw) }
    }

    /// Whether the value is an uncatchable error: the throw of an interrupt, which no `catch` of a script takes.
    pub fn is_uncatchable(&self) -> bool {
        // SAFETY: the check reads only the value.
        unsafe { qjs::JS_IsUncatchableError(self.raw) }
    }

    /// The boolean of the value, or `None` when it is not a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        qjs::JS_IsBool(self.raw).then(|| qjs::JS_VALUE_GET_BOOL(self.raw))
    }

    /// The number of the value, or `None` when it is not a number.
    pub fn as_number(&self) -> Option<f64> {
        match qjs::JS_VALUE_GET_NORM_TAG(self.raw) {
            qjs::JS_TAG_INT => Some(f64::from(qjs::JS_VALUE_GET_INT(self.raw))),
            qjs::JS_TAG_FLOAT64 => Some(qjs::JS_VALUE_GET_FLOAT64(self.raw)),
            _ => None,
        }
    }

    /// Whether the value is the same value as `other`, as `Object.is` checks.
    pub fn is_same(&self, other: &Value<'js>) -> bool {
        // SAFETY: the check reads both values of this context.
        unsafe { qjs::JS_IsSameValue(self.ctx.as_ptr(), self.raw, other.raw) }
    }
}

impl AsRef<Self> for Value<'_> {
    fn as_ref(&self) -> &Self {
        self
    }
}

impl Clone for Value<'_> {
    fn clone(&self) -> Self {
        // SAFETY: the new reference belongs to the clone.
        unsafe { Self::from_raw(self.ctx, qjs::JS_DupValue(self.ctx.as_ptr(), self.raw)) }
    }
}

impl Drop for Value<'_> {
    fn drop(&mut self) {
        // SAFETY: the value owns one reference, and the context outlives `'js`.
        unsafe { qjs::JS_FreeValue(self.ctx.as_ptr(), self.raw) }
    }
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Value").field(&self.type_of()).finish()
    }
}
