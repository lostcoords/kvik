//! Modules: the loader of the host, imports, bytecode, and native modules.
//!
//! QuickJS asks the [`Loader`] to resolve each import name against the name of the importer, and to load each module
//! that it has not loaded yet. A failure of either one rejects the import with the exception that the loader threw.

use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::convert::IntoJs;
use crate::ctx::{Ctx, c_string};
use crate::engine::Engine;
use crate::error::{Result, Thrown};
use crate::object::Object;
use crate::value::Value;

/// The module loader of a host.
pub trait Loader: 'static {
    /// The name of the module that `name` asks for, as written in the module `base`. `base` is empty for an import
    /// of the host, such as [`Ctx::import`]. The name that this gives is the name of the module: two names that
    /// resolve to the same name are one module. Throw the error that the import rejects with; the host decides its
    /// class and its code.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] after it throws.
    fn resolve(&self, ctx: Ctx<'_>, base: &str, name: &str) -> Result<String>;

    /// The code of the module `name`, a name that [`Loader::resolve`] gave. It runs once for each name.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] after it throws.
    fn load<'js>(&self, ctx: Ctx<'js>, name: &str) -> Result<Source<'js>>;
}

/// The code of a module, with the entries of its `import.meta`.
///
/// `import.meta` has `url`, which is the name of the module, and `main`, which is `true` for the module that
/// [`Ctx::import_main`] started. [`Source::meta`] adds an entry, or replaces one of them.
#[derive(Debug)]
pub struct Source<'js> {
    kind: Kind<'js>,
    meta: Vec<(String, Value<'js>)>,
}

/// What a [`Source`] holds.
#[derive(Debug)]
enum Kind<'js> {
    Text(String),
    Bytecode(Cow<'static, [u8]>),
    Native(Object<'js>),
}

impl<'js> Source<'js> {
    /// The source text of an ES module.
    pub fn text(text: impl Into<String>) -> Self {
        Self::of(Kind::Text(text.into()))
    }

    /// The bytecode of an ES module, which [`Ctx::compile_module`] wrote. The module must have been compiled with
    /// the name that the loader loads it with.
    ///
    /// # Safety
    ///
    /// `bytes` is the output of [`Ctx::compile_module`] of the same build of the engine, for a target of the same
    /// byte order. The engine reads bytecode without checks, and takes it for a module.
    pub unsafe fn bytecode(bytes: impl Into<Cow<'static, [u8]>>) -> Self {
        Self::of(Kind::Bytecode(bytes.into()))
    }

    /// A native module with one export for each own enumerable property of `exports`, by its name. The properties
    /// are read when the module loads: a later change of `exports` does not reach the module.
    pub fn native(exports: Object<'js>) -> Self {
        Self::of(Kind::Native(exports))
    }

    /// Set the entry `key` of `import.meta` to `value`. A native module has no `import.meta`.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn meta(mut self, ctx: Ctx<'js>, key: &str, value: impl IntoJs<'js>) -> Result<Self> {
        self.meta.push((key.to_owned(), value.into_js(ctx)?));
        Ok(self)
    }

    fn of(kind: Kind<'js>) -> Self {
        Self { kind, meta: Vec::new() }
    }
}

