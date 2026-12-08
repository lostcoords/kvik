//! The build side of kvik: the removal of TypeScript types, and the bake of the built-in modules of a program to
//! QuickJS bytecode. The runtime strips a user file with the same [`strip`], so a built-in module and a user file
//! lose their types the same way.

mod commonjs;
mod imports;
mod typescript;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use kvik_engine::{Code, Ctx, Engine, Loader, Source};

pub use commonjs::{CommonJs, commonjs};
pub use imports::{Import, ImportKind, imports};
pub use typescript::strip;

/// The sources that decide the output of [`strip`]: the oxc versions of `Cargo.toml` and the stripper. A cache key
/// holds them.
pub const STRIP_SOURCES: [&str; 2] = [include_str!("../Cargo.toml"), include_str!("typescript.rs")];

/// The constant of `baked.rs` that gives `TABLE` to kvik.
const MODULES_CONSTANT: &str = r#"
/// The built-in modules that `build.rs` baked.
#[expect(unsafe_code, reason = "kvik reads the bytecode without checks")]
// SAFETY: `kvik_build::bake` wrote the bytecode with the kvik-engine of kvik, for a target of the byte order of the
// build host, which it checks.
pub(crate) const MODULES: kvik_core::BakedModules = unsafe { kvik_core::BakedModules::new(TABLE) };
"#;

/// Bake the built-in modules of the crate of a build script. Call it from `build.rs`.
///
/// - Each `.ts` file below `modules/` becomes QuickJS bytecode with the module name of `collect`.
/// - `OUT_DIR/baked.rs` gets the constant `MODULES`, a `kvik_core::BakedModules`. The crate includes the file in a
///   module of its own and gives `MODULES` to its `kvik_core::Extension`.
///
/// # Errors
///
/// Returns an error when cargo gives no folders, when a file is not valid erasable TypeScript, when two files give one
/// module name, when a module does not compile, or when the target has another byte order than the build host.
pub fn build(prefix: &str) -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let modules = manifest.join("modules");
    bake(&modules, prefix, &PathBuf::from(std::env::var("OUT_DIR")?))
}

/// Compile each `.ts` file below `modules` to QuickJS bytecode, and write to `output/baked.rs` the table
/// `TABLE: &[(&str, &[u8])]` and the constant `MODULES`, which gives it as a `kvik_core::BakedModules`. It prints the
/// `rerun-if-changed` line of `modules`.
///
/// # Errors
///
/// Returns an error when a file is not valid erasable TypeScript, when two files give one module name, when a module
/// does not compile, or when the target has another byte order than the build host.
fn bake(modules: &Path, prefix: &str, output: &Path) -> Result<(), Box<dyn Error>> {
    #[expect(clippy::print_stdout, reason = "a build script talks to cargo on stdout")]
    {
        println!("cargo::rerun-if-changed={}", modules.display());
    }

    let host = if cfg!(target_endian = "little") {
        "little"
    } else {
        "big"
    };
    if std::env::var("CARGO_CFG_TARGET_ENDIAN")? != host {
        return Err("the built-in modules need a target with the byte order of the build host".into());
    }

    let mut sources = BTreeMap::new();
    collect(modules, modules, prefix, &mut sources)?;

    let mut modules = Vec::with_capacity(sources.len());
    for (name, path) in sources {
        let source = std::fs::read_to_string(&path)?;
        modules.push((name, strip(&path, &source)?));
    }
    let compiled = compile(&modules).map_err(|error| error.to_string())?;
    let mut table = String::from("static TABLE: &[(&str, &[u8])] = &[\n");
    for ((name, _), bytes) in modules.iter().zip(compiled) {
        let file = output.join(format!("{}.qjsbc", name.replace([':', '/'], "_")));
        std::fs::write(&file, bytes)?;
        let file = file.to_str().ok_or("the output folder is not UTF-8")?;
        writeln!(table, "    ({name:?}, include_bytes!({file:?})),")?;
    }
    table.push_str("];\n");
    table.push_str(MODULES_CONSTANT);
    std::fs::write(output.join("baked.rs"), table)?;
    Ok(())
}

/// Add each `.ts` file below `folder` to `sources`, with its module name. The name is `<prefix>:` and the path below
/// `modules/` without `.ts`. A module below `modules/runtime/` is the code of a public module, so its name drops
/// `runtime/`: `modules/runtime/tui.ts` is `<prefix>:tui`. A module below `modules/node/` is a module of Node:
/// `modules/node/fs/promises.ts` is `node:fs/promises`. A module below `modules/internal/` is not public, and its name
/// has a `/`.
fn collect(
    root: &Path,
    folder: &Path,
    prefix: &str,
    sources: &mut BTreeMap<String, PathBuf>,
) -> Result<(), Box<dyn Error>> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, prefix, sources)?;
        } else if path.extension().is_some_and(|extension| extension == "ts") {
            let relative = path.strip_prefix(root)?.with_extension("");
            let relative = relative
                .to_str()
                .ok_or("a module path is not UTF-8")?
                .replace('\\', "/");
            let name = match relative.strip_prefix("node/") {
                Some(node) => format!("node:{node}"),
                None => format!("{prefix}:{}", relative.strip_prefix("runtime/").unwrap_or(&relative)),
            };
            if sources.insert(name.clone(), path).is_some() {
                return Err(format!("two files give the module {name}").into());
            }
        }
    }
    Ok(())
}

/// The stack of the JavaScript of the compile engine: the parser of QuickJS recurses on nested code.
const COMPILE_STACK: usize = 8 << 20;

/// The QuickJS bytecode of each JavaScript module of `modules`, a name and a source, in order: its debug data stays,
/// so a stack has its lines, and its source goes. The bytecode keeps each import name as the source wrote it.
///
/// An engine compiles them on a thread of its own, with the stack that the parser needs.
///
/// # Errors
///
/// Returns the syntax error of the first module that does not compile.
pub fn compile(modules: &[(String, String)]) -> Result<Vec<Vec<u8>>, Box<dyn Error + Send + Sync>> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("kvik-compile".to_owned())
            .stack_size(COMPILE_STACK + (2 << 20))
            .spawn_scoped(scope, || compile_here(modules))?
            .join()
            .map_err(|_| "the compile thread panicked")?
    })
}

/// Compile `modules` on a new engine of this thread.
fn compile_here(modules: &[(String, String)]) -> Result<Vec<Vec<u8>>, Box<dyn Error + Send + Sync>> {
    let engine = Engine::new(COMPILE_STACK);
    engine.set_loader(KeepNames);
    let ctx = engine.ctx();
    modules
        .iter()
        .map(|(name, javascript)| {
            Code::text(ctx, javascript.as_str(), name)
                .and_then(|code| code.to_bytecode())
                .map_err(|_| {
                    let error = ctx.catch();
                    let field = |key: &str| error.as_object().and_then(|error| error.get::<String>(key).ok());
                    let message = format!(
                        "{name}: {}: {}",
                        field("name").unwrap_or_else(|| "Error".to_owned()),
                        field("message").unwrap_or_default()
                    );
                    message.into()
                })
        })
        .collect()
}

/// The loader of the compile engine. QuickJS loads the imports of a module when it compiles it: each name stays as the
/// source wrote it, and each import is an empty module.
struct KeepNames;

impl Loader for KeepNames {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> kvik_engine::Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(
        &self,
        ctx: Ctx<'js>,
        name: &str,
        _attributes: &[(String, String)],
    ) -> kvik_engine::Result<Source<'js>> {
        Code::text(ctx, "", name).map(Source::from)
    }
}
