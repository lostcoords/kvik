use ::core::ffi::c_void;

pub const JS_UNDEFINED: JSValue = JS_MKVAL(JS_TAG_UNDEFINED, 0);
pub const JS_EXCEPTION: JSValue = JS_MKVAL(JS_TAG_EXCEPTION, 0);

#[inline]
pub const fn JS_VALUE_GET_TAG(v: JSValue) -> i32 {
    v.tag as i32
}

#[inline]
pub const fn JS_VALUE_GET_NORM_TAG(v: JSValue) -> i32 {
    JS_VALUE_GET_TAG(v)
}

#[inline]
pub const fn JS_IsBool(v: JSValue) -> bool {
    JS_VALUE_GET_TAG(v) == JS_TAG_BOOL
}

#[inline]
pub const fn JS_IsUndefined(v: JSValue) -> bool {
    JS_VALUE_GET_TAG(v) == JS_TAG_UNDEFINED
}

#[inline]
pub const fn JS_IsException(v: JSValue) -> bool {
    JS_VALUE_GET_TAG(v) == JS_TAG_EXCEPTION
}

#[inline]
pub const fn JS_IsObject(v: JSValue) -> bool {
    JS_VALUE_GET_TAG(v) == JS_TAG_OBJECT
}

#[inline]
pub const fn JS_VALUE_GET_INT(v: JSValue) -> i32 {
    // SAFETY: each bit pattern is a valid `u64`.
    unsafe { v.u.uint64 as i32 }
}

#[inline]
pub const fn JS_VALUE_GET_BOOL(v: JSValue) -> bool {
    // SAFETY: each bit pattern is a valid `u64`.
    unsafe { v.u.uint64 != 0 }
}

#[inline]
pub const fn JS_VALUE_GET_FLOAT64(v: JSValue) -> f64 {
    // SAFETY: each bit pattern is a valid `f64`.
    unsafe { v.u.float64 }
}

#[inline]
pub fn JS_VALUE_GET_PTR(v: JSValue) -> *mut c_void {
    // SAFETY: each bit pattern is a valid raw pointer; reading it dereferences nothing.
    unsafe { v.u.ptr }
}

#[inline]
pub const fn JS_MKVAL(tag: i32, val: i32) -> JSValue {
    JSValue {
        u: JSValueUnion {
            uint64: val as u32 as u64,
        },
        tag: tag as _,
    }
}
