//! Strings: a JavaScript string value, and the UTF-8 text of a string.

use std::borrow::Cow;
use std::fmt;
use std::ops::Deref;

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;
use crate::error::{Result, Thrown};
use crate::value::{Type, Value};

/// A JavaScript string.
#[derive(Clone)]
pub struct JsString<'js>(Value<'js>);

impl<'js> JsString<'js> {
    /// The string of `text`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn new(ctx: Ctx<'js>, text: &str) -> Result<Self> {
        // SAFETY: QuickJS copies `text.len()` bytes of UTF-8.
        unsafe {
            ctx.check(qjs::JS_NewStringLen(
                ctx.as_ptr(),
                text.as_ptr().cast(),
                text.len() as u64,
            ))
            .map(Self)
        }
    }

    /// The string of `value`, or `None` when `value` is no string.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        (value.type_of() == Type::String).then_some(Self(value))
    }

    /// The UTF-8 text of the string.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn text(&self) -> Result<Str<'js>> {
        Str::of(&self.0)
    }

    /// The value of the string.
    pub fn into_value(self) -> Value<'js> {
        self.0
    }
}

impl<'js> Deref for JsString<'js> {
    type Target = Value<'js>;

    fn deref(&self) -> &Value<'js> {
        &self.0
    }
}

impl fmt::Debug for JsString<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsString").finish_non_exhaustive()
    }
}

/// The UTF-8 text of a string, which the engine keeps until the drop. A string can hold a lone surrogate, which UTF-8
/// has no form for: [`Str::to_str`] gives it as U+FFFD, as `TextEncoder` does.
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
        let mut length = 0;
        // SAFETY: QuickJS gives the text with its length, or null after a throw.
        let text = unsafe { qjs::JS_ToCStringLen2(ctx.as_ptr(), &raw mut length, value.as_raw(), false) };
        if text.is_null() {
            return Err(Thrown);
        }
        Ok(Self {
            ctx,
            text,
            length: usize::try_from(length).unwrap_or(0),
        })
    }

    /// The bytes of the text in WTF-8: UTF-8 that can encode a lone surrogate.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: QuickJS keeps `length` bytes at `text` until `JS_FreeCString`.
        unsafe { std::slice::from_raw_parts(self.text.cast(), self.length) }
    }

    /// The text, with each lone surrogate as U+FFFD. It borrows the text when no surrogate is lone.
    pub fn to_str(&self) -> Cow<'_, str> {
        let bytes = self.as_bytes();
        if !has_lone_surrogate(bytes) {
            // SAFETY: QuickJS writes UTF-8, and WTF-8 without a lone surrogate is UTF-8.
            return Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(bytes) });
        }
        let mut text = String::with_capacity(bytes.len());
        let mut start = 0;
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == 0xED && bytes.get(index + 1).is_some_and(|next| *next >= 0xA0) {
                // SAFETY: the bytes before a lone surrogate are UTF-8.
                text.push_str(unsafe { std::str::from_utf8_unchecked(&bytes[start..index]) });
                text.push('\u{FFFD}');
                index += 3;
                start = index;
            } else {
                index += 1;
            }
        }
        // SAFETY: the bytes after the last lone surrogate are UTF-8.
        text.push_str(unsafe { std::str::from_utf8_unchecked(&bytes[start.min(bytes.len())..]) });
        Cow::Owned(text)
    }

    /// The text as a `String`, with each lone surrogate as U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        self.to_str().into_owned()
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
        fmt::Debug::fmt(&self.to_str(), f)
    }
}

/// Whether WTF-8 `bytes` encode a lone surrogate: `ED A0..BF xx`. UTF-8 has `ED` only before `80..9F`.
fn has_lone_surrogate(bytes: &[u8]) -> bool {
    if bytes.is_ascii() {
        return false;
    }
    bytes.windows(2).any(|pair| pair[0] == 0xED && pair[1] >= 0xA0)
}

#[cfg(test)]
mod tests {
    use super::has_lone_surrogate;

    #[test]
    fn a_lone_surrogate_is_ed_before_a0_and_up() {
        assert!(!has_lone_surrogate("hello".as_bytes()));
        assert!(!has_lone_surrogate("\u{D7FF}".as_bytes()));
        assert!(!has_lone_surrogate("\u{E000}".as_bytes()));
        assert!(has_lone_surrogate(&[b'a', 0xED, 0xA0, 0x80]));
        assert!(has_lone_surrogate(&[0xED, 0xBF, 0xBF]));
    }
}
