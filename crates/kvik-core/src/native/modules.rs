//! The module natives: `importSync` of a synchronous module, and the natives of the CommonJS loader of
//! `kvik:internal/commonjs`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use kvik_engine::{Args, Ctx, Function, IntoJs, Object, Thrown, Value};

use crate::loader::Modules;
use crate::resolve::{Kind, Resolved, Resolvers};

/// A native function.
type Native = for<'a, 'v> fn(Ctx<'v>, &Args<'a, 'v>) -> Result<Value<'v>, Thrown>;

/// Add `importSync`, `resolveModule`, `moduleFormat`, `readModule`, `compileCommonJs`, `detectModule`, and
/// `builtinNames` to `object`.
pub(super) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    let natives: [(&str, u16, Native); 7] = [
        ("importSync", 1, |ctx, args| ctx.import_sync(&args.get::<String>(0)?)),
        ("resolveModule", 2, resolve_module),
        ("moduleFormat", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            let format = resolvers(ctx)?.format(Path::new(&path));
            format.map_or("commonjs", crate::resolve::Format::name).into_js(ctx)
        }),
        ("readModule", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            let text = resolvers(ctx)?
                .read(Path::new(&path))
                .map_err(|error| ctx.throw_error(&format!("cannot read {path}: {error}")))?;
            text.strip_prefix('\u{feff}').unwrap_or(&text).into_js(ctx)
        }),
        ("compileCommonJs", 2, |ctx, args| {
            ctx.eval(&args.get::<String>(0)?, &args.get::<String>(1)?)
        }),
        ("detectModule", 1, |ctx, args| {
            kvik_build::commonjs(&args.get::<String>(0)?).is_none().into_js(ctx)
        }),
        ("builtinNames", 0, |ctx, _args| {
            let modules = super::state::<Rc<RefCell<Modules>>>(ctx)?;
            let names = modules.borrow().node_names();
            names.into_js(ctx)
        }),
    ];
    for (name, length, native) in natives {
        object.set(name, Function::new(ctx, name, length, native)?)?;
    }
    Ok(())
}

/// `resolveModule(name, base)`: the file that the file `base` requires as `name`, a built-in name such as `node:fs`,
/// or `undefined` when no file has the name. A package that does not export the name throws the error of Node.
fn resolve_module<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>) -> Result<Value<'js>, Thrown> {
    let (name, base) = (args.get::<String>(0)?, args.get::<String>(1)?);
    match resolvers(ctx)?.resolve(Kind::Require, Path::new(&base), &name) {
        Ok(Resolved::Builtin(builtin)) if super::state::<Rc<RefCell<Modules>>>(ctx)?.borrow().has(&builtin) => {
            builtin.into_js(ctx)
        }
        Ok(Resolved::Builtin(builtin)) => Err(crate::loader::throw_coded(
            ctx,
            "ERR_UNKNOWN_BUILTIN_MODULE",
            &format!("No such built-in module: {builtin}"),
        )),
        Ok(Resolved::File(path, _)) => resolvers(ctx)?.display_path(&path).to_string_lossy().into_js(ctx),
        Err(error) => match crate::resolve::throw(ctx, Kind::Require, &error, &name, &base) {
            Some(thrown) => Err(thrown),
            None => Ok(ctx.undefined()),
        },
    }
}

/// The resolvers of the runtime.
fn resolvers(ctx: Ctx<'_>) -> Result<Rc<Resolvers>, Thrown> {
    super::state::<Rc<Resolvers>>(ctx)
}
