//! Objects and arrays.

use std::fmt;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs};
use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::value::{Type, Value};

/// `Ok` when the `status` of a QuickJS call is not negative, and [`Thrown`] when the call threw.
fn succeeded(status: i32) -> Result<()> {
    if status < 0 { Err(Thrown) } else { Ok(()) }
}

/// The atom of a property key, with all of its bytes: a key with a zero byte is its own key. The drop frees it.
struct Atom<'js> {
    ctx: Ctx<'js>,
    raw: qjs::JSAtom,
}

impl<'js> Atom<'js> {
    fn new(ctx: Ctx<'js>, key: &str) -> Result<Self> {
        // SAFETY: QuickJS reads `key.len()` bytes, and gives the null atom when it is out of memory.
        let raw = unsafe { qjs::JS_NewAtomLen(ctx.as_ptr(), key.as_ptr().cast(), key.len()) };
        if raw == qjs::JS_ATOM_NULL {
            Err(Thrown)
        } else {
            Ok(Self { ctx, raw })
        }
    }
}

impl Drop for Atom<'_> {
    fn drop(&mut self) {
        // SAFETY: the atom holds one reference.
        unsafe { qjs::JS_FreeAtom(self.ctx.as_ptr(), self.raw) }
    }
}

/// A JavaScript object, a function or an array included.
#[derive(Clone)]
pub struct Object<'js>(Value<'js>);

impl<'js> Object<'js> {
    /// A new plain object.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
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

    /// The handle of the context of the object.
    pub fn ctx(&self) -> Ctx<'js> {
        self.0.ctx()
    }

    /// The value of the object.
    pub fn as_value(&self) -> &Value<'js> {
        &self.0
    }

    /// The value of the object, which takes its reference.
    pub fn into_value(self) -> Value<'js> {
        self.0
    }

    /// The raw value, still owned by `self`.
    pub(crate) fn as_raw(&self) -> qjs::JSValue {
        self.0.as_raw()
    }

    /// The property `key`, as `T`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when a getter throws or the value is no `T`.
    pub fn get<T: FromJs<'js>>(&self, key: &str) -> Result<T> {
        let ctx = self.ctx();
        let key = Atom::new(ctx, key)?;
        // SAFETY: QuickJS gives the property with a new reference, or the exception marker.
        let value = unsafe { ctx.check(qjs::JS_GetProperty(ctx.as_ptr(), self.as_raw(), key.raw))? };
        T::from_js(&value)
    }

    /// Set the property `key` to `value`, as an assignment does.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when a setter throws or the object is frozen.
    pub fn set(&self, key: &str, value: impl IntoJs<'js>) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        let key = Atom::new(ctx, key)?;
        // SAFETY: `JS_SetProperty` takes the reference of the value.
        let status = unsafe { qjs::JS_SetProperty(ctx.as_ptr(), self.as_raw(), key.raw, value.into_raw()) };
        succeeded(status)
    }

    /// The names of the own enumerable string properties, as `Object.keys` gives them.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when a proxy throws, or when the engine is out of memory.
    pub fn keys(&self) -> Result<Vec<String>> {
        crate::module::own_names(self.ctx(), self)
    }

    /// Define the property `key` as `value`: writable, enumerable, and configurable, past any setter.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the object refuses the property.
    pub fn define(&self, key: &str, value: impl IntoJs<'js>) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        let key = Atom::new(ctx, key)?;
        // SAFETY: `JS_DefinePropertyValue` takes the reference of the value.
        let status = unsafe {
            qjs::JS_DefinePropertyValue(
                ctx.as_ptr(),
                self.as_raw(),
                key.raw,
                value.into_raw(),
                qjs::JS_PROP_C_W_E.cast_signed(),
            )
        };
        succeeded(status)
    }
}

impl<'js> AsRef<Value<'js>> for Object<'js> {
    fn as_ref(&self) -> &Value<'js> {
        &self.0
    }
}

impl<'js> From<Object<'js>> for Value<'js> {
    fn from(object: Object<'js>) -> Self {
        object.0
    }
}

impl<'js> IntoJs<'js> for Object<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.0)
    }
}

/// Give the object type `$name`, a newtype of [`Object`], the methods and the conversions of a value: `ctx`,
/// `as_value`, `as_object`, `into_value`, `AsRef<Value>`, `From<$name> for Value`, and `IntoJs`.
macro_rules! object_type {
    ($name:ident) => {
        impl<'js> $name<'js> {
            /// The value of `value`, which has the type.
            pub(crate) fn from_value_unchecked(value: $crate::Value<'js>) -> Self {
                Self($crate::Object::from_value_unchecked(value))
            }

            /// The handle of the context of the value.
            pub fn ctx(&self) -> $crate::Ctx<'js> {
                self.0.ctx()
            }

            /// The value.
            pub fn as_value(&self) -> &$crate::Value<'js> {
                self.0.as_value()
            }

            /// The value as an object, for its properties.
            pub fn as_object(&self) -> &$crate::Object<'js> {
                &self.0
            }

            /// The value, which takes its reference.
            pub fn into_value(self) -> $crate::Value<'js> {
                self.0.into_value()
            }
        }

        impl<'js> AsRef<$crate::Value<'js>> for $name<'js> {
            fn as_ref(&self) -> &$crate::Value<'js> {
                self.0.as_value()
            }
        }

        impl<'js> From<$name<'js>> for $crate::Value<'js> {
            fn from(value: $name<'js>) -> Self {
                value.into_value()
            }
        }

        impl<'js> $crate::IntoJs<'js> for $name<'js> {
            fn into_js(self, _ctx: $crate::Ctx<'js>) -> $crate::Result<$crate::Value<'js>> {
                Ok(self.into_value())
            }
        }
    };
}

pub(crate) use object_type;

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
    /// Returns [`Thrown`] when the engine is out of memory.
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

    /// The length of the array. The `length` of an array is its own data property, so reading it runs no script.
    pub fn len(&self) -> u32 {
        let mut length = 0;
        // SAFETY: QuickJS writes the length of the array, which fits a `u32`.
        unsafe { qjs::JS_GetLength(self.ctx().as_ptr(), self.0.as_raw(), &raw mut length) };
        u32::try_from(length).unwrap_or(u32::MAX)
    }

    /// Whether the array has no element.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The element at `index`, as `T`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when a getter throws or the element is no `T`.
    pub fn get<T: FromJs<'js>>(&self, index: u32) -> Result<T> {
        let ctx = self.ctx();
        // SAFETY: QuickJS gives the element with a new reference, or the exception marker.
        let value = unsafe { ctx.check(qjs::JS_GetPropertyUint32(ctx.as_ptr(), self.0.as_raw(), index))? };
        T::from_js(&value)
    }

    /// Set the element at `index` to `value`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when a setter throws.
    pub fn set(&self, index: u32, value: impl IntoJs<'js>) -> Result<()> {
        let ctx = self.ctx();
        let value = value.into_js(ctx)?;
        // SAFETY: `JS_SetPropertyUint32` takes the reference of the value.
        let status = unsafe { qjs::JS_SetPropertyUint32(ctx.as_ptr(), self.0.as_raw(), index, value.into_raw()) };
        succeeded(status)
    }
}

object_type!(Array);

impl fmt::Debug for Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Array").finish_non_exhaustive()
    }
}
