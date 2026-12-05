//! The build side of kvik: the removal of TypeScript types, and the bake of the built-in modules of a program to
//! QuickJS bytecode. The runtime strips a user file with the same [`strip`], so a built-in module and a user file
//! lose their types the same way.

mod imports;
mod typescript;

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{CatchResultExt, Context, Ctx, Module, Runtime, WriteOptions};

pub use imports::imports;
pub use typescript::strip;

/// The sources that decide the output of [`strip`]: the oxc versions of `Cargo.toml` and the stripper. A cache key
/// holds them.
pub const STRIP_SOURCES: [&str; 2] = [include_str!("../Cargo.toml"), include_str!("typescript.rs")];

/// The constant of `baked.rs` that gives `TABLE` to kvik.
const MODULES_CONSTANT: &str = r#"
/// The built-in modules that `build.rs` baked.
#[expect(unsafe_code, reason = "kvik reads the bytecode without checks")]
// SAFETY: `kvik_build::bake` wrote the bytecode with the rquickjs version of kvik, for a target of the byte order of the
// build host, which it checks.
pub(crate) const MODULES: kvik_core::BakedModules = unsafe { kvik_core::BakedModules::new(TABLE) };
"#;

/// Bake the built-in modules of the crate of a build script. Call it from `build.rs`.
///
/// - Each module of `modules/runtime/` needs a declaration `declare module "<prefix>:<name>"` in `types/`, and each
///   module of `modules/node/` a declaration `declare module "node:<path>"`. Each such declaration needs its module.
/// - Each `.ts` file below `modules/` becomes QuickJS bytecode with the name `prefix:` and its path without `.ts`. A
///   module of `modules/runtime/` drops `runtime/`: `modules/runtime/tui.ts` is `prefix:tui`. A module of
///   `modules/node/` is a module of Node: `modules/node/fs/promises.ts` is `node:fs/promises`.
/// - `OUT_DIR/baked.rs` gets the constant `MODULES`, a `kvik_core::BakedModules`. The crate includes the file in a
///   module of its own and gives `MODULES` to its `kvik_core::Extension`.
///
/// # Errors
///
/// Returns an error when cargo gives no folders, when a module or a declaration is missing, when a file is not valid
/// erasable TypeScript, when two files give one module name, when a module does not compile, or when the target has
/// another byte order than the build host.
pub fn build(prefix: &str) -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let modules = manifest.join("modules");
    check_declarations(&modules, &manifest.join("types"), prefix)?;
    bake(&modules, prefix, &PathBuf::from(std::env::var("OUT_DIR")?))
}

/// Compile each `.ts` file below `modules` to QuickJS bytecode, and write to `output/baked.rs` the table
/// `TABLE: &[(&str, &[u8])]` and the constant `MODULES`, which gives it as a `kvik_core::BakedModules`. The name of
/// a module is `prefix:` and its path below `modules` without `.ts`. A module below `modules/runtime/` is the code of a
/// public module, so its name drops `runtime/`: `modules/runtime/tui.ts` is `prefix:tui`. A module below
/// `modules/node/` is `node:` and its path below `modules/node/`. It prints the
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

    let runtime = Runtime::new()?;
    runtime.set_loader(KeepName, EmptyModule);
    let mut table = String::from("static TABLE: &[(&str, &[u8])] = &[\n");
    for (name, path) in sources {
        let source = std::fs::read_to_string(&path)?;
        let javascript = strip(&path, &source)?;
        let bytes = compile(&runtime, &name, &javascript)?;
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

/// Add each `.ts` file below `folder` to `sources`, with its module name.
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
            let name = module_name(prefix, &relative);
            if sources.insert(name.clone(), path).is_some() {
                return Err(format!("two files give the module {name}").into());
            }
        }
    }
    Ok(())
}

/// The name of the module of the file at `relative`, its path below `modules/` without `.ts`.
fn module_name(prefix: &str, relative: &str) -> String {
    if let Some(node) = relative.strip_prefix("node/") {
        return format!("node:{node}");
    }
    format!("{prefix}:{}", relative.strip_prefix("runtime/").unwrap_or(relative))
}

