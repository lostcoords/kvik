//! The module names and the module loader. A built-in module has a name with a prefix, such as `node:fs`, and the
//! table of [`Modules`] holds each one. A user module has the absolute path of its file.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kvik_engine::{Code, Ctx, Function, IntoJs, Loader, Object, Source, Thrown, Type, Value, string_literal};
use url::Url;

use crate::native;
use crate::program::{Body, Program};
use crate::resolve::{Format, Kind, Resolved, Resolvers};
use crate::runtime::NativeGroup;
use crate::strip::{Cache, StripError};

/// The bytecode of the built-in modules of a host, which `kvik_build::bake` wrote.
#[derive(Debug, Clone, Copy, Default)]
pub struct BakedModules(&'static [(&'static str, &'static [u8])]);

impl BakedModules {
    /// The modules of `table`: the name and the bytecode of each one.
    ///
    /// # Safety
    ///
    /// Each bytecode of `table` comes from `kvik_build::bake` of a build with the same kvik-engine, for a target of the
    /// same byte order. The engine reads bytecode without checks.
    #[expect(
        unsafe_code,
        reason = "the caller vouches for bytecode that the engine reads without checks"
    )]
    pub const unsafe fn new(table: &'static [(&'static str, &'static [u8])]) -> Self {
        Self(table)
    }
}

/// Where the code of a built-in module comes from.
#[derive(Debug, Clone, Copy)]
enum Builtin {
    /// Bytecode of [`BakedModules`].
    Bytecode(&'static [u8]),
    /// A native module, which the groups fill at its load.
    Native(&'static [NativeGroup]),
}

/// A module of a compiled program: its bytecode or its JavaScript, and the path that its `import.meta` shows.
#[derive(Debug)]
struct Compiled {
    body: Body,
    path: PathBuf,
}

/// The built-in modules by name, and their prefixes. Only a built-in module imports a module of
/// `<prefix>:internal/`.
#[derive(Debug)]
pub(crate) struct Modules {
    table: HashMap<&'static str, Builtin>,
    prefixes: HashSet<&'static str>,
    /// The modules of a compiled program by name. With a program, the loader reads no module file.
    program: Option<HashMap<String, Compiled>>,
    /// The text of each file of a compiled program that an import with a `type` reads, by name.
    texts: HashMap<String, String>,
    /// The name of each module of the program by the path that its `import.meta` shows, and by each absolute path that
    /// a source of the program imports.
    paths: HashMap<PathBuf, String>,
}

impl Modules {
    /// The modules of kvik in `baked`, and the general native module.
    pub(crate) fn new(baked: BakedModules) -> Self {
        let mut modules = Self {
            table: HashMap::new(),
            prefixes: HashSet::new(),
            program: None,
            texts: HashMap::new(),
            paths: HashMap::new(),
        };
        modules.insert_baked(baked);
        modules.insert_native(native::GENERAL, native::GENERAL_GROUPS);
        modules
    }

    /// Add the native module `name`, which `groups` fill.
    pub(crate) fn insert_native(&mut self, name: &'static str, groups: &'static [NativeGroup]) {
        self.insert(name, Builtin::Native(groups));
    }

    /// Take each file module from `program`.
    pub(crate) fn insert_program(&mut self, program: Program) {
        self.paths.extend(program.aliases());
        for (name, path, text) in program.texts() {
            self.paths.insert(path, name.clone());
            self.texts.insert(name, text.to_owned());
        }
        let mut table = HashMap::new();
        for (name, path, body) in program.into_modules() {
            self.paths.insert(path.clone(), name.clone());
            table.insert(name, Compiled { body, path });
        }
        self.program = Some(table);
    }

    /// Add each module of `baked`.
    pub(crate) fn insert_baked(&mut self, baked: BakedModules) {
        for (name, bytes) in baked.0 {
            self.insert(name, Builtin::Bytecode(bytes));
        }
    }

    /// Add the module `name`.
    ///
    /// # Panics
    ///
    /// Panics when a module of the name exists already: two tables of the host give it, a fault of the host.
    fn insert(&mut self, name: &'static str, source: Builtin) {
        if let Some((prefix, _)) = name.split_once(':') {
            self.prefixes.insert(prefix);
        }
        assert!(
            self.table.insert(name, source).is_none(),
            "two tables give the built-in module {name}"
        );
    }

    /// Whether a built-in module has the name `name`.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.table.contains_key(name)
    }

    /// The names of the public modules of Node, without the prefix `node:`, in order.
    pub(crate) fn node_names(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self
            .table
            .keys()
            .filter_map(|name| name.strip_prefix("node:"))
            .collect();
        names.sort_unstable();
        names
    }

    /// The prefix of `name` when it is the prefix of the built-in modules.
    fn prefix<'n>(&self, name: &'n str) -> Option<&'n str> {
        name.split_once(':')
            .map(|(prefix, _)| prefix)
            .filter(|prefix| self.prefixes.contains(prefix))
    }
}

