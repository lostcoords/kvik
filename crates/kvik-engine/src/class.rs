//! Rust data inside a JavaScript object: a class with an opaque value, a finalizer that drops it, and a hook that
//! marks what it holds for the cycle collector.

use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;
use std::ptr;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::convert::{FromJs, IntoJs, wrong_type};
use crate::ctx::{Ctx, c_string};
use crate::error::Result;
use crate::object::Object;
use crate::value::Value;

/// The first class id of Rust types. QuickJS numbers its own classes below it, about 70 of them, and allocates no
/// other id: a clash makes the registration of the class fail.
const FIRST_CLASS: u32 = 128;

thread_local! {
    /// The Rust types that have a class on this thread: the class id of a type is [`FIRST_CLASS`] plus its position.
    /// An engine runs on one thread, so ids that are the same for each runtime of the thread are enough.
    static CLASSES: RefCell<Vec<TypeId>> = const { RefCell::new(Vec::new()) };
}

/// A Rust type that lives inside a JavaScript object, made by [`Instance::new`].
pub trait Class: Sized + 'static {
    /// The name of the class: ASCII text.
    const NAME: &'static str;

    /// Mark each [`Persistent`](crate::Persistent) that `self` holds, with
    /// [`Persistent::trace`](crate::Persistent::trace). A persistent that no trace marks keeps its object alive for
    /// good when the object holds the instance.
    ///
    /// The collector calls this at any allocation, while a native function may hold a borrow of `self`: read each
    /// `RefCell` with `try_borrow`.
    fn trace(&self, _tracer: &mut Tracer) {}
}

/// The marker of the cycle collector, which the [`trace`](Class::trace) of a class gives to each persistent.
pub struct Tracer {
    runtime: *mut qjs::JSRuntime,
    mark: qjs::JS_MarkFunc,
}

impl Tracer {
    /// Mark `value` of `runtime` as held by the class that traces.
    pub(crate) fn mark(&mut self, alive: &Rc<Cell<bool>>, value: qjs::JSValue) {
        // SAFETY: the collector runs this call while the engine of the runtime lives, so its shared state does.
        let shared = unsafe { &*qjs::JS_GetRuntimeOpaque(self.runtime).cast::<crate::engine::Shared>() };
        assert!(
            Rc::ptr_eq(alive, &shared.alive),
            "a class holds a persistent of another engine"
        );
        // SAFETY: the collector runs this call of the runtime, and the value belongs to the runtime.
        unsafe { qjs::JS_MarkValue(self.runtime, value, self.mark) }
    }
}

impl fmt::Debug for Tracer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tracer").finish_non_exhaustive()
    }
}

/// The class id of `T` on this thread, made on the first call.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a program has far fewer than 2^32 Rust types"
)]
fn id<T: Class>() -> u32 {
    CLASSES.with_borrow_mut(|classes| {
        let kind = TypeId::of::<T>();
        let index = classes.iter().position(|known| *known == kind).unwrap_or_else(|| {
            classes.push(kind);
            classes.len() - 1
        });
        FIRST_CLASS + index as u32
    })
}

/// The class id of `T`, with the class registered in the runtime of `ctx`.
fn registered<T: Class>(ctx: Ctx<'_>) -> Result<u32> {
    let id = id::<T>();
    // SAFETY: a context has a runtime.
    let runtime = unsafe { qjs::JS_GetRuntime(ctx.as_ptr()) };
    // SAFETY: the runtime is alive.
    if unsafe { qjs::JS_IsRegisteredClass(runtime, id) } {
        return Ok(id);
    }
    let name = c_string(T::NAME);
    let definition = qjs::JSClassDef {
        class_name: name.as_ptr(),
        finalizer: Some(finalize::<T>),
        gc_mark: Some(mark::<T>),
        call: None,
        exotic: ptr::null_mut(),
    };
    // SAFETY: QuickJS copies the name, and keeps the two functions, which live for the whole process.
    if unsafe { qjs::JS_NewClass(runtime, id, &raw const definition) } < 0 {
        return Err(ctx.throw_error(&format!("the class {} could not be registered", T::NAME)));
    }
    let prototype = Object::new(ctx)?;
    // SAFETY: the context takes the reference of the prototype, a plain object: an instance gets `Object.prototype`
    // through it, so `String(instance)` works.
    unsafe { qjs::JS_SetClassProto(ctx.as_ptr(), id, prototype.into_value().into_raw()) };
    Ok(id)
}

