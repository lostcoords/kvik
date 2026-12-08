//! The text functions of `kvik:internal/web/native`: UTF-8 for `TextEncoder` and `TextDecoder`, whose text is well
//! formed because `TextEncoder` replaces each lone surrogate first, and the width of text for `inspect`.

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Thrown, Uint8Array};
use unicode_width::UnicodeWidthChar;

/// Add `encodeText`, `decodeText`, and `textWidth` to `object`, the export object of the native module. `decodeText`
/// makes the string of valid UTF-8 straight from the bytes of the array, and copies them only to replace an invalid
/// sequence or to keep an incomplete one.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "encodeText",
        Function::new(ctx, "encodeText", 1, |ctx, args| {
            args.get::<String>(0)?.into_bytes().into_js(ctx)
        })?,
    )?;
    object.set(
        "decodeText",
        Function::new(ctx, "decodeText", 3, |ctx, args| {
            let array = args.get::<Uint8Array<'_>>(0)?;
            let (text, rest) = if let Some(text) = array.to_utf8_string()? {
                (text, 0)
            } else {
                let Some((text, rest)) = decode(&array.to_vec()?, args.get(1)?, args.get(2)?) else {
                    return Err(ctx.throw_type_error("the bytes are not valid UTF-8"));
                };
                (text.into_js(ctx)?, rest)
            };
            let decoded = Object::new(ctx)?;
            decoded.set("text", text)?;
            decoded.set("rest", rest)?;
            Ok(decoded.into_value())
        })?,
    )?;
    object.set(
        "textWidth",
        Function::new(ctx, "textWidth", 1, |ctx, args| {
            let text = args.get::<String>(0)?;
            text.chars().map(column_width).sum::<usize>().into_js(ctx)
        })?,
    )
}

/// The columns of `c`, as ICU counts them for Node: a regional indicator, half of a flag, takes 2, and a zero width
/// joiner 0.
fn column_width(c: char) -> usize {
    if ('\u{1F1E6}'..='\u{1F1FF}').contains(&c) {
        2
    } else {
        c.width().unwrap_or(0)
    }
}

/// Decode `bytes` as UTF-8. Each invalid sequence becomes U+FFFD, or fails with `None` when `fatal`. With `stream`, an
/// incomplete sequence at the end stays undecoded, and the second value is the byte count of that sequence.
pub(crate) fn decode(bytes: &[u8], fatal: bool, stream: bool) -> Option<(String, usize)> {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    loop {
        let error = match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                return Some((text, 0));
            }
            Err(error) => error,
        };
        let (valid, after) = rest.split_at(error.valid_up_to());
        text.push_str(std::str::from_utf8(valid).ok()?);
        match error.error_len() {
            None if stream => return Some((text, after.len())),
            _ if fatal => return None,
            None => {
                text.push(char::REPLACEMENT_CHARACTER);
                return Some((text, 0));
            }
            Some(length) => {
                text.push(char::REPLACEMENT_CHARACTER);
                rest = &after[length..];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn an_invalid_sequence_becomes_one_replacement_character_per_maximal_subpart() {
        assert_eq!(
            decode(b"a\x80\xe2\x82b", false, false),
            Some(("a\u{fffd}\u{fffd}b".to_owned(), 0))
        );
    }

    #[test]
    fn a_stream_keeps_an_incomplete_sequence_at_the_end() {
        assert_eq!(decode(b"a\xe2\x82", false, true), Some(("a".to_owned(), 2)));
        assert_eq!(decode(b"a\xe2\x82", false, false), Some(("a\u{fffd}".to_owned(), 0)));
        assert_eq!(decode(b"\xff\xe2", false, true), Some(("\u{fffd}".to_owned(), 1)));
    }

    #[test]
    fn a_fatal_decode_fails_at_an_invalid_sequence_and_at_an_incomplete_end() {
        assert_eq!(decode(b"a\x80", true, false), None);
        assert_eq!(decode(b"a\xe2\x82", true, false), None);
        assert_eq!(decode(b"a\xe2\x82", true, true), Some(("a".to_owned(), 2)));
    }
}
