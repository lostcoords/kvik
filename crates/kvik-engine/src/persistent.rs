//! A value that Rust keeps across calls: a timer callback, a stored function, the resolver of a promise.

use std::cell::Cell;
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::class::Tracer;
use crate::ctx::Ctx;
use crate::value::Value;

/// A value type that a persistent keeps, such as `Function<'js>`: its kind is the type with the lifetime `'static`.
pub trait Persist<'js>: AsRef<Value<'js>> {
    /// The type with the lifetime `'static`, which names the persistent: `Persistent<Function<'static>>`.
    type Kind: Restore;
}

/// The kind of a persistent, such as `Function<'static>`: [`Persistent::restore`] gives a value of its type in the
/// borrow of an engine.
pub trait Restore: 'static {
    /// The type in the borrow of an engine.
    type Of<'js>;

    /// The value of `value`, which a value of this type was.
    #[doc(hidden)]
    fn of(value: Value<'_>) -> Self::Of<'_>;
}

impl<'js> Persist<'js> for Value<'js> {
    type Kind = Value<'static>;
}

impl Restore for Value<'static> {
    type Of<'js> = Value<'js>;

    fn of(value: Value<'_>) -> Value<'_> {
        value
    }
}

/// Let a persistent keep the object type `$name`.
macro_rules! persist {
    ($($name:ident),*) => {$(
        impl<'js> Persist<'js> for crate::$name<'js> {
            type Kind = crate::$name<'static>;
        }

        impl Restore for crate::$name<'static> {
            type Of<'js> = crate::$name<'js>;

            fn of(value: Value<'_>) -> crate::$name<'_> {
                crate::$name::from_value_unchecked(value)
            }
        }
    )*};
}

persist!(Object, Array, Function, Promise, Uint8Array, Int32Array);

/// A value with no lifetime, which Rust keeps across calls and gives back with [`restore`](Self::restore), as a value
/// of the type that it saved: `Persistent<Function<'static>>` keeps a function. It holds one reference, like a value
/// does: a clone adds a reference, and a drop frees one.
///
/// Drop each persistent before the [`Engine`](crate::Engine). A persistent that outlives its engine frees nothing,
/// because the runtime is gone: its object stays allocated at the end of the runtime, which a debug build of QuickJS
/// reports as a leak and aborts on. That abort is the signal of the bug.
///
/// An object that a class holds in a persistent needs [`trace`](Self::trace) in the [`trace`](crate::Class::trace) of
/// its class. Without it, a cycle through the persistent leaks.
pub struct Persistent<T: Restore = Value<'static>> {
    alive: Rc<Cell<bool>>,
    runtime: NonNull<qjs::JSRuntime>,
    raw: qjs::JSValue,
    _kind: PhantomData<fn() -> T>,
}

impl<T: Restore> Persistent<T> {
    /// Keep `value`: the persistent adds one reference to it.
    pub fn save<'js, V: Persist<'js, Kind = T>>(value: &V) -> Self {
        let value = value.as_ref();
        let ctx = value.ctx();
        // SAFETY: a context has a runtime, and the value is alive.
        let runtime = unsafe { NonNull::new_unchecked(qjs::JS_GetRuntime(ctx.as_ptr())) };
        // SAFETY: the value is alive, and the persistent owns the new reference.
        let raw = unsafe { qjs::JS_DupValue(ctx.as_ptr(), value.as_raw()) };
        Self {
            alive: Rc::clone(&ctx.shared().alive),
            runtime,
            raw,
            _kind: PhantomData,
        }
    }

    /// The value, with a new reference.
    ///
    /// # Panics
    ///
    /// Panics when the persistent belongs to another engine.
    pub fn restore<'js>(&self, ctx: Ctx<'js>) -> T::Of<'js> {
        assert!(
            Rc::ptr_eq(&self.alive, &ctx.shared().alive),
            "a persistent belongs to another engine"
        );
        // SAFETY: the persistent owns a reference of a value of this runtime, and the new reference goes to the value.
        T::of(unsafe { ctx.value(qjs::JS_DupValue(ctx.as_ptr(), self.raw)) })
    }

    /// Whether `value` is the object that the persistent keeps.
    pub(crate) fn is(&self, value: &Value<'_>) -> bool {
        qjs::JS_VALUE_GET_TAG(self.raw) == qjs::JS_VALUE_GET_TAG(value.as_raw())
            && qjs::JS_VALUE_GET_PTR(self.raw) == qjs::JS_VALUE_GET_PTR(value.as_raw())
    }

    /// Mark the value for the cycle collector, from the [`trace`](crate::Class::trace) of a class that holds the
    /// persistent.
    ///
    /// # Safety
    ///
    /// The data that traces owns `self`, and marks it once in each trace: the collector takes each mark as one
    /// reference of the data, and a mark too many frees an object that is still in use.
    ///
    /// # Panics
    ///
    /// Panics when the persistent belongs to another engine than the class.
    pub unsafe fn trace(&self, tracer: &mut Tracer) {
        tracer.mark(&self.alive, self.raw);
    }
}

impl<T: Restore> Clone for Persistent<T> {
    fn clone(&self) -> Self {
        let raw = if self.alive.get() {
            // SAFETY: the runtime is alive, so the persistent holds a live reference.
            unsafe { qjs::JS_DupValueRT(self.runtime.as_ptr(), self.raw) }
        } else {
            self.raw
        };
        Self {
            alive: Rc::clone(&self.alive),
            runtime: self.runtime,
            raw,
            _kind: PhantomData,
        }
    }
}

impl<T: Restore> Drop for Persistent<T> {
    fn drop(&mut self) {
        if self.alive.get() {
            // SAFETY: the runtime is alive, and the persistent owns one reference.
            unsafe { qjs::JS_FreeValueRT(self.runtime.as_ptr(), self.raw) }
        }
    }
}

impl<T: Restore> fmt::Debug for Persistent<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Persistent")
            .field("alive", &self.alive.get())
            .finish_non_exhaustive()
    }
}
