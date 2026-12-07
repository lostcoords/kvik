//! The system function of `kvik:internal/node/native`: the current folder for `path.resolve`, and the platform for the
//! messages of `node:url`.

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Thrown, Value};

/// Add `cwd`, `platform`, and `isProxy` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "cwd",
        Function::new(ctx, "cwd", 0, |ctx, _args| {
            let folder = std::env::current_dir()
                .map_err(|error| ctx.throw_error(&format!("cannot read the current folder: {error}")))?;
            folder
                .to_str()
                .map(str::to_owned)
                .ok_or_else(|| ctx.throw_error("the current folder is not valid UTF-8"))?
                .into_js(ctx)
        })?,
    )?;
    object.set(
        "platform",
        Function::new(ctx, "platform", 0, |ctx, _args| {
            match std::env::consts::OS {
                "macos" => "darwin",
                "windows" => "win32",
                other => other,
            }
            .into_js(ctx)
        })?,
    )?;
    object.set(
        "isProxy",
        Function::new(ctx, "isProxy", 1, |ctx, args| {
            let value = args.get::<Value<'_>>(0)?;
            value.is_proxy().into_js(ctx)
        })?,
    )
}
