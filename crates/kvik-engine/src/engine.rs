//! The engine: one QuickJS runtime with one context, and the state that the runtime keeps for kvik.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::ctx::Ctx;
use crate::event_loop::EventLoop;
use crate::hooks::{InterruptFn, track_rejection};
use crate::module::Loader;

/// Why an engine did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineError {
    /// QuickJS could not allocate the runtime or the context.
    OutOfMemory,
    /// Another engine is alive on this thread.
    ThreadTaken,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfMemory => "the JavaScript engine could not start: out of memory",
            Self::ThreadTaken => "the JavaScript engine could not start: another engine is alive on this thread",
        })
    }
}

thread_local! {
    /// Whether an engine is alive on this thread. The lifetime `'js` keeps a value inside the borrow of its engine,
    /// but cannot tell two engines apart: one engine for each thread keeps their values apart.
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

impl std::error::Error for EngineError {}

/// The state that the runtime keeps for kvik, in the opaque pointer of the runtime. It drops after the runtime has
/// freed its objects, so a finalizer can still read it.
#[derive(Default)]
pub(crate) struct Shared {
    /// Whether the runtime is alive: a [`Persistent`](crate::Persistent) that outlives the engine frees nothing.
    pub(crate) alive: Rc<Cell<bool>>,
    /// The loader of modules.
    pub(crate) loader: RefCell<Option<Rc<dyn Loader>>>,
    /// The name of the main module: its `import.meta.main` is `true`.
    pub(crate) main: RefCell<Option<String>>,
    /// The interrupt handler.
    pub(crate) interrupt: RefCell<Option<Rc<InterruptFn>>>,
    /// The data of the host, by its type.
    pub(crate) userdata: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    /// The class id of each Rust type that has a class in the runtime.
    pub(crate) classes: RefCell<HashMap<TypeId, u32>>,
    /// The queues and the hooks of the event loop.
    pub(crate) event_loop: EventLoop,
}

/// One QuickJS runtime with one context. It is neither `Send` nor `Sync`: the engine runs on the thread that made it,
/// and it is the only engine of that thread while it lives.
pub struct Engine {
    runtime: NonNull<qjs::JSRuntime>,
    context: NonNull<qjs::JSContext>,
    _thread: PhantomData<*mut ()>,
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl Engine {
    /// Start a runtime with one context that has every standard global, and a stack limit of `stack` bytes for the
    /// JavaScript. A deep recursion past the limit throws a `RangeError`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError::ThreadTaken`] when another engine is alive on this thread, and
    /// [`EngineError::OutOfMemory`] when QuickJS cannot allocate the runtime or the context.
    pub fn new(stack: usize) -> Result<Self, EngineError> {
        if TAKEN.replace(true) {
            return Err(EngineError::ThreadTaken);
        }
        // SAFETY: the flag says that no other engine is alive on this thread.
        let made = unsafe { Self::start(stack) };
        if made.is_err() {
            TAKEN.set(false);
        }
        made
    }

    /// Make the runtime and the context.
    ///
    /// # Safety
    ///
    /// No other engine is alive on this thread.
    unsafe fn start(stack: usize) -> Result<Self, EngineError> {
        // SAFETY: each call gets the runtime that the first call made, on this thread.
        unsafe {
            let runtime = NonNull::new(qjs::JS_NewRuntime()).ok_or(EngineError::OutOfMemory)?;
            let shared = Box::into_raw(Box::new(Shared {
                alive: Rc::new(Cell::new(true)),
                ..Shared::default()
            }));
            qjs::JS_SetRuntimeOpaque(runtime.as_ptr(), shared.cast());
            qjs::JS_SetMaxStackSize(runtime.as_ptr(), stack);
            qjs::JS_SetHostPromiseRejectionTracker(runtime.as_ptr(), Some(track_rejection), std::ptr::null_mut());
            let Some(context) = NonNull::new(qjs::JS_NewContext(runtime.as_ptr())) else {
                qjs::JS_FreeRuntime(runtime.as_ptr());
                drop(Box::from_raw(shared));
                return Err(EngineError::OutOfMemory);
            };
            Ok(Self {
                runtime,
                context,
                _thread: PhantomData,
            })
        }
    }

    /// The handle of the context, for as long as the engine is borrowed.
    pub fn ctx(&self) -> Ctx<'_> {
        // SAFETY: the context lives until the engine drops, which the borrow of `self` prevents.
        unsafe { Ctx::from_raw(self.context) }
    }

    /// The raw runtime.
    pub(crate) fn runtime_ptr(&self) -> *mut qjs::JSRuntime {
        self.runtime.as_ptr()
    }

    /// Run the garbage collector, which frees the cycles that no value holds.
    pub fn run_gc(&self) {
        // SAFETY: the runtime is alive.
        unsafe { qjs::JS_RunGC(self.runtime.as_ptr()) }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: no value outlives the borrow of the engine, so the context and the runtime hold only their own
        // references. The event loop, the loader, and the interrupt handler drop what they keep first, while the runtime is
        // alive. The finalizers run
        // inside `JS_FreeRuntime` and read the shared state, which drops after it.
        unsafe {
            let shared = qjs::JS_GetRuntimeOpaque(self.runtime.as_ptr()).cast::<Shared>();
            (*shared).event_loop.clear();
            drop((*shared).userdata.take());
            drop((*shared).loader.take());
            drop((*shared).interrupt.take());
            qjs::JS_FreeContext(self.context.as_ptr());
            qjs::JS_FreeRuntime(self.runtime.as_ptr());
            (*shared).alive.set(false);
            drop(Box::from_raw(shared));
        }
        TAKEN.set(false);
    }
}

impl<'js> Ctx<'js> {
    /// The handle of the context that QuickJS gives to a callback.
    ///
    /// # Safety
    ///
    /// `raw` is the live context of an engine.
    pub(crate) unsafe fn from_callback(raw: *mut qjs::JSContext) -> Self {
        // SAFETY: QuickJS gives a context that is not null.
        unsafe { Self::from_raw(NonNull::new_unchecked(raw)) }
    }

    /// The shared state of the runtime.
    pub(crate) fn shared(self) -> &'js Shared {
        // SAFETY: the context is live for `'js`, and the state drops after the runtime.
        unsafe { shared(self.as_ptr()) }
    }
}

/// The shared state of the runtime of `context`.
///
/// # Safety
///
/// `context` is a live context of an [`Engine`].
pub(crate) unsafe fn shared<'a>(context: *mut qjs::JSContext) -> &'a Shared {
    // SAFETY: the engine sets the opaque pointer before it makes the context, and frees it after the runtime.
    unsafe { &*qjs::JS_GetRuntimeOpaque(qjs::JS_GetRuntime(context)).cast::<Shared>() }
}
