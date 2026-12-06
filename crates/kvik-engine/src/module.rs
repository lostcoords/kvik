//! Modules: the loader of the host, imports, bytecode, and native modules.
//!
//! QuickJS asks the [`Loader`] to resolve each import name against the name of the importer, and to load each module
//! that it has not loaded yet. A failure of either one rejects the import with the exception that the loader threw.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::convert::IntoJs;
use crate::ctx::{Ctx, c_string};
use crate::engine::{Engine, EngineError};
use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

/// The module loader of a host.
pub trait Loader: 'static {
    /// The name of the module that `name` asks for, as written in the module `base`. `base` is empty for an import
    /// of the host, such as [`Ctx::import`]. The name that this gives is the name of the module: two names that
    /// resolve to the same name are one module, and a name that this gave resolves to itself. Throw the error that
    /// the import rejects with; the host decides its class and its code.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] after it throws.
    fn resolve(&self, ctx: Ctx<'_>, base: &str, name: &str) -> Result<String>;

    /// The module `name`, a name that [`Loader::resolve`] gave. It runs once for each name.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] after it throws.
    fn load<'js>(&self, ctx: Ctx<'js>, name: &str) -> Result<Source<'js>>;
}

/// A module that a [`Loader`] gives.
#[derive(Debug)]
pub enum Source<'js> {
    /// An ES module.
    Code(Code<'js>),
    /// A native module with one export for each own enumerable property of the object, by its name. The properties
    /// are read when the module loads: a later change of the object does not reach the module. It has no
    /// `import.meta`.
    Native(Object<'js>),
}

impl<'js> From<Code<'js>> for Source<'js> {
    fn from(code: Code<'js>) -> Self {
        Self::Code(code)
    }
}

/// A compiled ES module that has not run, with the entries of its `import.meta`.
///
/// `import.meta` has `url`, which is the name of the module, and `main`, which is `true` for the module that
/// [`Ctx::import_main`] started. [`Code::meta`] adds an entry, or replaces one of them.
///
/// A compile adds the module to the context under its name, as a load does: a later import of the name finds it, and
/// its loader does not run. A compile also loads each import of the module, through the loader. A loader compiles
/// only the module that it loads, and a [`Compiler`] has an engine of its own.
#[derive(Debug)]
pub struct Code<'js> {
    module: Value<'js>,
    meta: Vec<(String, Value<'js>)>,
}

impl<'js> Code<'js> {
    /// The ES module of the source text `source`, with the name `name`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] with a `SyntaxError` when `source` does not parse.
    pub fn text(ctx: Ctx<'js>, source: impl Into<String>, name: &str) -> Result<Self> {
        let flags = qjs::JS_EVAL_TYPE_MODULE | qjs::JS_EVAL_FLAG_COMPILE_ONLY;
        let module = ctx.eval_flags(source.into(), name, flags)?;
        Ok(Self::of(module))
    }

    /// The ES module of `bytes`, which [`Compiler::compile`] wrote with the name `name`.
    ///
    /// # Errors
    ///
    /// Throws an `Error` when the module of the bytecode has another name.
    ///
    /// # Safety
    ///
    /// `bytes` is the output of [`Compiler::compile`] of the same build of the engine, for a target of the same
    /// byte order. The engine reads bytecode without checks, and takes it for a module.
    pub unsafe fn bytecode(ctx: Ctx<'js>, bytes: &[u8], name: &str) -> Result<Self> {
        // SAFETY: the caller vouches for the bytes, and QuickJS gives the module or the exception marker.
        let module = unsafe {
            ctx.check(qjs::JS_ReadObject(
                ctx.as_ptr(),
                bytes.as_ptr(),
                bytes.len(),
                qjs::JS_READ_OBJ_BYTECODE.cast_signed(),
            ))?
        };
        let code = Self::of(module);
        let compiled_name = code.name()?;
        if compiled_name != name {
            return Err(ctx.throw_error(&format!(
                "the bytecode of {name} has the module name {compiled_name}: compile it with the name that loads it"
            )));
        }
        Ok(code)
    }

