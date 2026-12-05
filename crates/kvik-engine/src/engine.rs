//! The engine: one QuickJS runtime with one context, and the state that the runtime keeps for kvik.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::rc::Rc;

use kvik_engine_sys as qjs;

use crate::class::CLOSURE_CLASS;
use crate::ctx::Ctx;
use crate::event_loop::EventLoop;
use crate::function;
use crate::hooks::{InterruptFn, PromiseHookFn, RejectionTrackerFn, track_rejection};
use crate::module::Loader;

/// The engine did not start: QuickJS could not allocate its runtime or its context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineError;

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the JavaScript engine could not start")
    }
}

impl std::error::Error for EngineError {}

/// The state that the runtime keeps for kvik, in the opaque pointer of the runtime.
///
/// A callback lives here as a `'static` box, and drops after the runtime has freed its objects: a finalizer can still
/// read the state while it runs.
#[derive(Default)]
pub(crate) struct Shared {
    /// The class of [`CLOSURE_CLASS`].
    pub(crate) closure_class: u32,
    /// The loader of modules, which the runtime calls to resolve and to load.
    pub(crate) loader: RefCell<Option<Rc<dyn Loader>>>,
    /// The name of the main module: its `import.meta.main` is `true`.
    pub(crate) main: RefCell<Option<String>>,
    /// The next resolve of a name from no module is the main module.
    pub(crate) main_requested: Cell<bool>,
    /// The interrupt handler.
    pub(crate) interrupt: RefCell<Option<Rc<InterruptFn>>>,
    /// The tracker of promise rejections.
    pub(crate) rejection_tracker: RefCell<Option<Rc<RejectionTrackerFn>>>,
    /// The hook of promises.
    pub(crate) promise_hook: RefCell<Option<Rc<PromiseHookFn>>>,
    /// The queues and the hooks of the event loop.
    pub(crate) event_loop: EventLoop,
}

/// One QuickJS runtime with one context. It is neither `Send` nor `Sync`: the engine runs on the thread that made it.
pub struct Engine {
    runtime: NonNull<qjs::JSRuntime>,
    context: NonNull<qjs::JSContext>,
    /// Keeps the engine on its thread.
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
    /// Returns [`EngineError`] when QuickJS cannot allocate the runtime or the context.
    ///
    /// # Panics
    ///
    /// Panics when a build of QuickJS has so many classes of its own that they reach the class of the native closures.
    pub fn new(stack: usize) -> Result<Self, EngineError> {
        // SAFETY: each call gets a pointer that the call before it made and checked, on this thread.
        unsafe {
            let runtime = NonNull::new(qjs::JS_NewRuntime()).ok_or(EngineError)?;
            let mut first_free = 0;
            assert!(
                qjs::JS_NewClassID(runtime.as_ptr(), &raw mut first_free) <= CLOSURE_CLASS,
                "QuickJS numbers its own classes up to the class of the native closures"
            );
            let closure_class = CLOSURE_CLASS;
            let definition = qjs::JSClassDef {
                class_name: c"NativeClosure".as_ptr(),
                finalizer: Some(function::finalize_closure),
                gc_mark: None,
                call: None,
                exotic: std::ptr::null_mut(),
            };
            if qjs::JS_NewClass(runtime.as_ptr(), closure_class, &raw const definition) != 0 {
                qjs::JS_FreeRuntime(runtime.as_ptr());
                return Err(EngineError);
            }
            let shared = Box::new(Shared {
                closure_class,
                ..Shared::default()
            });
            qjs::JS_SetRuntimeOpaque(runtime.as_ptr(), Box::into_raw(shared).cast());
            qjs::JS_SetMaxStackSize(runtime.as_ptr(), stack as u64);
            qjs::JS_SetHostPromiseRejectionTracker(runtime.as_ptr(), Some(track_rejection), std::ptr::null_mut());
            let Some(context) = NonNull::new(qjs::JS_NewContext(runtime.as_ptr())) else {
                drop(Box::from_raw(
                    qjs::JS_GetRuntimeOpaque(runtime.as_ptr()).cast::<Shared>(),
                ));
                qjs::JS_FreeRuntime(runtime.as_ptr());
                return Err(EngineError);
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
        // references. The event loop drops its persistents first, while the runtime is alive. The finalizers run
        // inside `JS_FreeRuntime` and read the shared state, which drops after it.
        unsafe {
            let shared = qjs::JS_GetRuntimeOpaque(self.runtime.as_ptr()).cast::<Shared>();
            (*shared).event_loop.clear();
            qjs::JS_FreeContext(self.context.as_ptr());
            qjs::JS_FreeRuntime(self.runtime.as_ptr());
            drop(Box::from_raw(shared));
        }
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