/// The module of the CommonJS loader, which the module of a CommonJS file imports.
const COMMONJS: &str = "kvik:internal/commonjs";

/// The loader of every module. It resolves a built-in name as it is, a bare name of a module of Node, such as `fs`, as
/// `node:fs`, and a path or a package of `node_modules` as Node resolves an `import`. It loads a native module, the
/// bytecode of a built-in module, a `.ts` file through the strip cache, a `.js` or `.mjs` file as it is, and a CommonJS
/// file as a module that runs it through the CommonJS loader, with `default` and its exports.
///
/// An import with the attribute `type: "json"` of a `.json` file gives the parsed JSON as the default export, and each
/// key of a JSON object as a named export too, as Bun does. One with `type: "text"` gives the text of any file, as in
/// Bun and Deno. Another attribute, a `json` type for another file, a type for a built-in module, and a `.json` file
/// without the type throw a `TypeError` with the code and the message of Node.
///
/// A built-in module has its name as `import.meta.url`. A file module has its `file:` URL, its `filename`, and its
/// `dirname`. The engine gives `main`.
#[derive(Debug)]
pub(crate) struct ModuleLoader {
    pub(crate) modules: Rc<RefCell<Modules>>,
    pub(crate) resolvers: Rc<Resolvers>,
    pub(crate) cache: Cache,
    /// Every module can import the `<prefix>:internal/` modules, as in the tests of a host.
    pub(crate) internal_imports: bool,
}