    /// Set the entry `key` of `import.meta` to `value`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn meta(mut self, key: &str, value: impl IntoJs<'js>) -> Result<Self> {
        self.meta.push((key.to_owned(), value.into_js(self.module.ctx())?));
        Ok(self)
    }

    fn of(module: Value<'js>) -> Self {
        Self {
            module,
            meta: Vec::new(),
        }
    }

    /// The definition of the module, which the context keeps alive.
    fn definition(&self) -> NonNull<qjs::JSModuleDef> {
        // SAFETY: a module value holds the pointer of its definition.
        unsafe { NonNull::new_unchecked(qjs::JS_VALUE_GET_PTR(self.module.as_raw()).cast()) }
    }

    /// The name that the module was compiled with.
    fn name(&self) -> Result<String> {
        let ctx = self.module.ctx();
        // SAFETY: QuickJS gives the name as an atom with a reference, which this frees.
        unsafe {
            let atom = qjs::JS_GetModuleName(ctx.as_ptr(), self.definition().as_ptr());
            let name = atom_string(ctx, atom);
            qjs::JS_FreeAtom(ctx.as_ptr(), atom);
            name
        }
    }
}

impl Engine {
    /// Use `loader` to resolve and to load each module. A later call replaces the loader. Without a loader, no
    /// import resolves.
    pub fn set_loader(&self, loader: impl Loader) {
        *self.ctx().shared().loader.borrow_mut() = Some(Rc::new(loader));
        // SAFETY: the runtime is alive, and the trampolines read the loader that is stored before them.
        unsafe {
            qjs::JS_SetModuleLoaderFunc2(
                self.runtime_ptr(),
                Some(normalize),
                Some(load),
                Some(refuse_attributes),
                ptr::null_mut(),
            );
        }
    }
}

impl<'js> Ctx<'js> {
    /// Import the module `name` as the host does: resolve it against no importer, load it with its imports, and
    /// evaluate it. The result is a promise that fulfills with the namespace of the module after its evaluation, top-level
    /// `await` included, and rejects with the exception of the loader or of the module. Run the jobs of the engine
    /// to settle it.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn import(self, name: &str) -> Result<Value<'js>> {
        let name = c_string(name);
        // SAFETY: QuickJS gives a new promise, and reads the two names and the attributes during the call.
        unsafe {
            self.check(qjs::JS_LoadModule(
                self.as_ptr(),
                c"".as_ptr(),
                name.as_ptr(),
                qjs::JS_UNDEFINED,
            ))
        }
    }

    /// Import the module `name` as [`Ctx::import`] does, and mark it as the main module: its `import.meta.main` is
    /// `true`, and the `main` of each other module is `false`. A later call chooses another main module.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the name does not resolve, with the throw of the loader, and when the engine is out of
    /// memory.
    pub fn import_main(self, name: &str) -> Result<Value<'js>> {
        let shared = self.shared();
        let loader = shared.loader.borrow().clone();
        let loader = loader.ok_or_else(|| self.throw_error("the engine has no module loader"))?;
        let resolved = crate::function::guarded(self, "the module resolver", || loader.resolve(self, "", name))?;
        *shared.main.borrow_mut() = Some(resolved.clone());
        self.import(&resolved)
    }
}

/// The stack of the engine of a [`Compiler`]. The parser of QuickJS recurses on nested code.
const COMPILE_STACK: usize = 8 << 20;

/// An engine that compiles ES modules to bytecode, for [`Code::bytecode`]. Each import of a module resolves to its name
/// as the source wrote it, and loads as an empty module: the bytecode keeps the names, and the loader of the engine that
/// runs it resolves them. It is an engine, so it takes its thread, as [`Engine::new`] says.
#[derive(Debug)]
pub struct Compiler {
    engine: Engine,
}

/// The failure of a compile: the name and the message of the `SyntaxError`, as `SyntaxError: unexpected token`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError(pub String);

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CompileError {}

/// The loader of a [`Compiler`]: each name is itself, and each module is empty.
struct KeepNames;

impl Loader for KeepNames {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str) -> Result<Source<'js>> {
        Code::text(ctx, "", name).map(Source::from)
    }
}

impl Compiler {
    /// Start the engine of the compiler.
    ///
    /// # Errors
    ///
    /// Returns the [`EngineError`] of [`Engine::new`].
    pub fn new() -> std::result::Result<Self, EngineError> {
        let engine = Engine::new(COMPILE_STACK)?;
        engine.set_loader(KeepNames);
        Ok(Self { engine })
    }

