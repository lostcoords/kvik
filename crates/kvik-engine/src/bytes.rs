//! Bytes: `ArrayBuffer`, `Uint8Array`, and `Int32Array`.
//!
//! Rust gives bytes to JavaScript with no copy, and reads them back as a copy. A borrowed slice into the memory of a
//! buffer would be unsound: a script can detach, resize, or transfer the buffer, and any call of JavaScript can run
//! that script. A closure that takes the slice cannot rule it out either, because it can reach the engine through a
//! `'static` handle. So the engine gives no borrowed view: [`Uint8Array::to_vec`] copies at once, and no JavaScript
//! runs during the copy.

use std::cell::Cell;
use std::ffi::c_void;
use std::fmt;
use std::ops::Deref;
use std::ptr;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs, wrong_type};
use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

thread_local! {
    /// The block that [`adopt`] gave to QuickJS and that QuickJS has not freed yet.
    static ADOPTED: Cell<*mut u8> = const { Cell::new(ptr::null_mut()) };
}

/// The memory manager of a block that Rust gave to QuickJS: `opaque` holds its length. QuickJS frees the block with a
/// size of zero, and Rust cannot grow it, so any other size fails.
unsafe extern "C" fn release(
    _runtime: *mut qjs::JSRuntime,
    opaque: *mut c_void,
    data: *mut c_void,
    size: qjs::size_t,
) -> *mut c_void {
    if size == 0 {
        // SAFETY: `adopt` gave a leaked `Box<[u8]>` of `opaque.addr()` bytes at `data`, and QuickJS frees it once.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data.cast::<u8>(), opaque.addr())) });
        ADOPTED
            .try_with(|adopted| {
                if adopted.get() == data.cast() {
                    adopted.set(ptr::null_mut());
                }
            })
            .unwrap_or(());
    }
    ptr::null_mut()
}

/// Give the allocation of `bytes` to QuickJS, which `make` does with the block, its length, and `release`. QuickJS
/// frees the block when the buffer dies. The bytes must not be empty.
fn adopt(
    ctx: Ctx<'_>,
    bytes: Vec<u8>,
    make: impl FnOnce(*mut u8, qjs::size_t, *mut c_void) -> qjs::JSValue,
) -> Result<Value<'_>> {
    debug_assert_ne!(bytes.len(), 0);
    let block = bytes.into_boxed_slice();
    let length = block.len();
    let data = Box::into_raw(block).cast::<u8>();
    ADOPTED.set(data);
    let raw = make(data, length as qjs::size_t, ptr::without_provenance_mut(length));
    let freed = ADOPTED.replace(ptr::null_mut()) != data;
    // SAFETY: `make` gives a new value or the exception marker.
    let value = unsafe { ctx.check(raw) };
    if value.is_err() && !freed {
        // SAFETY: QuickJS failed before it owned the block, so `release` did not run, and the block is still ours.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data, length)) });
    }
    value
}

/// The length of a buffer as a `usize`, which holds it on the 64-bit targets of the engine.
fn to_usize(length: qjs::size_t) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX)
}

/// The bytes and the length of the `ArrayBuffer` `raw`, or `None` when it is detached.
fn buffer_range(ctx: Ctx<'_>, raw: qjs::JSValue) -> Option<(*const u8, usize)> {
    let mut length = 0;
    // SAFETY: QuickJS writes the length, and gives the block or null.
    let data = unsafe { qjs::JS_GetArrayBuffer(ctx.as_ptr(), &raw mut length, raw) };
    (!data.is_null()).then_some((data, to_usize(length)))
}

/// Copy the `length` bytes at `data`.
///
/// # Safety
///
/// `data` holds `length` readable bytes, and no JavaScript runs during the copy.
unsafe fn copy(data: *const u8, length: usize) -> Vec<u8> {
    if length == 0 {
        return Vec::new();
    }
    // SAFETY: the caller gives readable bytes.
    unsafe { std::slice::from_raw_parts(data, length) }.to_vec()
}

/// A JavaScript `ArrayBuffer`.
#[derive(Clone)]
pub struct ArrayBuffer<'js>(Object<'js>);

impl<'js> ArrayBuffer<'js> {
    /// A buffer that holds `bytes`, with no copy: the buffer owns the allocation, and frees it when it dies.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when `bytes` is longer than 2 GiB, and fails when the engine is out of memory. The bytes
    /// are freed then.
    pub fn from_vec(ctx: Ctx<'js>, bytes: Vec<u8>) -> Result<Self> {
        if bytes.is_empty() {
            return Self::copy_from(ctx, &bytes);
        }
        let value = adopt(ctx, bytes, |data, length, opaque| {
            // SAFETY: `release` frees the block that `adopt` made, and refuses a resize.
            unsafe { qjs::JS_NewArrayBuffer(ctx.as_ptr(), data, length, 0, Some(release), opaque, false) }
        })?;
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// A buffer with a copy of `bytes`.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when `bytes` is longer than 2 GiB, and fails when the engine is out of memory.
    pub fn copy_from(ctx: Ctx<'js>, bytes: &[u8]) -> Result<Self> {
        // SAFETY: QuickJS copies `bytes.len()` bytes, and gives a new buffer or the exception marker.
        let value = unsafe {
            ctx.check(qjs::JS_NewArrayBufferCopy(
                ctx.as_ptr(),
                bytes.as_ptr(),
                bytes.len() as qjs::size_t,
            ))?
        };
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// The buffer of `value`, or `None` when `value` is no `ArrayBuffer`. A `SharedArrayBuffer` is none.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the check reads only the class of the value.
        unsafe { qjs::JS_IsArrayBuffer(value.as_raw()) }.then(|| Self(Object::from_value_unchecked(value)))
    }

    /// The length of the buffer in bytes.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer is detached.
    pub fn len(&self) -> Result<usize> {
        buffer_range(self.ctx(), self.as_raw())
            .map(|(_, length)| length)
            .ok_or(Thrown)
    }

    /// Whether the buffer has no byte.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer is detached.
    pub fn is_empty(&self) -> Result<bool> {
        self.len().map(|length| length == 0)
    }

    /// A copy of the bytes of the buffer.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer is detached.
    pub fn to_vec(&self) -> Result<Vec<u8>> {
        let (data, length) = buffer_range(self.ctx(), self.as_raw()).ok_or(Thrown)?;
        // SAFETY: the block holds `length` bytes, and no JavaScript runs during the copy.
        Ok(unsafe { copy(data, length) })
    }

    /// Detach the buffer, as a transfer does: its length becomes zero, and a view of it reads nothing. A Rust block
    /// of the buffer is freed now.
    pub fn detach(&self) {
        // SAFETY: the call only reads the buffer and frees its block.
        unsafe { qjs::JS_DetachArrayBuffer(self.ctx().as_ptr(), self.as_raw()) }
    }

    /// The object of the buffer.
    pub fn into_object(self) -> Object<'js> {
        self.0
    }
}