impl Loader for ModuleLoader {
    fn resolve(&self, ctx: Ctx<'_>, base: &str, name: &str) -> Result<String, Thrown> {
        let modules = self.modules.borrow();
        if let Some(prefix) = modules.prefix(name) {
            let internal = name[prefix.len() + 1..].starts_with("internal/");
            let private = internal
                && modules.prefix(base).is_none()
                && !base.is_empty()
                && !self.internal_imports
                && !(name == COMMONJS && self.resolvers.format(Path::new(base)) == Some(Format::CommonJs));
            if prefix == "node" && (private || !modules.table.contains_key(name)) {
                return Err(throw_coded(
                    ctx,
                    "ERR_UNKNOWN_BUILTIN_MODULE",
                    &format!("No such built-in module: {name}"),
                ));
            }
            if private {
                return Err(ctx.throw_type_error(&format!(
                    "'{base}' cannot import '{name}': only a built-in module imports a {prefix}:internal module"
                )));
            }
            return Ok(name.to_owned());
        }

        let base_path = if Path::new(base).is_absolute() {
            PathBuf::from(base)
        } else {
            std::env::current_dir().unwrap_or_default().join("[eval]")
        };
        match self.resolvers.resolve(Kind::Import, &base_path, name) {
            Ok(Resolved::Builtin(builtin)) if modules.table.contains_key(builtin.as_str()) => Ok(builtin),
            Ok(Resolved::Builtin(builtin)) => Err(throw_coded(
                ctx,
                "ERR_UNKNOWN_BUILTIN_MODULE",
                &format!("No such built-in module: {builtin}"),
            )),
            Ok(Resolved::File(path, _)) => Ok(path.to_string_lossy().into_owned()),
            Err(crate::resolve::Failure::NotFound)
                if modules.program.is_some()
                    && (name.starts_with('/') || name.starts_with("./") || name.starts_with("../")) =>
            {
                let path = crate::program::normal(&base_path.parent().unwrap_or(Path::new("/")).join(name));
                Err(ctx.throw_type_error(&format!(
                    "the compiled program has no module {}: give it to kvik compile with --include",
                    path.display()
                )))
            }
            Err(error) => Err(crate::resolve::throw(ctx, Kind::Import, &error, name, base)
                .unwrap_or_else(|| ctx.throw_error(&format!("Cannot find module '{name}'")))),
        }
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, attributes: &[(String, String)]) -> Result<Source<'js>, Thrown> {
        if !attributes.is_empty() {
            return self.load_text(ctx, name, attributes);
        }
        let builtin = self.modules.borrow().table.get(name).copied();
        match builtin {
            Some(Builtin::Native(groups)) => return native::exports(ctx, groups).map(Source::Native),
            // SAFETY: `BakedModules::new` requires bytecode from `kvik_build::bake` of the same kvik-engine for a
            // target of the same byte order.
            #[expect(unsafe_code, reason = "the engine reads bytecode without checks")]
            Some(Builtin::Bytecode(bytes)) => return unsafe { Code::bytecode(ctx, bytes, name) }.map(Source::from),
            None => {}
        }
        if self.modules.borrow().prefix(name).is_some() {
            return Err(ctx.throw_type_error(&format!("no built-in module has the name '{name}'")));
        }

        if let Some(program) = &self.modules.borrow().program {
            if self.resolvers.format(Path::new(name)) == Some(Format::Json) {
                return Err(missing_json_attribute(ctx, Path::new(name)));
            }
            let Some(compiled) = program.get(name) else {
                return Err(ctx.throw_type_error(&format!(
                    "the compiled program has no module {name}: give it to kvik compile with --include"
                )));
            };
            let code = match &compiled.body {
                // SAFETY: `Program::read` checks the stamp of the program, so a kvik of this version and this engine
                // wrote the bytecode, and `Program::compile` wrote it in this process otherwise.
                #[expect(unsafe_code, reason = "the engine reads bytecode without checks")]
                Body::Bytecode(bytecode) => unsafe { Code::bytecode(ctx, bytecode, name) }?,
                Body::JavaScript(javascript) => Code::text(ctx, javascript.as_str(), name)?,
                Body::File => {
                    return Err(throw_coded(
                        ctx,
                        "ERR_UNKNOWN_FILE_EXTENSION",
                        &format!("Unsupported module format for {name}"),
                    ));
                }
                Body::CommonJs(source) => {
                    let mut names = Vec::new();
                    let mut seen = HashSet::from([PathBuf::from(name)]);
                    self.exports_of(
                        Path::new(name),
                        kvik_build::commonjs(source).unwrap_or_default(),
                        &mut names,
                        &mut seen,
                    );
                    return Code::text(ctx, facade(&compiled.path.to_string_lossy(), &names), name).map(Source::from);
                }
            };
            return file_meta(ctx, code, &compiled.path).map(Source::from);
        }