    /// The bytecode of the ES module `source` with the name `name`. It keeps the debug data, so a stack has its
    /// lines, and drops the source text.
    ///
    /// # Errors
    ///
    /// Returns the [`CompileError`] of a `source` that does not parse.
    pub fn compile(&self, source: &str, name: &str) -> std::result::Result<Vec<u8>, CompileError> {
        let ctx = self.engine.ctx();
        let code = Code::text(ctx, source, name).map_err(|Thrown { .. }| {
            let error = ctx.catch();
            let field = |key: &str| Object::from_value(error.clone()).and_then(|error| error.get::<String>(key).ok());
            CompileError(format!(
                "{}: {}",
                field("name").unwrap_or_else(|| "Error".to_owned()),
                field("message").unwrap_or_default()
            ))
        })?;
        let mut size = 0;
        let flags = qjs::JS_WRITE_OBJ_BYTECODE | qjs::JS_WRITE_OBJ_STRIP_SOURCE;
        // SAFETY: QuickJS writes `size` bytes in a buffer that it allocated, which this function frees. A module
        // always writes: only an engine out of memory fails, which aborts in Rust too.
        unsafe {
            let bytes = qjs::JS_WriteObject(ctx.as_ptr(), &raw mut size, code.module.as_raw(), flags.cast_signed());
            if bytes.is_null() {
                drop(ctx.catch());
                return Err(CompileError("the engine is out of memory".to_owned()));
            }
            let copy = std::slice::from_raw_parts(bytes, size).to_vec();
            qjs::js_free(ctx.as_ptr(), bytes.cast());
            Ok(copy)
        }
    }
}

/// The string of `atom`.
///
/// # Safety
///
/// `atom` is an atom of the context.
unsafe fn atom_string(ctx: Ctx<'_>, atom: qjs::JSAtom) -> Result<String> {
    // SAFETY: QuickJS gives the text with a reference, which this function frees.
    unsafe {
        let text = qjs::JS_AtomToCStringLen(ctx.as_ptr(), ptr::null_mut(), atom);
        if text.is_null() {
            return Err(Thrown);
        }
        let string = CStr::from_ptr(text).to_string_lossy().into_owned();
        qjs::JS_FreeCString(ctx.as_ptr(), text);
        Ok(string)
    }
}

/// The names of the own enumerable string properties of `object`.
pub(crate) fn own_names<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<Vec<String>> {
    let mut table = ptr::null_mut();
    let mut length = 0;
    let flags = qjs::JS_GPN_STRING_MASK | qjs::JS_GPN_ENUM_ONLY;
    // SAFETY: QuickJS gives a table of `length` properties, which this function frees with its atoms.
    unsafe {
        if qjs::JS_GetOwnPropertyNames(
            ctx.as_ptr(),
            &raw mut table,
            &raw mut length,
            object.as_raw(),
            flags.cast_signed(),
        ) < 0
        {
            return Err(Thrown);
        }
        let names = (0..length as usize)
            .map(|index| atom_string(ctx, (*table.add(index)).atom))
            .collect();
        qjs::JS_FreePropertyEnum(ctx.as_ptr(), table, length);
        names
    }
}

/// The module normalizer of QuickJS: [`Loader::resolve`].
unsafe extern "C" fn normalize(
    ctx: *mut qjs::JSContext,
    base: *const c_char,
    name: *const c_char,
    _opaque: *mut c_void,
) -> *mut c_char {
    // SAFETY: QuickJS gives a live context and two C strings, and calls this only after `Engine::set_loader`.
    unsafe {
        let ctx = Ctx::from_callback(ctx);
        let shared = ctx.shared();
        let Some(loader) = shared.loader.borrow().clone() else {
            return ptr::null_mut();
        };
        let base = CStr::from_ptr(base).to_string_lossy().into_owned();
        let name = CStr::from_ptr(name).to_string_lossy().into_owned();
        let Ok(resolved) = crate::function::guarded(ctx, "the module resolver", || loader.resolve(ctx, &base, &name))
        else {
            return ptr::null_mut();
        };
        qjs::js_strndup(ctx.as_ptr(), resolved.as_ptr().cast(), resolved.len())
    }
}

