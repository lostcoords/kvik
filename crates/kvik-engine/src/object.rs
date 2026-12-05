//! Objects and arrays.

use std::fmt;
use std::ops::Deref;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs};
use crate::ctx::{Ctx, c_string};
use crate::error::Result;
use crate::value::{Type, Value};

/// A JavaScript object, a function or an array included.
#[derive(Clone)]
pub struct Object<'js>(Value<'js>);

impl<'js> Object<'js> {
    /// A new plain object.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn new(ctx: Ctx<'js>) -> Result<Self> {
        // SAFETY: QuickJS gives a new object, or the exception marker.
        unsafe { ctx.check(qjs::JS_NewObject(ctx.as_ptr())).map(Self) }
    }

    /// The object of `value`, or `None` when `value` is no object.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        value.is_object().then_some(Self(value))
    }

    /// The object of `value`, which is an object.
    pub(crate) fn from_value_unchecked(value: Value<'js>) -> Self {
        debug_assert!(value.is_object());
        Self(value)
    }

    /// The value of the object.
    pub fn into_value(self) -> Value<'js> {
        self.0
    }

    /// The property `key`, as `T`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when a getter throws or the value is no `T`.
    pub fn get<T: FromJs<'js>>(&self, key: &str) -> Result<T> {
        let ctx = self.ctx();
        let key = c_string(key);
        // SAFETY: QuickJS gives the property with a new reference, or the exception marker.
        let value = unsafe { ctx.check(qjs::JS_GetPropertyStr(ctx.as_ptr(), self.as_raw(), key.as_ptr()))? };
        T::from_js(&value)
    }

    /// Set the property `key` to `value`, as an assignment does.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when a setter throws or the object is frozen.
    pub fn set(&self, key: &str, value: impl IntoJs<'js>) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        let key = c_string(key);
        // SAFETY: `JS_SetPropertyStr` takes the reference of the value.
        let status = unsafe { qjs::JS_SetPropertyStr(ctx.as_ptr(), self.as_raw(), key.as_ptr(), value.into_raw()) };
        if status < 0 { Err(crate::Thrown) } else { Ok(()) }
    }

    /// Define the property `key` as `value`: writable and configurable, and enumerable when `enumerable` is true.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the object refuses the property.
    pub fn define(&self, key: &str, value: impl IntoJs<'js>, enumerable: bool) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        let key = c_string(key);
        let mut flags = qjs::JS_PROP_WRITABLE | qjs::JS_PROP_CONFIGURABLE;
        if enumerable {
            flags |= qjs::JS_PROP_ENUMERABLE;
        }
        // SAFETY: `JS_DefinePropertyValueStr` takes the reference of the value.
        let status = unsafe {
            qjs::JS_DefinePropertyValueStr(
                ctx.as_ptr(),
                self.as_raw(),
                key.as_ptr(),
                value.into_raw(),
                flags.cast_signed(),
            )
        };
        if status < 0 { Err(crate::Thrown) } else { Ok(()) }
    }
}

impl<'js> Deref for Object<'js> {
    type Target = Value<'js>;

    fn deref(&self) -> &Value<'js> {
        &self.0
    }
}

impl fmt::Debug for Object<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Object").field(&self.0.type_of()).finish()
    }
}

/// A JavaScript array.
#[derive(Clone)]
pub struct Array<'js>(Object<'js>);

impl<'js> Array<'js> {
    /// A new empty array.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory.
    pub fn new(ctx: Ctx<'js>) -> Result<Self> {
        // SAFETY: QuickJS gives a new array, or the exception marker.
        unsafe {
            ctx.check(qjs::JS_NewArray(ctx.as_ptr()))
                .map(|value| Self(Object(value)))
        }
    }

    /// The array of `value`, or `None` when `value` is no array.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        (value.type_of() == Type::Array).then_some(Self(Object(value)))
    }

    /// The length of the array.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the length getter throws.
    pub fn len(&self) -> Result<u32> {
        let mut length = 0;
        // SAFETY: QuickJS writes the length.
        let status = unsafe { qjs::JS_GetLength(self.ctx().as_ptr(), self.as_raw(), &raw mut length) };
        if status < 0 {
            return Err(crate::Thrown);
        }
        Ok(u32::try_from(length).unwrap_or(u32::MAX))
    }

    /// Whether the array has no element.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the length getter throws.
    pub fn is_empty(&self) -> Result<bool> {
        self.len().map(|length| length == 0)
    }

    /// The element at `index`, as `T`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when a getter throws or the element is no `T`.
    pub fn get<T: FromJs<'js>>(&self, index: u32) -> Result<T> {
        let ctx = self.ctx();
        // SAFETY: QuickJS gives the element with a new reference, or the exception marker.
        let value = unsafe { ctx.check(qjs::JS_GetPropertyUint32(ctx.as_ptr(), self.as_raw(), index))? };
        T::from_js(&value)
    }

    /// Set the element at `index` to `value`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when a setter throws.
    pub fn set(&self, index: u32, value: impl IntoJs<'js>) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        // SAFETY: `JS_SetPropertyUint32` takes the reference of the value.
        let status = unsafe { qjs::JS_SetPropertyUint32(ctx.as_ptr(), self.as_raw(), index, value.into_raw()) };
        if status < 0 { Err(crate::Thrown) } else { Ok(()) }
    }

    /// The object of the array.
    pub fn into_object(self) -> Object<'js> {
        self.0
    }
}

impl<'js> Deref for Array<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

impl fmt::Debug for Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Array").finish_non_exhaustive()
    }
}
