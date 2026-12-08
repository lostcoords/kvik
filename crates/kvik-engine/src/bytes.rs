//! Bytes: `Uint8Array` and `Int32Array`.
//!
//! Rust gives bytes to JavaScript with no copy, and reads them back as a copy. A borrowed slice into a buffer would be
//! unsound: a script can detach, resize, or transfer the buffer, and any call of JavaScript can run that script. So
//! the engine gives no borrowed view: [`Uint8Array::to_vec`] copies at once, and no JavaScript runs during the copy.

use std::ffi::c_void;
use std::fmt;
use std::ptr;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs, wrong_type};
use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

/// The memory manager of a block that Rust gave to QuickJS: `opaque` holds its length. QuickJS frees the block with a
/// size of zero, and Rust cannot grow it, so any other size fails.
unsafe extern "C" fn release(
    _runtime: *mut qjs::JSRuntime,
    opaque: *mut c_void,
    data: *mut c_void,
    size: usize,
) -> *mut c_void {
    if size == 0 {
        // SAFETY: `adopt` gave a leaked `Box<[u8]>` of `opaque.addr()` bytes at `data`, and QuickJS frees it once.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data.cast::<u8>(), opaque.addr())) });
    }
    ptr::null_mut()
}

/// An `ArrayBuffer` that owns the allocation of `bytes`, which QuickJS frees when the buffer dies.
fn adopt(ctx: Ctx<'_>, bytes: Vec<u8>) -> Result<Value<'_>> {
    let block = bytes.into_boxed_slice();
    let length = block.len();
    let data = Box::into_raw(block).cast::<u8>();
    // SAFETY: `release` frees the block that this call made, and refuses a resize. QuickJS gives a new buffer or the
    // exception marker.
    let buffer = unsafe {
        ctx.check(qjs::JS_NewArrayBuffer(
            ctx.as_ptr(),
            data,
            length,
            0,
            Some(release),
            ptr::without_provenance_mut(length),
            false,
        ))
    };
    if buffer.is_err() {
        // SAFETY: QuickJS checks the length and allocates before it takes the block, so after a failure `release` did
        // not run, and the block is still ours.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data, length)) });
    }
    buffer
}

/// A typed array of `kind` over `buffer`.
fn typed_array<'js>(ctx: Ctx<'js>, buffer: &Value<'js>, kind: qjs::JSTypedArrayEnum) -> Result<Object<'js>> {
    let mut arguments = [buffer.as_raw()];
    // SAFETY: the constructor reads the buffer, and gives a new array or the exception marker.
    let value = unsafe { ctx.check(qjs::JS_NewTypedArray(ctx.as_ptr(), 1, arguments.as_mut_ptr(), kind))? };
    Ok(Object::from_value_unchecked(value))
}

/// A JavaScript `Uint8Array`, or a subclass of it such as a `Buffer`.
#[derive(Clone)]
pub struct Uint8Array<'js>(Object<'js>);

impl<'js> Uint8Array<'js> {
    /// An array that holds `bytes`, with no copy: the array owns the allocation, and frees it when it dies.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when `bytes` is longer than 2 GiB, and fails when the engine is out of memory. The bytes
    /// are freed then.
    pub fn from_vec(ctx: Ctx<'js>, bytes: Vec<u8>) -> Result<Self> {
        let buffer = adopt(ctx, bytes)?;
        typed_array(ctx, &buffer, qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8).map(Self)
    }

    /// An array with a copy of `bytes`.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when `bytes` is longer than 2 GiB, and fails when the engine is out of memory.
    pub fn copy_from(ctx: Ctx<'js>, bytes: &[u8]) -> Result<Self> {
        // SAFETY: QuickJS copies `bytes.len()` bytes, and gives a new array or the exception marker.
        let value = unsafe { ctx.check(qjs::JS_NewUint8ArrayCopy(ctx.as_ptr(), bytes.as_ptr(), bytes.len()))? };
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// The array of `value`, or `None` when `value` is no `Uint8Array`. A `Uint8ClampedArray` is none.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the check reads only the class of the value.
        let kind = unsafe { qjs::JS_GetTypedArrayType(value.as_raw()) };
        (kind == qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8.cast_signed())
            .then(|| Self(Object::from_value_unchecked(value)))
    }

    /// `f` of the bytes of the array, borrowed while it runs. `f` must run no JavaScript, which could detach or resize
    /// the buffer under it. Making a string runs none, and `self` keeps the buffer alive.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds.
    fn with_bytes<R>(&self, f: impl FnOnce(&[u8]) -> R) -> Result<R> {
        let mut length = 0;
        // SAFETY: QuickJS writes the length, and gives the block or null, with a `TypeError` for a detached buffer.
        let data = unsafe { qjs::JS_GetUint8Array(self.ctx().as_ptr(), &raw mut length, self.0.as_raw()) };
        if data.is_null() {
            return Err(Thrown);
        }
        // SAFETY: the block holds `length` bytes, and no JavaScript runs while `f` borrows them.
        Ok(f(unsafe { std::slice::from_raw_parts(data, length) }))
    }

    /// A copy of the bytes of the array.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds.
    pub fn to_vec(&self) -> Result<Vec<u8>> {
        self.with_bytes(<[u8]>::to_vec)
    }

    /// The string of the bytes when they are valid UTF-8, made from them with no copy in between, else `None`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds, and fails when the engine is
    /// out of memory.
    pub fn to_utf8_string(&self) -> Result<Option<Value<'js>>> {
        let ctx = self.ctx();
        self.with_bytes(|bytes| std::str::from_utf8(bytes).ok().map(|text| text.into_js(ctx)))?
            .transpose()
    }
}

crate::object::object_type!(Uint8Array);

impl fmt::Debug for Uint8Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Uint8Array").finish_non_exhaustive()
    }
}

impl<'js> FromJs<'js> for Uint8Array<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Self::from_value(value.clone()).ok_or_else(|| wrong_type(value, "a Uint8Array"))
    }
}

/// A JavaScript `Int32Array`, made from Rust numbers.
#[derive(Clone)]
pub struct Int32Array<'js>(Object<'js>);

impl<'js> Int32Array<'js> {
    /// An array with a copy of `numbers`.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when the numbers take more than 2 GiB, and fails when the engine is out of memory.
    pub fn copy_from(ctx: Ctx<'js>, numbers: &[i32]) -> Result<Self> {
        // SAFETY: QuickJS copies `size_of_val(numbers)` bytes, and gives a new buffer or the exception marker.
        let buffer = unsafe {
            ctx.check(qjs::JS_NewArrayBufferCopy(
                ctx.as_ptr(),
                numbers.as_ptr().cast(),
                size_of_val(numbers),
            ))?
        };
        typed_array(ctx, &buffer, qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_INT32).map(Self)
    }
}

crate::object::object_type!(Int32Array);

impl fmt::Debug for Int32Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Int32Array").finish_non_exhaustive()
    }
}
