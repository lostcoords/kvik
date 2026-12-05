//! A value that Rust keeps across calls: a timer callback, a stored function, the resolver of a promise.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::ptr::{self, NonNull};
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::class::Tracer;
use crate::ctx::Ctx;
use crate::value::Value;

/// Whether the runtime of a [`Persistent`] is still alive.
struct Token {
    alive: Cell<bool>,
}

thread_local! {
    /// The token of each runtime of this thread that holds a persistent. An engine runs on one thread, so a registry
    /// per thread needs no lock.
    static RUNTIMES: RefCell<Vec<(*mut qjs::JSRuntime, Rc<Token>)>> = const { RefCell::new(Vec::new()) };
}

/// The token of `runtime`. The first call for a runtime makes the token, and has QuickJS mark it dead when the runtime
/// frees. A new runtime at the address of a freed one gets a new token.
fn token(runtime: NonNull<qjs::JSRuntime>) -> Rc<Token> {
    RUNTIMES.with_borrow_mut(|runtimes| {
        if let Some((_, token)) = runtimes.iter().find(|(known, _)| *known == runtime.as_ptr()) {
            return Rc::clone(token);
        }
        // SAFETY: the runtime is alive, and QuickJS runs the finalizer on this thread when it frees the runtime.
        let status = unsafe { qjs::JS_AddRuntimeFinalizer(runtime.as_ptr(), Some(retire), ptr::null_mut()) };
        assert!(status == 0, "the JavaScript engine is out of memory");
        let token = Rc::new(Token { alive: Cell::new(true) });
        runtimes.push((runtime.as_ptr(), Rc::clone(&token)));
        token
    })
}

/// The finalizer of a runtime: mark its token dead, so that a persistent that outlives the engine frees nothing.
unsafe extern "C" fn retire(runtime: *mut qjs::JSRuntime, _arg: *mut std::ffi::c_void) {
    RUNTIMES
        .try_with(|runtimes| {
            runtimes.borrow_mut().retain(|(known, token)| {
                let ours = *known == runtime;
                if ours {
                    token.alive.set(false);
                }
                !ours
            });
        })
        .unwrap_or(());
}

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
    token: Rc<Token>,
    runtime: NonNull<qjs::JSRuntime>,
    raw: qjs::JSValue,
}

impl Persistent {
    /// Keep `value`: the persistent adds one reference to it.
    ///
    /// # Panics
    ///
    /// Panics when QuickJS is out of memory for the few bytes that it keeps for the runtime, once per runtime.
    pub fn save(value: &Value<'_>) -> Self {
        let ctx = value.ctx();
        // SAFETY: a context has a runtime, and the value is alive.
        let runtime = unsafe { NonNull::new_unchecked(qjs::JS_GetRuntime(ctx.as_ptr())) };
        // SAFETY: the value is alive, and the persistent owns the new reference.
        let raw = unsafe { qjs::JS_DupValue(ctx.as_ptr(), value.as_raw()) };
        Self {
            token: token(runtime),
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
        // SAFETY: a context has a runtime.
        let runtime = unsafe { qjs::JS_GetRuntime(ctx.as_ptr()) };
        assert!(
            self.token.alive.get() && runtime == self.runtime.as_ptr(),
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
    pub fn trace(&self, tracer: &mut Tracer) {
        tracer.mark(self.runtime.as_ptr(), self.raw);
    }
}

impl Clone for Persistent {
    fn clone(&self) -> Self {
        let raw = if self.token.alive.get() {
            // SAFETY: the runtime is alive, so the persistent holds a live reference.
            unsafe { qjs::JS_DupValueRT(self.runtime.as_ptr(), self.raw) }
        } else {
            self.raw
        };
        Self {
            token: Rc::clone(&self.token),
            runtime: self.runtime,
            raw,
        }
    }
}

impl Drop for Persistent {
    fn drop(&mut self) {
        if self.token.alive.get() {
            // SAFETY: the runtime is alive, and the persistent owns one reference.
            unsafe { qjs::JS_FreeValueRT(self.runtime.as_ptr(), self.raw) }
        }
    }
}

impl fmt::Debug for Persistent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Persistent")
            .field("alive", &self.token.alive.get())
            .finish_non_exhaustive()
    }
}