/// The QuickJS bytecode of the JavaScript module `javascript` with the name `name`: its debug data stays, so a stack has
/// its lines, and its source goes. The bytecode keeps each import name as the source wrote it.
///
/// # Errors
///
/// Returns the syntax error of the module.
pub fn bytecode(name: &str, javascript: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let runtime = Runtime::new()?;
    runtime.set_loader(KeepName, EmptyModule);
    compile(&runtime, name, javascript)
}

/// The bytecode of the module `name`.
fn compile(runtime: &Runtime, name: &str, javascript: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let context = Context::full(runtime)?;
    context.with(|ctx| {
        let module = Module::declare(ctx.clone(), name, javascript)
            .catch(&ctx)
            .map_err(|error| format!("{name}: {error}"))?;
        let options = WriteOptions {
            strip_source: true,
            ..WriteOptions::default()
        };
        Ok(module.write(options)?)
    })
}

/// Keep each name: the bytecode stores the name of an import as the source wrote it.
struct KeepName;

impl Resolver for KeepName {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        _base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        Ok(name.to_owned())
    }
}

/// An empty module for each import.
struct EmptyModule;

impl Loader for EmptyModule {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        Module::declare(ctx.clone(), name, "")
    }
}

/// Check that each public module has a declaration in `types/`, and each such declaration has its code: a module of
/// `modules/runtime/` needs `declare module "<prefix>:<name>"`, and a module of `modules/node/` needs
/// `declare module "node:<path>"`. A name of the prefix with a `/`, such as `<prefix>:internal/native`, is not public,
/// and a declaration of another prefix is an augmentation.
///
/// # Errors
///
/// Returns an error when the two lists differ, or when a file cannot be read.
fn check_declarations(modules: &Path, types: &Path, prefix: &str) -> Result<(), Box<dyn Error>> {
    #[expect(clippy::print_stdout, reason = "a build script talks to cargo on stdout")]
    {
        println!("cargo::rerun-if-changed={}", types.display());
    }
    let mut public = BTreeSet::new();
    for path in files_with_suffix(&modules.join("runtime"), ".ts")? {
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            public.insert(format!("{prefix}:{stem}"));
        }
    }
    let mut node = BTreeMap::new();
    let node_folder = modules.join("node");
    if node_folder.is_dir() {
        collect(&node_folder, &node_folder, "node", &mut node)?;
    }
    public.extend(node.into_keys());

    let opening = format!("declare module \"{prefix}:");
    let mut declared = BTreeSet::new();
    for path in files_with_suffix(types, ".d.ts")? {
        for line in std::fs::read_to_string(&path)?.lines() {
            if let Some(rest) = line.strip_prefix(&opening)
                && let Some((name, _)) = rest.split_once('"')
                && !name.contains('/')
            {
                declared.insert(format!("{prefix}:{name}"));
            } else if let Some(rest) = line.strip_prefix("declare module \"node:")
                && let Some((name, _)) = rest.split_once('"')
            {
                declared.insert(format!("node:{name}"));
            }
        }
    }
    if public == declared {
        Ok(())
    } else {
        Err(format!("modules has {public:?}, and types declares {declared:?}: each needs the other").into())
    }
}

/// The names of the functions and the classes that the block `declare module "<module>"` of `declarations` exports,
/// sorted, each once: an overload declares its name again. Without the block, no names. A test of a native module
/// compares them with the exports.
pub fn declared_names(declarations: &str, module: &str) -> Vec<String> {
    let opening = format!("declare module \"{module}\" {{");
    let Some(start) = declarations.find(&opening) else {
        return Vec::new();
    };
    let block = declarations[start..].split("\n}\n").next().unwrap_or_default();
    let mut names: Vec<String> = block
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("export function ")
                .or_else(|| line.strip_prefix("export class "))
        })
        .map(|line| line.split(['(', '<', ' ']).next().unwrap_or_default().to_owned())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The files of `folder` whose names end with `suffix`, or none when the folder is missing.
fn files_with_suffix(folder: &Path, suffix: &str) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();
    if folder.is_dir() {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(suffix))
            {
                files.push(path);
            }
        }
    }
    Ok(files)
}
