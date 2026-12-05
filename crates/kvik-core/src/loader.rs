//! The module names and the module loader. A built-in module has a name with a prefix, such as `node:fs`, and the
//! table of [`Modules`] holds each one. A user module has the absolute path of its file.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{Ctx, Exception, Module};
use url::Url;

use crate::error::{ErrorClass, throw};
use crate::native;
use crate::program::{Program, normal};
use crate::strip::{Cache, StripError};

/// The bytecode of the built-in modules of a host, which `kvik_build::bake` wrote.
#[derive(Debug, Clone, Copy, Default)]
pub struct BakedModules(&'static [(&'static str, &'static [u8])]);

impl BakedModules {
    /// The modules of `table`: the name and the bytecode of each one.
    ///
    /// # Safety
    ///
    /// Each bytecode of `table` comes from `kvik_build::bake` of a build with the same rquickjs version, for a target of
    /// the same byte order. The engine reads bytecode without checks.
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
enum Source {
    /// Bytecode of [`BakedModules`].
    Bytecode(&'static [u8]),
    /// A native module.
    Native,
}

/// A module of a compiled program: its bytecode, and the path that its `import.meta` shows.
#[derive(Debug)]
struct Compiled {
    bytecode: Vec<u8>,
    path: PathBuf,
}

/// The built-in modules by name, and their prefixes. Only a built-in module imports a module of
/// `<prefix>:internal/`.
#[derive(Debug)]
pub(crate) struct Modules {
    table: HashMap<&'static str, Source>,
    prefixes: HashSet<&'static str>,
    /// The name of the main module, whose `import.meta.main` is `true`.
    pub(crate) main: Option<String>,
    /// The modules of a compiled program by name. With a program, the loader reads no module file.
    program: Option<HashMap<String, Compiled>>,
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
            main: None,
            program: None,
            paths: HashMap::new(),
        };
        modules.insert_baked(baked);
        modules.insert_native(native::GENERAL);
        modules
    }

    /// Add the native module `name`.
    pub(crate) fn insert_native(&mut self, name: &'static str) {
        self.insert(name, Source::Native);
    }

    /// Take each file module from `program`.
    pub(crate) fn insert_program(&mut self, program: &Program) {
        let mut table = HashMap::new();
        for (name, path, bytecode) in program.modules() {
            self.paths.insert(path.clone(), name.clone());
            table.insert(
                name,
                Compiled {
                    bytecode: bytecode.to_vec(),
                    path,
                },
            );
        }
        self.paths.extend(program.aliases());
        self.program = Some(table);
    }

    /// Add each module of `baked`.
    pub(crate) fn insert_baked(&mut self, baked: BakedModules) {
        for (name, bytes) in baked.0 {
            self.insert(name, Source::Bytecode(bytes));
        }
    }

    /// Add the module `name`.
    ///
    /// # Panics
    ///
    /// Panics when a module of the name exists already: two tables of the host give it, a fault of the host.
    fn insert(&mut self, name: &'static str, source: Source) {
        if let Some((prefix, _)) = name.split_once(':') {
            self.prefixes.insert(prefix);
        }
        assert!(
            self.table.insert(name, source).is_none(),
            "two tables give the built-in module {name}"
        );
    }

    /// The name `node:<name>` when a built-in module has it, as Node gives `fs` for `node:fs`.
    fn node_name(&self, name: &str) -> Option<String> {
        let builtin = format!("node:{name}");
        self.table.contains_key(builtin.as_str()).then_some(builtin)
    }

    /// The prefix of `name` when it is the prefix of the built-in modules.
    fn prefix<'n>(&self, name: &'n str) -> Option<&'n str> {
        name.split_once(':')
            .map(|(prefix, _)| prefix)
            .filter(|prefix| self.prefixes.contains(prefix))
    }
}

/// Declare the module of `bytes`, a bytecode of [`BakedModules`].
#[expect(unsafe_code, reason = "the engine reads bytecode without checks")]
fn load_bytecode<'js>(ctx: &Ctx<'js>, bytes: &'static [u8]) -> rquickjs::Result<Module<'js, Declared>> {
    // SAFETY: `BakedModules::new` requires bytecode from `kvik_build::bake` of the same rquickjs version for a target
    // of the same byte order, so the bytecode is valid for this engine.
    unsafe { Module::load(ctx.clone(), bytes) }
}

/// The resolver of every module name. A built-in name and an absolute path stay as they are. A `./` or `../` name
/// starts in the folder of the importer. A bare name of a module of Node, such as `fs`, is `node:fs`.
#[derive(Debug)]
pub(crate) struct NameResolver {
    pub(crate) modules: Rc<RefCell<Modules>>,
    /// Every module can import the `<prefix>:internal/` modules, as in the tests of a host.
    pub(crate) internal_imports: bool,
}

