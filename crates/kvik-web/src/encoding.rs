//! The UTF-8 functions of `kvik:internal/web/native` for `TextEncoder` and `TextDecoder`. The text that reaches them is well
//! formed: `TextEncoder` replaces each lone surrogate first.

use kvik_core::bytes::{Bytes, decode};
use kvik_core::engine::{Ctx, Function, IntoJs, Object, Thrown, Uint8Array};
use kvik_core::error::{ErrorClass, throw};

/// Add `encodeText` and `decodeText` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "encodeText",
        Function::new(ctx, "encodeText", 1, |ctx, args| {
            Bytes(args.get::<String>(0)?.into_bytes()).into_js(ctx)
        })?,
    )?;
    object.set(
        "decodeText",
        Function::new(ctx, "decodeText", 3, |ctx, args| {
            let bytes = args.get::<Uint8Array<'_>>(0)?.to_vec()?;
            let Some((text, rest)) = decode(&bytes, args.get(1)?, args.get(2)?) else {
                return Err(throw(ctx, ErrorClass::TypeError, "the bytes are not valid UTF-8"));
            };
            let decoded = Object::new(ctx)?;
            decoded.set("text", text)?;
            decoded.set("rest", rest)?;
            Ok(decoded.into_value())
        })?,
    )
}