/// The module loader of QuickJS: [`Loader::load`], then the definition of the module.
unsafe extern "C" fn load(
    ctx: *mut qjs::JSContext,
    name: *const c_char,
    _opaque: *mut c_void,
    _attributes: qjs::JSValue,
) -> *mut qjs::JSModuleDef {
    // SAFETY: QuickJS gives a live context and a C string, and calls this only after `Engine::set_loader`.
    unsafe {
        let ctx = Ctx::from_callback(ctx);
        let Some(loader) = ctx.shared().loader.borrow().clone() else {
            return ptr::null_mut();
        };
        let name = CStr::from_ptr(name).to_string_lossy().into_owned();
        let module = crate::function::guarded(ctx, "the module loader", || {
            define(ctx, &name, loader.load(ctx, &name)?)
        });
        module.map_or(ptr::null_mut(), NonNull::as_ptr)
    }
}

/// The definition of the module `name` from `source`, with its `import.meta`.
fn define<'js>(ctx: Ctx<'js>, name: &str, source: Source<'js>) -> Result<NonNull<qjs::JSModuleDef>> {
    let code = match source {
        Source::Native(exports) => return native_module(ctx, name, &exports),
        Source::Code(code) => code,
    };
    let definition = code.definition();
    // SAFETY: QuickJS gives the object of `import.meta` with a new reference.
    let meta = unsafe { ctx.check(qjs::JS_GetImportMeta(ctx.as_ptr(), definition.as_ptr()))? };
    let meta = Object::from_value_unchecked(meta);
    meta.set("url", name)?;
    meta.set("main", ctx.shared().main.borrow().as_deref() == Some(name))?;
    for (key, value) in code.meta {
        meta.set(&key, value)?;
    }
    Ok(definition)
}

/// The definition of the native module `name`, with one export for each own enumerable property of `exports`.
fn native_module<'js>(ctx: Ctx<'js>, name: &str, exports: &Object<'js>) -> Result<NonNull<qjs::JSModuleDef>> {
    let snapshot = Object::new(ctx)?;
    let names = own_names(ctx, exports)?;
    for key in &names {
        snapshot.define(key, exports.get::<Value<'js>>(key)?)?;
    }
    let c_name = c_string(name);
    // SAFETY: QuickJS gives a new module definition, which the context keeps. Each step that can throw ran before it,
    // so no half-built module stays in the context.
    let module = unsafe {
        NonNull::new(qjs::JS_NewCModule(
            ctx.as_ptr(),
            c_name.as_ptr(),
            Some(initialize_native),
        ))
    };
    let module = module.ok_or(Thrown)?;
    for key in &names {
        let c_key = c_string(key);
        // SAFETY: the module is not instantiated yet.
        if unsafe { qjs::JS_AddModuleExport(ctx.as_ptr(), module.as_ptr(), c_key.as_ptr()) } < 0 {
            return Err(Thrown);
        }
    }
    // SAFETY: the module takes the reference of the snapshot, which `initialize_native` reads.
    unsafe { qjs::JS_SetModulePrivateValue(ctx.as_ptr(), module.as_ptr(), snapshot.into_value().into_raw()) };
    Ok(module)
}

/// The initializer of a native module: give each export its value from the snapshot of the module. `JS_SetModuleExport`
/// takes the reference of the value.
unsafe extern "C" fn initialize_native(ctx: *mut qjs::JSContext, module: *mut qjs::JSModuleDef) -> c_int {
    // SAFETY: QuickJS gives a live context and the module that `native_module` made, with its snapshot.
    unsafe {
        let ctx = Ctx::from_callback(ctx);
        let Some(snapshot) = Object::from_value(ctx.value(qjs::JS_GetModulePrivateValue(ctx.as_ptr(), module))) else {
            return -1;
        };
        let Ok(keys) = own_names(ctx, &snapshot) else {
            return -1;
        };
        for key in keys {
            let Ok(value) = snapshot.get::<Value<'_>>(&key) else {
                return -1;
            };
            let c_key = c_string(&key);
            if qjs::JS_SetModuleExport(ctx.as_ptr(), module, c_key.as_ptr(), value.into_raw()) < 0 {
                return -1;
            }
        }
        0
    }
}

/// The check of import attributes: kvik supports none yet, so `with { .. }` throws in place of a second load of the
/// same name.
unsafe extern "C" fn refuse_attributes(
    ctx: *mut qjs::JSContext,
    _opaque: *mut c_void,
    _attributes: qjs::JSValue,
) -> c_int {
    // SAFETY: QuickJS gives a live context.
    let ctx = unsafe { Ctx::from_callback(ctx) };
    ctx.throw_syntax_error("import attributes are not supported");
    -1
}
