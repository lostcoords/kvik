//! The console function of the native module: `writeConsole` writes an entry of `console` to stdout or stderr.

use std::io::{self, Write};

use kvik_engine::{Ctx, Function, Object, Thrown};

/// Add `writeConsole(level, text)` to `object`, the export object of the native module.
pub(super) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    let function = Function::new(ctx, "writeConsole", 2, |ctx, args| {
        let level = args.get::<String>(0)?;
        let stderr = match level.as_str() {
            "debug" | "info" => false,
            "warn" | "error" => true,
            _ => return Err(ctx.throw_type_error(&format!("'{level}' is not a console level"))),
        };
        let text = args.get::<String>(1)?;
        if stderr {
            _ = writeln!(io::stderr(), "{text}");
        } else {
            _ = writeln!(io::stdout(), "{text}");
        }
        Ok(ctx.undefined())
    })?;
    object.set("writeConsole", function)
}
