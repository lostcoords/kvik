//! Modules: the loader of the host, imports, bytecode, and native modules.
//!
//! The host gives the engine a [`Loader`]. QuickJS asks it to resolve each import name against the name of the
//! importer, and to load each module that it has not loaded yet. A failure of either one rejects the import with the
//! exception that the loader threw.

use std::any::Any;
use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::convert::IntoJs;
use crate::ctx::{Ctx, c_string};
use crate::engine::{Engine, shared};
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
pub struct Source<'js> {
    kind: Kind<'js>,
    meta: Vec<(String, Value<'js>)>,
}

/// What a [`Source`] holds.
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
    /// byte order. The engine reads bytecode without checks.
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

impl std::fmt::Debug for Source<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.kind {
            Kind::Text(_) => "text",
            Kind::Bytecode(_) => "bytecode",
            Kind::Native(_) => "native",
        };
        f.debug_struct("Source").field("kind", &kind).finish_non_exhaustive()
    }
}

impl Engine {
    /// Use `loader` to resolve and to load each module. A later call replaces the loader. Without a loader, no
    /// import resolves, and a module still compiles with [`Ctx::compile_module`].
    pub fn set_loader(&self, loader: impl Loader) {
        let ctx = self.ctx();
        // SAFETY: the shared state belongs to the live runtime of this engine.
        unsafe {
            *shared(ctx.as_ptr()).loader.borrow_mut() = Some(Rc::new(loader));
            qjs::JS_SetModuleLoaderFunc2(self.runtime_ptr(), Some(normalize), Some(load), None, ptr::null_mut());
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
        // SAFETY: the shared state belongs to the live runtime of the context.
        unsafe {
            let shared = shared(self.as_ptr());
            *shared.main.borrow_mut() = None;
            shared.main_requested.set(true);
        }
        let promise = self.import(name);
        // SAFETY: as above.
        unsafe { shared(self.as_ptr()).main_requested.set(false) };
        promise
    }

    /// The bytecode of the ES module `source` with the name `name`. It keeps the debug data, so a stack has its
    /// lines, and drops the source text. The module is not resolved: the bytecode keeps each import name as the source
    /// wrote it, and a bare engine with no loader compiles it.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`] with a `SyntaxError` when `source` does not parse.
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
            let copy = std::slice::from_raw_parts(bytes, usize::try_from(size).unwrap_or(0)).to_vec();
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

/// The module of the bytecode `bytes`, read and not evaluated.
fn read_bytecode<'js>(ctx: Ctx<'js>, bytes: &[u8]) -> Result<Value<'js>> {
    // SAFETY: `Source::bytecode` makes its caller vouch for the bytes.
    unsafe {
        ctx.check(qjs::JS_ReadObject(
            ctx.as_ptr(),
            bytes.as_ptr(),
            bytes.len() as u64,
            qjs::JS_READ_OBJ_BYTECODE.cast_signed(),
        ))
    }
}

/// The definition of the module that `value` holds, or `None` when `value` is no module.
fn definition(value: &Value<'_>) -> Option<NonNull<qjs::JSModuleDef>> {
    // SAFETY: the tag says that the value holds the pointer of a module; the context keeps the definition alive.
    unsafe {
        if qjs::JS_VALUE_GET_TAG(value.as_raw()) != qjs::JS_TAG_MODULE {
            return None;
        }
        NonNull::new(qjs::JS_VALUE_GET_PTR(value.as_raw()).cast())
    }
}