impl Engine {
    /// Use `loader` to resolve and to load each module. A later call replaces the loader. Without a loader, no
    /// import resolves, and a module still compiles with [`Ctx::compile_module`].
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
    /// Returns [`Thrown`] when the engine is out of memory.
    pub fn import_main(self, name: &str) -> Result<Value<'js>> {
        let shared = self.shared();
        *shared.main.borrow_mut() = None;
        shared.main_requested.set(true);
        let promise = self.import(name);
        shared.main_requested.set(false);
        promise
    }

    /// The bytecode of the ES module `source` with the name `name`. It keeps the debug data, so a stack has its
    /// lines, and drops the source text. The module is not resolved: the bytecode keeps each import name as the source
    /// wrote it, and a bare engine with no loader compiles it.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] with a `SyntaxError` when `source` does not parse.
    #[expect(clippy::cast_possible_truncation, reason = "kvik runs on 64-bit targets")]
    pub fn compile_module(self, name: &str, source: &str) -> Result<Vec<u8>> {
        let module = compile_text(self, name, source.to_owned())?;
        let mut size = 0;
        let flags = qjs::JS_WRITE_OBJ_BYTECODE | qjs::JS_WRITE_OBJ_STRIP_SOURCE;
        // SAFETY: QuickJS writes `size` bytes in a buffer that it allocated, which this function frees.
        unsafe {
            let bytes = qjs::JS_WriteObject(self.as_ptr(), &raw mut size, module.as_raw(), flags.cast_signed());
            if bytes.is_null() {
                return Err(Thrown);
            }
            let copy = std::slice::from_raw_parts(bytes, size as usize).to_vec();
            qjs::js_free(self.as_ptr(), bytes.cast());
            Ok(copy)
        }
    }
}

/// The module of the source text `text`, compiled and not evaluated, under the name `name`.
fn compile_text<'js>(ctx: Ctx<'js>, name: &str, text: String) -> Result<Value<'js>> {
    let mut bytes = text.into_bytes();
    let length = bytes.len();
    bytes.push(0);
    let file = c_string(name);
    let flags = qjs::JS_EVAL_TYPE_MODULE | qjs::JS_EVAL_FLAG_COMPILE_ONLY;
    // SAFETY: QuickJS reads `length` bytes of the source, which ends with the zero byte that it needs.
    unsafe {
        ctx.check(qjs::JS_Eval(
            ctx.as_ptr(),
            bytes.as_ptr().cast(),
            length as u64,
            file.as_ptr(),
            flags.cast_signed(),
        ))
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
fn own_names<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<Vec<String>> {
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
        let main_requested = base.is_empty() && shared.main_requested.replace(false);
        let Ok(resolved) = crate::function::guarded(ctx, "the module resolver", || loader.resolve(ctx, &base, &name))
        else {
            return ptr::null_mut();
        };
        let copy = qjs::js_strndup(ctx.as_ptr(), resolved.as_ptr().cast(), resolved.len() as u64);
        if main_requested {
            *shared.main.borrow_mut() = Some(resolved);
        }
        copy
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
    let module = match source.kind {
        Kind::Native(exports) => return native_module(ctx, name, &exports),
        Kind::Text(text) => compile_text(ctx, name, text)?,
        // SAFETY: `Source::bytecode` makes its caller vouch for the bytes.
        Kind::Bytecode(bytes) => unsafe {
            ctx.check(qjs::JS_ReadObject(
                ctx.as_ptr(),
                bytes.as_ptr(),
                bytes.len() as u64,
                qjs::JS_READ_OBJ_BYTECODE.cast_signed(),
            ))?
        },
    };
    // SAFETY: a module value holds the pointer of its definition, which the context keeps alive.
    let definition =
        unsafe { NonNull::new_unchecked(qjs::JS_VALUE_GET_PTR(module.as_raw()).cast::<qjs::JSModuleDef>()) };
    // SAFETY: QuickJS gives the name as an atom with a reference.
    let compiled_name = unsafe {
        let atom = qjs::JS_GetModuleName(ctx.as_ptr(), definition.as_ptr());
        let compiled_name = atom_string(ctx, atom);
        qjs::JS_FreeAtom(ctx.as_ptr(), atom);
        compiled_name?
    };
    if compiled_name != name {
        return Err(ctx.throw_error(&format!(
            "the bytecode of {name} has the module name {compiled_name}: compile it with the name that loads it"
        )));
    }
    // SAFETY: QuickJS gives the object of `import.meta` with a new reference.
    let meta = unsafe { ctx.check(qjs::JS_GetImportMeta(ctx.as_ptr(), definition.as_ptr()))? };
    let meta = Object::from_value_unchecked(meta);
    meta.set("url", name)?;
    meta.set("main", ctx.shared().main.borrow().as_deref() == Some(name))?;
    for (key, value) in source.meta {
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