impl Resolver for NameResolver {
    fn resolve<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let modules = self.modules.borrow();
        if let Some(prefix) = modules.prefix(name) {
            let internal = name[prefix.len() + 1..].starts_with("internal/");
            let private = internal && modules.prefix(base).is_none() && !base.is_empty() && !self.internal_imports;
            if prefix == "node" && (private || !modules.table.contains_key(name)) {
                return Err(throw_coded(
                    ctx,
                    "ERR_UNKNOWN_BUILTIN_MODULE",
                    &format!("No such built-in module: {name}"),
                ));
            }
            if private {
                return Err(throw(
                    ctx,
                    ErrorClass::TypeError,
                    &format!(
                        "'{base}' cannot import '{name}': only a built-in module imports a {prefix}:internal module"
                    ),
                ));
            }
            return Ok(name.to_owned());
        }

        let path = if Path::new(name).is_absolute() {
            PathBuf::from(name)
        } else if name.starts_with("./") || name.starts_with("../") {
            match Path::new(base).parent() {
                Some(folder) if Path::new(base).is_absolute() => folder.join(name),
                _ => {
                    return Err(throw(
                        ctx,
                        ErrorClass::TypeError,
                        &format!("'{base}' cannot import '{name}' by a relative path"),
                    ));
                }
            }
        } else if let Some(builtin) = modules.node_name(name) {
            return Ok(builtin);
        } else {
            return Err(throw_coded(
                ctx,
                "ERR_MODULE_NOT_FOUND",
                &format!("Cannot find package '{}' imported from {base}", package_name(name)),
            ));
        };

        let path = normal(&path);
        if let Some(name) = modules.paths.get(&path) {
            return Ok(name.clone());
        }
        if modules.program.is_none() && !path.exists() {
            let importer = if base.is_empty() {
                String::new()
            } else {
                format!(" imported from {base}")
            };
            return Err(throw_coded(
                ctx,
                "ERR_MODULE_NOT_FOUND",
                &format!("Cannot find module '{}'{importer}", path.display()),
            ));
        }
        Ok(path.to_string_lossy().into_owned())
    }
}

/// The name of the package that a bare module name asks for: its first segment, or two with a scope as in `@a/b/c`.
fn package_name(name: &str) -> &str {
    let mut end = name.len();
    let mut segments = name.match_indices('/').map(|(index, _)| index);
    if name.starts_with('@') {
        segments.next();
    }
    if let Some(index) = segments.next() {
        end = index;
    }
    &name[..end]
}

/// Throw a new `Error` with the Node `code` and `message`.
fn throw_coded(ctx: &Ctx<'_>, code: &str, message: &str) -> rquickjs::Error {
    let built = Exception::from_message(ctx.clone(), message).and_then(|error| {
        error.set("code", code)?;
        Ok(error)
    });
    match built {
        Ok(error) => ctx.throw(error.into_value()),
        Err(error) => error,
    }
}

/// Load a native module, the bytecode of a built-in module, a `.ts` file through the strip cache, or a `.js` file as
/// it is. A bytecode module gets its built-in name as `import.meta.url`, and `main` is `false`. A file module gets its
/// `file:` URL, its `filename`, its `dirname`, and `main`.
#[derive(Debug)]
pub(crate) struct ModuleLoader {
    modules: Rc<RefCell<Modules>>,
    cache: Cache,
}

impl ModuleLoader {
    pub(crate) fn new(modules: Rc<RefCell<Modules>>, cache: Cache) -> Self {
        Self { modules, cache }
    }
}