        let path = Path::new(name);
        let format = self.resolvers.format(path).unwrap_or(Format::Module);
        let source = self
            .resolvers
            .read(path)
            .map_err(|error| ctx.throw_error(&format!("cannot read {name}: {error}")))?;
        let code = match format {
            Format::Module
                if path
                    .extension()
                    .is_some_and(|extension| extension == "ts" || extension == "mts") =>
            {
                match self.cache.javascript(path, &source) {
                    Ok(code) => code,
                    Err(error @ StripError::Syntax(_)) => {
                        return Err(ctx.throw_syntax_error(&error.to_string()));
                    }
                    Err(error @ StripError::Cache(..)) => return Err(ctx.throw_error(&error.to_string())),
                }
            }
            Format::Module => source,
            Format::CommonJs | Format::Detect => match kvik_build::commonjs(&source) {
                None if format == Format::Detect => {
                    self.resolvers.set_format(path, Format::Module);
                    source
                }
                found => {
                    self.resolvers.set_format(path, Format::CommonJs);
                    let mut names = Vec::new();
                    let mut seen = HashSet::from([path.to_path_buf()]);
                    self.exports_of(path, found.unwrap_or_default(), &mut names, &mut seen);
                    return Code::text(ctx, facade(name, &names), name).map(Source::from);
                }
            },
            Format::Json => return Err(missing_json_attribute(ctx, path)),
            Format::Other => {
                let extension = path.extension().map_or_default(|extension| extension.to_string_lossy());
                return Err(throw_coded(
                    ctx,
                    "ERR_UNKNOWN_FILE_EXTENSION",
                    &format!("Unknown file extension \".{extension}\" for {name}"),
                ));
            }
        };
        file_meta(ctx, Code::text(ctx, code, name)?, path).map(Source::from)
    }
}

impl ModuleLoader {
    /// The module of an import of `name` with `attributes`, which are `type: "json"` or `type: "text"`: its default
    /// export is the parsed JSON or the text of the file.
    fn load_text<'js>(
        &self,
        ctx: Ctx<'js>,
        name: &str,
        attributes: &[(String, String)],
    ) -> Result<Source<'js>, Thrown> {
        let unsupported = |key: &str, value: &str| {
            throw_coded(
                ctx,
                "ERR_IMPORT_ATTRIBUTE_UNSUPPORTED",
                &format!(
                    "Import attribute \"{key}\" with value \"{value}\" is not supported in {}",
                    url_of(name)
                ),
            )
        };
        if let Some((key, value)) = attributes.iter().find(|(key, _)| key != "type") {
            return Err(unsupported(key, value));
        }
        let kind = attributes.first().map_or("", |(_, value)| value.as_str());
        if kind != "json" && kind != "text" {
            return Err(unsupported("type", kind));
        }
        let modules = self.modules.borrow();
        if modules.prefix(name).is_some()
            || (kind == "json" && Path::new(name).extension().is_none_or(|extension| extension != "json"))
        {
            return Err(throw_coded(
                ctx,
                "ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE",
                &format!("Module \"{}\" is not of type \"{kind}\"", url_of(name)),
            ));
        }
        let text = if modules.program.is_some() {
            modules.texts.get(name).cloned().ok_or_else(|| {
                ctx.throw_type_error(&format!(
                    "the compiled program has no file {name}: import it with a literal name and its type"
                ))
            })?
        } else {
            std::fs::read_to_string(name).map_err(|error| ctx.throw_error(&format!("cannot read {name}: {error}")))?
        };
        let exports = Object::new(ctx)?;
        let value = if kind == "json" {
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            ctx.parse_json(text, name).map_err(|_| {
                let error = ctx.catch();
                if let Some(object) = Object::from_value(error.clone())
                    && let Ok(message) = object.get::<String>("message")
                {
                    _ = object.set("message", format!("{name}: {message}"));
                }
                ctx.throw(error)
            })?
        } else {
            text.into_js(ctx)?
        };
        if let Some(object) = Object::from_value(value.clone()).filter(|_| value.type_of() == Type::Object) {
            for key in object.keys()? {
                exports.define(&key, object.get::<Value<'js>>(&key)?)?;
            }
        }
        exports.define("default", value)?;
        Ok(Source::Native(exports))
    }
    /// Add to `names` the exports of `found`, the scan of the CommonJS file `path`, and of each CommonJS file that it
    /// re-exports, as Node finds them. A re-export that does not resolve adds no name.
    fn exports_of(
        &self,
        path: &Path,
        found: kvik_build::CommonJs,
        names: &mut Vec<String>,
        seen: &mut HashSet<PathBuf>,
    ) {
        for name in found.exports {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        for reexport in found.reexports {
            let Ok(Resolved::File(file, Format::CommonJs | Format::Detect)) =
                self.resolvers.resolve(Kind::Require, path, &reexport)
            else {
                continue;
            };
            if seen.insert(file.clone())
                && let Ok(source) = self.resolvers.read(&file)
                && let Some(found) = kvik_build::commonjs(&source)
            {
                self.exports_of(&file, found, names, seen);
            }
        }
    }
}

