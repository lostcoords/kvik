//! The conversions between Rust values and JavaScript values. A conversion from JavaScript checks the type and does
//! not coerce: a native takes the arguments that its JavaScript module checked.

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::function::Function;
use crate::object::{Array, Object};
use crate::string::Str;
use crate::value::{Type, Value};

/// A Rust value that a JavaScript value converts to.
pub trait FromJs<'js>: Sized {
    /// The value of `value`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when `value` has another type, and a `RangeError` when a number does not fit.
    fn from_js(value: &Value<'js>) -> Result<Self>;
}

/// A Rust value that converts to a JavaScript value.
pub trait IntoJs<'js> {
    /// The JavaScript value of `self`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>>;
}

/// Throw a `TypeError` that names the expected type and the type of `value`.
pub(crate) fn wrong_type(value: &Value<'_>, expected: &str) -> Thrown {
    value
        .ctx()
        .throw_type_error(&format!("expected {expected}, got {}", value.type_of()))
}

impl<'js> FromJs<'js> for Value<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Ok(value.clone())
    }
}

impl<'js> FromJs<'js> for Object<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Object::from_value(value.clone()).ok_or_else(|| wrong_type(value, "an object"))
    }
}

impl<'js> FromJs<'js> for Array<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Array::from_value(value.clone()).ok_or_else(|| wrong_type(value, "an array"))
    }
}

impl<'js> FromJs<'js> for Function<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Function::from_value(value.clone()).ok_or_else(|| wrong_type(value, "a function"))
    }
}

impl<'js> FromJs<'js> for Str<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        if value.type_of() != Type::String {
            return Err(wrong_type(value, "a string"));
        }
        Str::of(value)
    }
}

impl<'js> FromJs<'js> for String {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Str::from_js(value).map(|text| text.to_string_lossy().into_owned())
    }
}

impl<'js> FromJs<'js> for bool {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        value.as_bool().ok_or_else(|| wrong_type(value, "a boolean"))
    }
}

impl<'js> FromJs<'js> for f64 {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        value.as_number().ok_or_else(|| wrong_type(value, "a number"))
    }
}

/// The integer of `number` when it is whole and exact as a float: at most 2^53 from zero.
fn whole(number: f64) -> Option<i64> {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the check keeps the number whole and in range"
    )]
    (number.fract() == 0.0 && number.abs() <= EXACT).then_some(number as i64)
}

/// Add [`FromJs`] for each integer type: a whole number in the range of the type.
macro_rules! integers_from {
    ($($integer:ty),*) => {$(
        impl<'js> FromJs<'js> for $integer {
            fn from_js(value: &Value<'js>) -> Result<Self> {
                let number = f64::from_js(value)?;
                whole(number).and_then(|integer| <$integer>::try_from(integer).ok()).ok_or_else(|| {
                    value.ctx().throw_range_error(&format!(
                        "expected an integer of {}, got {number}",
                        stringify!($integer)
                    ))
                })
            }
        }
    )*};
}

integers_from!(i32, u32, i64, u64, usize);

impl<'js> IntoJs<'js> for i32 {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        // SAFETY: an integer holds no reference.
        Ok(unsafe { ctx.value(qjs::JS_MKVAL(qjs::JS_TAG_INT, self)) })
    }
}

impl<'js> IntoJs<'js> for u32 {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        f64::from(self).into_js(ctx)
    }
}

/// Add [`IntoJs`] for each 64-bit integer type: a float past 2^53 rounds, as in JavaScript.
macro_rules! wide_into {
    ($($integer:ty),*) => {$(
        impl<'js> IntoJs<'js> for $integer {
            fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
                #[expect(clippy::cast_precision_loss, reason = "a JavaScript number is a float")]
                (self as f64).into_js(ctx)
            }
        }
    )*};
}

wide_into!(i64, u64, usize);

impl<'js, T: FromJs<'js>> FromJs<'js> for Option<T> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        match value.type_of() {
            Type::Undefined | Type::Null => Ok(None),
            _ => T::from_js(value).map(Some),
        }
    }
}

impl<'js> IntoJs<'js> for Value<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self)
    }
}

impl<'js> IntoJs<'js> for () {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(ctx.undefined())
    }
}

impl<'js> IntoJs<'js> for bool {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        // SAFETY: a boolean holds no reference.
        Ok(unsafe { ctx.value(qjs::JS_MKVAL(qjs::JS_TAG_BOOL, i32::from(self))) })
    }
}

impl<'js> IntoJs<'js> for f64 {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        // SAFETY: a number holds no reference.
        Ok(unsafe { ctx.value(qjs::JS_NewNumber(ctx.as_ptr(), self)) })
    }
}

impl<'js> IntoJs<'js> for &str {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        // SAFETY: QuickJS copies `self.len()` bytes of UTF-8, and gives a new string or the exception marker.
        unsafe { ctx.check(qjs::JS_NewStringLen(ctx.as_ptr(), self.as_ptr().cast(), self.len())) }
    }
}

impl<'js> IntoJs<'js> for String {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        self.as_str().into_js(ctx)
    }
}

impl<'js, T: IntoJs<'js>> IntoJs<'js> for Option<T> {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        match self {
            Some(value) => value.into_js(ctx),
            None => Ok(ctx.undefined()),
        }
    }
}

impl<'js, T: FromJs<'js>> FromJs<'js> for Vec<T> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        let array = Array::from_js(value)?;
        (0..array.len()).map(|index| array.get(index)).collect()
    }
}

impl<'js> FromJs<'js> for Vec<u8> {
    /// A copy of the bytes of a `Uint8Array`.
    fn from_js(value: &Value<'js>) -> Result<Self> {
        crate::Uint8Array::from_js(value)?.to_vec()
    }
}

impl<'js> IntoJs<'js> for Vec<u8> {
    /// A `Uint8Array` that owns the bytes, with no copy.
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        crate::Uint8Array::from_vec(ctx, self).map(crate::Uint8Array::into_value)
    }
}

impl<'js, T: IntoJs<'js>> IntoJs<'js> for Vec<T> {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
        let array = Array::new(ctx)?;
        for (index, item) in (0..).zip(self) {
            array.set(index, item)?;
        }
        array.into_js(ctx)
    }
}