impl Loader for ModuleLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.modules.borrow().table.get(name).copied();
        match source {
            Some(Source::Native) => return Module::declare_def::<native::Native, _>(ctx.clone(), name),
            Some(Source::Bytecode(bytes)) => {
                let module = load_bytecode(ctx, bytes)?;
                let meta = module.meta()?;
                meta.set("url", name)?;
                meta.set("main", false)?;
                return Ok(module);
            }
            None => {}
        }
        if self.modules.borrow().prefix(name).is_some() {
            return Err(throw(
                ctx,
                ErrorClass::TypeError,
                &format!("no built-in module has the name '{name}'"),
            ));
        }

        if let Some(program) = &self.modules.borrow().program {
            let Some(compiled) = program.get(name) else {
                return Err(throw(
                    ctx,
                    ErrorClass::TypeError,
                    &format!("the compiled program has no module {name}: give it to kvik compile with --include"),
                ));
            };
            let module = load_compiled(ctx, &compiled.bytecode)?;
            set_file_meta(
                ctx,
                &module,
                &compiled.path,
                self.modules.borrow().main.as_deref() == Some(name),
            )?;
            return Ok(module);
        }

        let path = Path::new(name);
        let source = std::fs::read_to_string(path)
            .map_err(|error| throw(ctx, ErrorClass::Error, &format!("cannot read {name}: {error}")))?;

        let code = match path.extension().and_then(|extension| extension.to_str()) {
            Some("ts") => match self.cache.javascript(path, &source) {
                Ok(code) => code,
                Err(error @ StripError::Syntax(_)) => {
                    return Err(throw(ctx, ErrorClass::SyntaxError, &error.to_string()));
                }
                Err(error @ StripError::Cache(..)) => return Err(throw(ctx, ErrorClass::Error, &error.to_string())),
            },
            Some("js") => source,
            _ => {
                return Err(throw(
                    ctx,
                    ErrorClass::TypeError,
                    &format!("cannot load {name}: a module is a .ts or .js file"),
                ));
            }
        };

        let module = Module::declare(ctx.clone(), name, code)?;
        set_file_meta(ctx, &module, path, self.modules.borrow().main.as_deref() == Some(name))?;
        Ok(module)
    }
}

/// Give the file module `module` of `path` its `import.meta`: its `file:` URL, its `filename`, its `dirname`, and `main`.
fn set_file_meta<'js>(ctx: &Ctx<'js>, module: &Module<'js, Declared>, path: &Path, main: bool) -> rquickjs::Result<()> {
    let url = Url::from_file_path(path).map_err(|()| {
        throw(
            ctx,
            ErrorClass::TypeError,
            &format!("{} has no file URL", path.display()),
        )
    })?;
    let meta = module.meta()?;
    meta.set("url", url.as_str())?;
    meta.set("filename", path.to_str())?;
    meta.set("dirname", path.parent().and_then(Path::to_str))?;
    meta.set("main", main)?;
    Ok(())
}

/// Declare the module of `bytes`, a bytecode of a compiled program.
#[expect(unsafe_code, reason = "the engine reads bytecode without checks")]
fn load_compiled<'js>(ctx: &Ctx<'js>, bytes: &[u8]) -> rquickjs::Result<Module<'js, Declared>> {
    // SAFETY: `Program::read` checks the stamp of the program, so a kvik of this version and this rquickjs version
    // wrote the bytecode, and `Program::compile` wrote it in this process otherwise.
    unsafe { Module::load(ctx.clone(), bytes) }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use rquickjs::loader::Loader;
    use rquickjs::{Context, Module, Runtime, WriteOptions};

    use super::{BakedModules, ModuleLoader, Modules};
    use crate::strip::Cache;

    #[test]
    #[should_panic(expected = "two tables give the built-in module kvik:internal/failure")]
    fn a_second_table_with_a_name_of_kvik_panics() {
        static TABLE: [(&str, &[u8]); 1] = [("kvik:internal/failure", &[])];
        // SAFETY: the test reads no bytecode: the insert panics first.
        #[expect(unsafe_code, reason = "the test needs a table")]
        let table = unsafe { BakedModules::new(&TABLE) };
        let mut modules = Modules::new(crate::baked::MODULES);

        modules.insert_baked(table);
    }

    #[test]
    fn a_built_in_module_has_its_name_as_its_url_and_no_folder() {
        let folder = crate::testing::folder("a_built_in_module_has_its_name_as_its_url_and_no_folder");
        let runtime = Runtime::new().unwrap();
        let context = Context::full(&runtime).unwrap();
        let bytes = context.with(|ctx| {
            let module = Module::declare(ctx, "test:module", "export const answer = 42;").unwrap();
            module.write(WriteOptions::default()).unwrap()
        });
        let table = Box::leak(Box::new([("test:module", &*Box::leak(bytes.into_boxed_slice()))]));
        // SAFETY: the engine of this test wrote the bytecode.
        #[expect(unsafe_code, reason = "the test gives the bytecode that it wrote")]
        let baked = unsafe { BakedModules::new(table) };

        let (url, dirname) = context.with(|ctx| {
            let module = ModuleLoader::new(Rc::new(RefCell::new(Modules::new(baked))), Cache::new(folder))
                .load(&ctx, "test:module", None)
                .unwrap();
            let meta = module.meta().unwrap();
            (
                meta.get::<_, String>("url").unwrap(),
                meta.contains_key("dirname").unwrap(),
            )
        });

        assert_eq!((url.as_str(), dirname), ("test:module", false));
    }
}