/// Whether the main module `name` is a CommonJS file, which runs as a callback and not as a job.
pub(crate) fn is_commonjs_main(ctx: Ctx<'_>, name: &str) -> bool {
    let Some(resolvers) = ctx.userdata::<Rc<Resolvers>>() else {
        return false;
    };
    let Ok(Resolved::File(path, format)) = resolvers.resolve(Kind::Import, Path::new("/"), name) else {
        return false;
    };
    match format {
        Format::CommonJs => true,
        Format::Detect => resolvers
            .read(&path)
            .is_ok_and(|source| kvik_build::commonjs(&source).is_some()),
        _ => false,
    }
}

/// The source of the module of the CommonJS file `name`: it runs the file through the CommonJS loader, and exports
/// `module.exports` as `default` and as `module.exports`, and each own property of `names` that it has.
fn facade(name: &str, names: &[String]) -> String {
    let mut source = format!(
        "import {{ load }} from \"{COMMONJS}\";\n\
         const exports = load({}, undefined, import.meta.main);\n\
         export {{ exports as default, exports as \"module.exports\" }};\n",
        string_literal(name)
    );
    for (index, export) in names
        .iter()
        .filter(|export| *export != "default" && *export != "module.exports")
        .enumerate()
    {
        let export = string_literal(export);
        _ = write!(
            source,
            "let e{index};\ntry {{ if (Object.hasOwn(exports, {export})) e{index} = exports[{export}]; }} catch {{}}\n\
             export {{ e{index} as {export} }};\n"
        );
    }
    source
}

/// The error for a JSON module requested without its import type.
fn missing_json_attribute(ctx: Ctx<'_>, path: &Path) -> Thrown {
    let url = url_of(&path.to_string_lossy());
    throw_coded(
        ctx,
        "ERR_IMPORT_ATTRIBUTE_MISSING",
        &format!("Module \"{url}\" needs an import attribute of \"type: json\""),
    )
}

/// The URL that names the module `name` in an error, as in Node: the `file:` URL of a file, or the name of a built-in
/// module.
fn url_of(name: &str) -> String {
    Url::from_file_path(name).map_or_else(|()| name.to_owned(), String::from)
}

/// `code` of the file `path`, with its `file:` URL, its `filename`, its `dirname`, and `resolve`, which gives the URL
/// of a module that the file can import: a URL or a path as it is, without a look at the files, as Node gives it.
fn file_meta<'js>(ctx: Ctx<'js>, code: Code<'js>, path: &Path) -> Result<Code<'js>, Thrown> {
    let url = file_url(ctx, path)?;
    let base = Url::parse(&url).map_err(|error| ctx.throw_type_error(&error.to_string()))?;
    let name = path.to_string_lossy().into_owned();
    let resolve = Function::new(ctx, "resolve", 2, move |ctx, args| {
        let specifier = args.get::<String>(0)?;
        if let Ok(url) = Url::parse(&specifier) {
            return url.as_str().into_js(ctx);
        }
        if specifier.starts_with('/') || specifier.starts_with("./") || specifier.starts_with("../") {
            let url = base
                .join(&specifier)
                .map_err(|error| ctx.throw_type_error(&error.to_string()))?;
            return url.as_str().into_js(ctx);
        }
        let resolved = ctx.resolve(&name, &specifier)?;
        if Path::new(&resolved).is_absolute() {
            file_url(ctx, Path::new(&resolved))?.into_js(ctx)
        } else {
            resolved.into_js(ctx)
        }
    })?;
    code.meta("url", url)?
        .meta("filename", path.to_str())?
        .meta("dirname", path.parent().and_then(Path::to_str))?
        .meta("resolve", resolve.into_value())
}