impl<'js> Deref for ArrayBuffer<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

impl fmt::Debug for ArrayBuffer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArrayBuffer").finish_non_exhaustive()
    }
}

impl<'js> FromJs<'js> for ArrayBuffer<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Self::from_value(value.clone()).ok_or_else(|| wrong_type(value, "an ArrayBuffer"))
    }
}

impl<'js> IntoJs<'js> for ArrayBuffer<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.0.into_value())
    }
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
        if bytes.is_empty() {
            return Self::copy_from(ctx, &bytes);
        }
        let value = adopt(ctx, bytes, |data, length, opaque| {
            // SAFETY: `release` frees the block that `adopt` made, and refuses a resize.
            unsafe { qjs::JS_NewUint8Array(ctx.as_ptr(), data, length, Some(release), opaque, false) }
        })?;
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// An array with a copy of `bytes`.
    ///
    /// # Errors
    ///
    /// Throws a `RangeError` when `bytes` is longer than 2 GiB, and fails when the engine is out of memory.
    pub fn copy_from(ctx: Ctx<'js>, bytes: &[u8]) -> Result<Self> {
        // SAFETY: QuickJS copies `bytes.len()` bytes, and gives a new array or the exception marker.
        let value = unsafe {
            ctx.check(qjs::JS_NewUint8ArrayCopy(
                ctx.as_ptr(),
                bytes.as_ptr(),
                bytes.len() as qjs::size_t,
            ))?
        };
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// The array of `value`, or `None` when `value` is no `Uint8Array`. A `Uint8ClampedArray` is none.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the check reads only the class of the value.
        let kind = unsafe { qjs::JS_GetTypedArrayType(value.as_raw()) };
        (kind == qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8.cast_signed())
            .then(|| Self(Object::from_value_unchecked(value)))
    }

    /// The block and the length of the bytes of the array.
    fn range(&self) -> Result<(*const u8, usize)> {
        let mut length = 0;
        // SAFETY: QuickJS writes the length, and gives the block or null, with a `TypeError` for a detached buffer.
        let data = unsafe { qjs::JS_GetUint8Array(self.ctx().as_ptr(), &raw mut length, self.as_raw()) };
        if data.is_null() {
            return Err(Thrown);
        }
        Ok((data, to_usize(length)))
    }

    /// The length of the array in bytes.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds.
    pub fn len(&self) -> Result<usize> {
        self.range().map(|(_, length)| length)
    }

    /// Whether the array has no byte.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds.
    pub fn is_empty(&self) -> Result<bool> {
        self.len().map(|length| length == 0)
    }

    /// A copy of the bytes of the array.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` when the buffer of the array is detached or out of bounds.
    pub fn to_vec(&self) -> Result<Vec<u8>> {
        let (data, length) = self.range()?;
        // SAFETY: the block holds `length` bytes, and no JavaScript runs during the copy.
        Ok(unsafe { copy(data, length) })
    }

    /// The object of the array.
    pub fn into_object(self) -> Object<'js> {
        self.0
    }
}

impl<'js> Deref for Uint8Array<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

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

impl<'js> IntoJs<'js> for Uint8Array<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.0.into_value())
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
        // SAFETY: the bytes of `numbers` are `size_of_val(numbers)` readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(numbers.as_ptr().cast::<u8>(), size_of_val(numbers)) };
        let buffer = ArrayBuffer::copy_from(ctx, bytes)?;
        let mut arguments = [buffer.as_raw()];
        // SAFETY: the constructor reads the buffer, and gives a new array or the exception marker.
        let value = unsafe {
            ctx.check(qjs::JS_NewTypedArray(
                ctx.as_ptr(),
                1,
                arguments.as_mut_ptr(),
                qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_INT32,
            ))?
        };
        Ok(Self(Object::from_value_unchecked(value)))
    }

    /// The object of the array.
    pub fn into_object(self) -> Object<'js> {
        self.0
    }
}

impl<'js> Deref for Int32Array<'js> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.0
    }
}

impl fmt::Debug for Int32Array<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Int32Array").finish_non_exhaustive()
    }
}

impl<'js> IntoJs<'js> for Int32Array<'js> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.0.into_value())
    }
}
