//! A value that Rust keeps across calls: a timer callback, a stored function, the resolver of a promise.

use std::cell::Cell;
use std::fmt;
use std::ptr::NonNull;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::class::Tracer;
use crate::ctx::Ctx;
use crate::value::Value;

/// A value with no lifetime, which Rust keeps across calls and gives back as a [`Value`] with
/// [`restore`](Self::restore). It holds one reference, like a value does: a clone adds a reference, and a drop frees
/// one.
///
/// Drop each persistent before the [`Engine`](crate::Engine). A persistent that outlives its engine frees nothing,
/// because the runtime is gone: its object stays allocated at the end of the runtime, which a debug build of QuickJS
/// reports as a leak and aborts on. That abort is the signal of the bug.
///
/// An object that a class holds in a persistent needs [`trace`](Self::trace) in the [`trace`](crate::Class::trace) of
/// its class. Without it, a cycle through the persistent leaks.
pub struct Persistent {
    alive: Rc<Cell<bool>>,
    runtime: NonNull<qjs::JSRuntime>,
    raw: qjs::JSValue,
}

impl Persistent {
    /// Keep `value`: the persistent adds one reference to it.
    pub fn save(value: &Value<'_>) -> Self {
        let ctx = value.ctx();
        // SAFETY: a context has a runtime, and the value is alive.
        let runtime = unsafe { NonNull::new_unchecked(qjs::JS_GetRuntime(ctx.as_ptr())) };
        // SAFETY: the value is alive, and the persistent owns the new reference.
        let raw = unsafe { qjs::JS_DupValue(ctx.as_ptr(), value.as_raw()) };
        Self {
            alive: Rc::clone(&ctx.shared().alive),
            runtime,
            raw,
        }
    }

    /// The value, with a new reference.
    ///
    /// # Panics
    ///
    /// Panics when the persistent belongs to another engine.
    pub fn restore<'js>(&self, ctx: Ctx<'js>) -> Value<'js> {
        assert!(
            Rc::ptr_eq(&self.alive, &ctx.shared().alive),
            "a persistent belongs to another engine"
        );
        // SAFETY: the persistent owns a reference of a value of this runtime, and the new reference goes to the value.
        unsafe { ctx.value(qjs::JS_DupValue(ctx.as_ptr(), self.raw)) }
    }

    /// Whether `value` is the object that the persistent keeps.
    pub(crate) fn is(&self, value: &Value<'_>) -> bool {
        // SAFETY: the check reads only tags and pointers.
        unsafe {
            qjs::JS_VALUE_GET_TAG(self.raw) == qjs::JS_VALUE_GET_TAG(value.as_raw())
                && qjs::JS_VALUE_GET_PTR(self.raw) == qjs::JS_VALUE_GET_PTR(value.as_raw())
        }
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

impl Clone for Persistent {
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
        }
    }
}

impl Drop for Persistent {
    fn drop(&mut self) {
        if self.alive.get() {
            // SAFETY: the runtime is alive, and the persistent owns one reference.
            unsafe { qjs::JS_FreeValueRT(self.runtime.as_ptr(), self.raw) }
        }
    }
}

impl fmt::Debug for Persistent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Persistent")
            .field("alive", &self.alive.get())
            .finish_non_exhaustive()
    }
}
