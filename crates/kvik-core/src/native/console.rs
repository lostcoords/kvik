//! The console function of the native module: `writeConsole` sends an entry of `console` as a report.

use kvik_engine::{Ctx, Function, Object, Thrown};

use crate::error::{ErrorClass, Level, Reporter, throw};

/// Add `writeConsole(level, text)` to `object`, the export object of the native module.
pub(super) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    let function = Function::new(ctx, "writeConsole", 2, |ctx, args| {
        let level = args.get::<String>(0)?;
        let Some(level) = Level::parse(&level) else {
            return Err(throw(
                ctx,
                ErrorClass::TypeError,
                &format!("'{level}' is not a console level"),
            ));
        };
        super::state::<Reporter>(ctx)?.console(level, args.get(1)?);
        Ok(ctx.undefined())
    })?;
    object.set("writeConsole", function)
}