/// The name of the module `module`.
fn module_name(ctx: Ctx<'_>, module: NonNull<qjs::JSModuleDef>) -> Result<String> {
    // SAFETY: QuickJS gives an atom with a reference, and its text with a reference.
    unsafe {
        let atom = qjs::JS_GetModuleName(ctx.as_ptr(), module.as_ptr());
        let text = qjs::JS_AtomToCStringLen(ctx.as_ptr(), ptr::null_mut(), atom);
        qjs::JS_FreeAtom(ctx.as_ptr(), atom);
        if text.is_null() {
            return Err(Thrown);
        }
        let name = CStr::from_ptr(text).to_string_lossy().into_owned();
        qjs::JS_FreeCString(ctx.as_ptr(), text);
        Ok(name)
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
        let mut names = Vec::with_capacity(length as usize);
        let mut failed = false;
        for index in 0..length as usize {
            let text = qjs::JS_AtomToCStringLen(ctx.as_ptr(), ptr::null_mut(), (*table.add(index)).atom);
            if text.is_null() {
                failed = true;
                break;
            }
            names.push(CStr::from_ptr(text).to_string_lossy().into_owned());
            qjs::JS_FreeCString(ctx.as_ptr(), text);
        }
        qjs::JS_FreePropertyEnum(ctx.as_ptr(), table, length);
        if failed { Err(Thrown) } else { Ok(names) }
    }
}

/// The message of the payload of a panic.
fn panic_message(panic: &(dyn Any + Send)) -> &str {
    panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("no message")
}

/// Run `f`, a callback of the loader of the host. A panic of `f` throws an `Error` in place of an unwind through C.
fn guarded<T>(ctx: Ctx<'_>, what: &str, f: impl FnOnce() -> Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(panic) => Err(ctx.throw_error(&format!("the module {what} panicked: {}", panic_message(&*panic)))),
    }
}

/// The loader of the engine of `ctx`.
fn loader(ctx: Ctx<'_>) -> Option<Rc<dyn Loader>> {
    // SAFETY: QuickJS calls the module functions only after `Engine::set_loader`, in a live runtime.
    unsafe { shared(ctx.as_ptr()).loader.borrow().clone() }
}

/// The module normalizer of QuickJS: [`Loader::resolve`].
unsafe extern "C" fn normalize(
    ctx: *mut qjs::JSContext,
    base: *const c_char,
    name: *const c_char,
    _opaque: *mut std::ffi::c_void,
) -> *mut c_char {
    // SAFETY: QuickJS gives a live context and two C strings.
    unsafe {
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        let Some(loader) = loader(ctx) else {
            return ptr::null_mut();
        };
        let base = CStr::from_ptr(base).to_string_lossy();
        let name = CStr::from_ptr(name).to_string_lossy();
        let main_requested = base.is_empty() && shared(ctx.as_ptr()).main_requested.replace(false);
        let Ok(resolved) = guarded(ctx, "resolver", || loader.resolve(ctx, &base, &name)) else {
            return ptr::null_mut();
        };
        if main_requested {
            *shared(ctx.as_ptr()).main.borrow_mut() = Some(resolved.clone());
        }
        let end = resolved.find('\0').unwrap_or(resolved.len());
        qjs::js_strndup(ctx.as_ptr(), resolved.as_ptr().cast(), end as u64)
    }
}

/// The module loader of QuickJS: [`Loader::load`], then the definition of the module.
unsafe extern "C" fn load(
    ctx: *mut qjs::JSContext,
    name: *const c_char,
    _opaque: *mut std::ffi::c_void,
    _attributes: qjs::JSValue,
) -> *mut qjs::JSModuleDef {
    // SAFETY: QuickJS gives a live context and a C string.
    unsafe {
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        let Some(loader) = loader(ctx) else {
            return ptr::null_mut();
        };
        let name = CStr::from_ptr(name).to_string_lossy();
        let module = guarded(ctx, "loader", || {
            let source = loader.load(ctx, &name)?;
            define(ctx, &name, source)
        });
        module.map_or(ptr::null_mut(), NonNull::as_ptr)
    }
}