/// The `file:` URL of `path`.
fn file_url(ctx: Ctx<'_>, path: &Path) -> Result<String, Thrown> {
    Url::from_file_path(path)
        .map(String::from)
        .map_err(|()| ctx.throw_type_error(&format!("{} has no file URL", path.display())))
}

/// Throw a new error with the Node `code` and `message`: a `TypeError` for the codes that Node gives one.
pub(crate) fn throw_coded(ctx: Ctx<'_>, code: &str, message: &str) -> Thrown {
    let thrown = match code {
        "ERR_IMPORT_ATTRIBUTE_MISSING"
        | "ERR_IMPORT_ATTRIBUTE_UNSUPPORTED"
        | "ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE"
        | "ERR_UNKNOWN_FILE_EXTENSION"
        | "ERR_PACKAGE_IMPORT_NOT_DEFINED" => ctx.throw_type_error(message),
        _ => ctx.throw_error(message),
    };
    let error = ctx.catch();
    if let Some(object) = Object::from_value(error.clone())
        && object.set("code", code).is_err()
    {
        return thrown;
    }
    ctx.throw(error)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use kvik_engine::{Engine, JobResult, Object, Promise};

    use super::{BakedModules, ModuleLoader, Modules};
    use crate::resolve::Resolvers;
    use crate::strip::Cache;

    #[test]
    #[should_panic(expected = "two tables give the built-in module kvik:internal/numbers")]
    fn a_second_table_with_a_name_of_kvik_panics() {
        static TABLE: [(&str, &[u8]); 1] = [("kvik:internal/numbers", &[])];
        // SAFETY: the test reads no bytecode: the insert panics first.
        #[expect(unsafe_code, reason = "the test needs a table")]
        let table = unsafe { BakedModules::new(&TABLE) };
        let mut modules = Modules::new(crate::baked::MODULES);

        modules.insert_baked(table);
    }

    #[test]
    fn a_built_in_module_has_its_name_as_its_url_and_no_folder() {
        let folder = crate::testing::folder("a_built_in_module_has_its_name_as_its_url_and_no_folder");
        let source = "export const url = import.meta.url; export const folder = 'dirname' in import.meta;";
        let bytes = kvik_build::compile(&[("test:module".to_owned(), source.to_owned())]).unwrap();
        let table = Box::leak(Box::new([(
            "test:module",
            &*Box::leak(bytes[0].clone().into_boxed_slice()),
        )]));
        // SAFETY: kvik-build of this build wrote the bytecode.
        #[expect(unsafe_code, reason = "the test gives the bytecode that it compiled")]
        let baked = unsafe { BakedModules::new(table) };
        let engine = Engine::new(1 << 20);
        engine.set_loader(ModuleLoader {
            modules: Rc::new(RefCell::new(Modules::new(baked))),
            resolvers: Rc::new(Resolvers::new()),
            cache: Cache::new(folder),
            internal_imports: false,
        });

        let promise = Promise::from_value(engine.ctx().import("test:module").unwrap()).unwrap();
        while !matches!(engine.run_job(), JobResult::Idle) {}
        let namespace = Object::from_value(promise.result()).unwrap();

        assert_eq!(namespace.get::<String>("url").unwrap(), "test:module");
        assert!(!namespace.get::<bool>("folder").unwrap());
    }
}