/// The finalizer of a class: drop the data of the object.
unsafe extern "C" fn finalize<T: Class>(_runtime: *mut qjs::JSRuntime, value: qjs::JSValue) {
    // SAFETY: the object has the class of `T`, and `Instance::new` sets its opaque pointer to a leaked `Box<T>` at
    // once. The finalizer runs once.
    drop(unsafe { Box::from_raw(qjs::JS_GetOpaque(value, qjs::JS_GetClassID(value)).cast::<T>()) });
}

/// The mark hook of a class: let the data trace what it holds.
unsafe extern "C" fn mark<T: Class>(runtime: *mut qjs::JSRuntime, value: qjs::JSValue, mark: qjs::JS_MarkFunc) {
    // SAFETY: the object has the class of `T`, and `Instance::new` sets its opaque pointer to a leaked `Box<T>` at
    // once.
    let data = unsafe { &*qjs::JS_GetOpaque(value, qjs::JS_GetClassID(value)).cast::<T>() };
    data.trace(&mut Tracer { runtime, mark });
}

/// An object that holds a [`Class`] value of type `T`: a handle with one reference to the object.
pub struct Instance<'js, T: Class> {
    object: Object<'js>,
    _data: PhantomData<T>,
}

impl<'js, T: Class> Instance<'js, T> {
    /// A new object that holds `data`. QuickJS drops `data` when it frees the object.
    ///
    /// # Errors
    ///
    /// Returns [`Thrown`](crate::Thrown) when the engine is out of memory. `data` drops then.
    pub fn new(ctx: Ctx<'js>, data: T) -> Result<Self> {
        let id = registered::<T>(ctx)?;
        // SAFETY: the class is registered, and QuickJS gives a new object or the exception marker.
        let object = unsafe { ctx.check(qjs::JS_NewObjectClass(ctx.as_ptr(), id))? };
        // SAFETY: the object is an object, and the finalizer drops the box. Nothing runs JavaScript before the call.
        unsafe { qjs::JS_SetOpaque(object.as_raw(), Box::into_raw(Box::new(data)).cast::<c_void>()) };
        Ok(Self {
            object: Object::from_value_unchecked(object),
            _data: PhantomData,
        })
    }

    /// The instance of `value`, or `None` when `value` is no object made by [`Instance::new`] with a `T`.
    pub fn from_value(value: Value<'js>) -> Option<Self> {
        // SAFETY: the call reads only the class of the value, and gives null for another class.
        let data = unsafe { qjs::JS_GetOpaque(value.as_raw(), id::<T>()) };
        (!data.is_null()).then(|| Self {
            object: Object::from_value_unchecked(value),
            _data: PhantomData,
        })
    }

    /// The data. Change it through a `Cell` or a `RefCell` of `T`.
    pub fn get(&self) -> &T {
        // SAFETY: the opaque pointer of an object of this class is a leaked `Box<T>`, which stays valid while the
        // object lives, and the instance holds a reference to the object.
        unsafe { &*qjs::JS_GetOpaque(self.object.as_raw(), id::<T>()).cast::<T>() }
    }
}

impl<T: Class> Clone for Instance<'_, T> {
    fn clone(&self) -> Self {
        Self {
            object: self.object.clone(),
            _data: PhantomData,
        }
    }
}

impl<'js, T: Class> Deref for Instance<'js, T> {
    type Target = Object<'js>;

    fn deref(&self) -> &Object<'js> {
        &self.object
    }
}

impl<T: Class> fmt::Debug for Instance<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Instance")
            .field("class", &T::NAME)
            .finish_non_exhaustive()
    }
}

impl<'js, T: Class> FromJs<'js> for Instance<'js, T> {
    fn from_js(value: &Value<'js>) -> Result<Self> {
        Self::from_value(value.clone()).ok_or_else(|| wrong_type(value, &format!("a {}", T::NAME)))
    }
}

impl<'js, T: Class> IntoJs<'js> for Instance<'js, T> {
    fn into_js(self, _ctx: Ctx<'js>) -> Result<Value<'js>> {
        Ok(self.object.into_value())
    }
}