/// The definition of the module `name` from `source`, with its `import.meta`.
fn define<'js>(ctx: Ctx<'js>, name: &str, source: Source<'js>) -> Result<NonNull<qjs::JSModuleDef>> {
    let Source { kind, meta } = source;
    let module = match kind {
        Kind::Native(exports) => return native_module(ctx, name, &exports),
        Kind::Text(text) => compile_text(ctx, name, text)?,
        Kind::Bytecode(bytes) => read_bytecode(ctx, &bytes)?,
    };
    let Some(definition) = definition(&module) else {
        return Err(ctx.throw_type_error(&format!("the bytecode of {name} is not a module")));
    };
    let compiled_name = module_name(ctx, definition)?;
    if compiled_name != name {
        return Err(ctx.throw_error(&format!(
            "the bytecode of {name} has the module name {compiled_name}: compile it with the name that loads it"
        )));
    }
    // SAFETY: QuickJS gives the object of `import.meta` with a new reference.
    let meta_object = unsafe { ctx.check(qjs::JS_GetImportMeta(ctx.as_ptr(), definition.as_ptr()))? };
    let meta_object = Object::from_value(meta_object).ok_or(Thrown)?;
    // SAFETY: the shared state belongs to the live runtime of the context.
    let main = unsafe { shared(ctx.as_ptr()).main.borrow().as_deref() == Some(name) };
    meta_object.set("url", name)?;
    meta_object.set("main", main)?;
    for (key, value) in meta {
        meta_object.set(&key, value)?;
    }
    Ok(definition)
}

/// The definition of the native module `name`, with one export for each own enumerable property of `exports`.
fn native_module<'js>(ctx: Ctx<'js>, name: &str, exports: &Object<'js>) -> Result<NonNull<qjs::JSModuleDef>> {
    let c_name = c_string(name);
    // SAFETY: QuickJS gives a new module definition, which the context keeps.
    let module = unsafe {
        NonNull::new(qjs::JS_NewCModule(
            ctx.as_ptr(),
            c_name.as_ptr(),
            Some(initialize_native),
        ))
    };
    let module = module.ok_or(Thrown)?;
    let snapshot = Object::new(ctx)?;
    for key in own_names(ctx, exports)? {
        let value: Value<'js> = exports.get(&key)?;
        snapshot.define(&key, value, true)?;
        let c_key = c_string(&key);
        // SAFETY: the module is not instantiated yet.
        if unsafe { qjs::JS_AddModuleExport(ctx.as_ptr(), module.as_ptr(), c_key.as_ptr()) } < 0 {
            return Err(Thrown);
        }
    }
    // SAFETY: the module takes the reference of the snapshot, which `initialize_native` reads.
    unsafe { qjs::JS_SetModulePrivateValue(ctx.as_ptr(), module.as_ptr(), snapshot.into_value().into_raw()) };
    Ok(module)
}

/// The initializer of a native module: give each export its value from the snapshot of the module.
unsafe extern "C" fn initialize_native(ctx: *mut qjs::JSContext, module: *mut qjs::JSModuleDef) -> c_int {
    // SAFETY: QuickJS gives a live context and the module that `native_module` made.
    unsafe {
        let ctx = Ctx::from_raw(NonNull::new_unchecked(ctx));
        match export_snapshot(ctx, module) {
            Ok(()) => 0,
            Err(Thrown) => -1,
        }
    }
}

/// Export each property of the snapshot of `module`.
///
/// # Safety
///
/// `module` is a native module of `native_module`, in the evaluation of its initializer.
unsafe fn export_snapshot<'js>(ctx: Ctx<'js>, module: *mut qjs::JSModuleDef) -> Result<()> {
    // SAFETY: QuickJS gives the private value with a new reference.
    let snapshot = unsafe { ctx.value(qjs::JS_GetModulePrivateValue(ctx.as_ptr(), module)) };
    let snapshot =
        Object::from_value(snapshot).ok_or_else(|| ctx.throw_type_error("a native module has no exports"))?;
    for key in own_names(ctx, &snapshot)? {
        let value: Value<'js> = snapshot.get(&key)?;
        let c_key = c_string(&key);
        // SAFETY: `JS_SetModuleExport` takes the reference of the value.
        if unsafe { qjs::JS_SetModuleExport(ctx.as_ptr(), module, c_key.as_ptr(), value.into_raw()) } < 0 {
            return Err(ctx.throw_type_error(&format!("a native module has no export {key}")));
        }
    }
    Ok(())
}
