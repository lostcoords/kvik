//! The process functions of `kvik:internal/node/native`: the current folder for `path.resolve`, and the platform for
//! the messages of `node:url`.

use rquickjs::{Ctx, Function, Object};

use kvik_core::error::{ErrorClass, throw};

/// Add `cwd` and `platform` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    object.set(
        "cwd",
        Function::new(ctx.clone(), |ctx: Ctx<'js>| {
            let folder = std::env::current_dir().map_err(|error| {
                throw(
                    &ctx,
                    ErrorClass::Error,
                    &format!("cannot read the current folder: {error}"),
                )
            })?;
            folder
                .into_os_string()
                .into_string()
                .map_err(|_| throw(&ctx, ErrorClass::Error, "the current folder is not valid UTF-8"))
        })?,
    )?;
    object.set(
        "platform",
        Function::new(ctx.clone(), || platform(std::env::consts::OS))?,
    )
}

/// The name of the platform in `process.platform` of Node, from the name of Rust.
fn platform(os: &str) -> &str {
    match os {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}
