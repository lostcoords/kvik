//! The UTF-8 text of a JavaScript string.

use std::borrow::Cow;
use std::fmt;

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::value::Value;

/// The UTF-8 text of a string, which the engine keeps until the drop. A string can hold a lone surrogate, which UTF-8
/// has no form for: [`Str::to_string_lossy`] gives it as U+FFFD, as `TextEncoder` does.
pub struct Str<'js> {
    ctx: Ctx<'js>,
    text: *const std::ffi::c_char,
    length: usize,
}

impl<'js> Str<'js> {
    /// The text of `value`, after the conversion of `String(value)`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the conversion throws.
    pub fn of(value: &Value<'js>) -> Result<Self> {
        let ctx = value.ctx();
        let mut length = 0_usize;
        // SAFETY: QuickJS gives the text and writes its length, a `size_t`, or gives null after a throw.
        let text = unsafe { qjs::JS_ToCStringLen2(ctx.as_ptr(), (&raw mut length).cast(), value.as_raw(), false) };
        if text.is_null() {
            return Err(Thrown);
        }
        Ok(Self { ctx, text, length })
    }

    /// The byte count of the text in UTF-8, which counts 3 bytes for a lone surrogate, as U+FFFD takes.
    pub fn byte_length(&self) -> usize {
        self.length
    }

    /// The text, with each lone surrogate as U+FFFD. It borrows the text when no surrogate is lone.
    ///
    /// QuickJS writes a lone surrogate as three bytes of WTF-8 that start with `ED`. UTF-8 rejects them one byte at a
    /// time, so the `ED` gives the U+FFFD and the two bytes after it give none.
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        // SAFETY: QuickJS keeps `length` bytes at `text` until `JS_FreeCString`.
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(self.text.cast(), self.length) };
        if bytes.is_ascii() || !bytes.windows(2).any(|pair| pair[0] == 0xED && pair[1] >= 0xA0) {
            // SAFETY: QuickJS writes WTF-8, which is UTF-8 unless a lone surrogate `ED A0..BF xx` is in it. The scan
            // is 1.6 times as fast as `from_utf8` on long text, which a native reads at each call.
            return Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(bytes) });
        }
        let mut text = String::with_capacity(bytes.len());
        for chunk in bytes.utf8_chunks() {
            text.push_str(chunk.valid());
            if chunk.invalid().first() == Some(&0xED) {
                text.push('\u{FFFD}');
            }
        }
        Cow::Owned(text)
    }
}

impl Drop for Str<'_> {
    fn drop(&mut self) {
        // SAFETY: the text came from `JS_ToCStringLen2` of this context.
        unsafe { qjs::JS_FreeCString(self.ctx.as_ptr(), self.text) }
    }
}

impl fmt::Debug for Str<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_string_lossy(), f)
    }
}
