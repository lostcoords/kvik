//! The JavaScript engine and the local task that turns its event loop.
//!
//! The engine keeps the queues of the loop of Node and runs one turn at a time without blocking. The drive task turns
//! it, and between turns waits for the next timer, for the waker of the posts of other threads and of the local
//! futures of the natives, or for work of the host. The host enters the engine only between turns, with
//! [`Runtime::with`]: its call is one macrotask, and the checkpoint runs at its end.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

use kvik_engine::{Ctx, Engine, Function, Object, Thrown, Turn, Value};
use tokio::sync::{Notify, oneshot};

use crate::error::{Error, Level, Reporter, ScriptError, caught, error_of};
use crate::extension::Extension;
use crate::loader::{ModuleLoader, Modules};
use crate::native::{self, Stopping};
use crate::strip::Cache;
use crate::timers;

/// The stack that the engine gives the JavaScript. A deep recursion throws a catchable `RangeError`.
const STACK: usize = 8 << 20;

/// The room above [`STACK`] for the Rust frames. The engine checks only its own frames.
const THREAD_HEADROOM: usize = 2 << 20;

/// The stack of a thread that runs an engine: the stack of the engine and the room for the Rust frames.
pub const THREAD_STACK: usize = STACK + THREAD_HEADROOM;

/// A native group: it puts its functions on the export object of the native module, and reads its state from the app
/// data.
pub type NativeGroup = for<'js> fn(Ctx<'js>, &Object<'js>) -> Result<(), Thrown>;

/// The settings of a runtime that exist before its engine starts. Each one has a default.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The folder that keeps the JavaScript of each TypeScript file. The runtime makes it when it is missing. The
    /// default is `kvik/js` in `$XDG_CACHE_HOME`, else in `~/.cache`.
    pub cache: Option<PathBuf>,
    /// Let every module import the `<prefix>:internal/` modules. Only a test runner of the host sets it; a
    /// user module can never import them.
    pub internal_imports: bool,
    /// A compiled program: the loader takes each file module from it, and reads no module file.
    pub program: Option<crate::Program>,
}

/// The cache folder of the default [`Options`].
fn default_cache() -> PathBuf {
    let home_cache = || std::env::home_dir().map(|home| home.join(".cache"));
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(home_cache)
        .unwrap_or_else(std::env::temp_dir)
        .join("kvik")
        .join("js")
}

/// The engine of a runtime, and what its drive task and its host share.
struct Core {
    engine: Engine,
    /// Wakes the drive task: a post of another thread, a hold that ends, or work of the host.
    wake: Arc<Notify>,
    /// The work of [`Handle::defer`] that has not run yet.
    deferred: RefCell<Vec<Deferred>>,
    /// The last turn left nothing to do.
    idle: Cell<bool>,
    /// The drive task has ended.
    ended: Cell<bool>,
    /// Each turn wakes the waits of [`Runtime::wait_for_idle`].
    turned: Notify,
    /// The built-in modules, which the loader reads and an install adds to.
    modules: Rc<RefCell<Modules>>,
}

/// Work that runs on the engine with the context.
type Deferred = Box<dyn for<'js> FnOnce(Ctx<'js>)>;

impl Core {
    /// Run `f` as a macrotask, and wake the drive task: `f` can add work to the loop.
    fn enter<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        let ctx = self.engine.ctx();
        let mut result = None;
        ctx.macrotask(|| {
            result = Some(f(ctx));
            Ok(())
        });
        self.idle.set(false);
        self.wake.notify_one();
        result.unwrap_or(Err(Error::Stopped))
    }

    fn run_deferred(&self) {
        let deferred = self.deferred.take();
        if deferred.is_empty() {
            return;
        }
        let ctx = self.engine.ctx();
        for f in deferred {
            ctx.macrotask(|| {
                f(ctx);
                Ok(())
            });
        }
    }
}

/// A QuickJS runtime with a local drive task. A drop of the runtime asks the task to stop and does not wait.
/// [`Runtime::shutdown`] waits.
pub struct Runtime {
    access: Handle,
    reporter: Reporter,
    /// Its drop asks the drive task to stop. Handles can still exist.
    stop: oneshot::Sender<()>,
    /// Its drop stops each later stretch of JavaScript, and each future of a native.
    stopping: StopOnDrop,
    /// The engine stops each stretch of JavaScript after this time, also a busy loop.
    deadline: Rc<Cell<Option<Instant>>>,
    /// The names of the installed extensions, in their order.
    installed: RefCell<Vec<&'static str>>,
    task: tokio::task::JoinHandle<()>,
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime")
            .field("access", &self.access)
            .finish_non_exhaustive()
    }
}

/// The flag of the interrupt handler and the token of the futures of the natives. A drop sets both, and the engine
/// then stops each stretch of JavaScript.
#[derive(Debug)]
struct StopOnDrop {
    stopping: Rc<Cell<bool>>,
    token: tokio_util::sync::CancellationToken,
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.stopping.set(true);
        self.token.cancel();
    }
}

/// Weak access to the engine of a runtime, for code that can outlive the runtime: [`Handle::with`] runs code with the
/// context, and [`Handle::defer`] queues code from a place that cannot enter the engine, such as a drop.
#[derive(Clone)]
pub struct Handle {
    core: Weak<Core>,
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Handle")
            .field("alive", &(self.core.strong_count() > 0))
            .finish()
    }
}

impl Runtime {
    /// Start the engine with `options`, and its local drive task.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Script`] when the engine does not start, such as on a thread with a live engine.
    ///
    /// # Panics
    ///
    /// Panics outside a [`tokio::runtime::LocalRuntime`] or a [`tokio::task::LocalSet`].
    pub fn new(options: Options) -> Result<Self, Error> {
        let reporter = Reporter::new();
        let engine = Engine::new(STACK).map_err(|error| Error::Script(ScriptError::from_host(error.to_string())))?;
        let mut modules = Modules::new(crate::baked::MODULES);
        if let Some(program) = &options.program {
            modules.insert_program(program);
        }
        let modules = Rc::new(RefCell::new(modules));
        engine.set_loader(ModuleLoader {
            modules: Rc::clone(&modules),
            cache: Cache::new(options.cache.unwrap_or_else(default_cache)),
            internal_imports: options.internal_imports,
        });

        let stopping = Rc::new(Cell::new(false));
        let deadline = Rc::new(Cell::new(None));
        let (flag, until) = (Rc::clone(&stopping), Rc::clone(&deadline));
        engine.set_interrupt(move || flag.get() || until.get().is_some_and(|deadline| Instant::now() >= deadline));

        let fault = reporter.clone();
        engine.set_uncaught(move |ctx, error| {
            if let Error::Script(error) = error_of(ctx, &error) {
                fault.fault(error);
            }
        });
        let fault = reporter.clone();
        engine.set_unhandled(move |ctx, _promise, reason| {
            if let Error::Script(error) = error_of(ctx, reason) {
                fault.fault(error);
            }
            Ok(())
        });
        let wake = Arc::new(Notify::new());
        let waker = Arc::clone(&wake);
        engine.set_waker(move || waker.notify_one());

        let token = tokio_util::sync::CancellationToken::new();
        let ctx = engine.ctx();
        ctx.set_userdata(reporter.clone());
        ctx.set_userdata(Stopping(token.clone()));
        let started = timers::install(ctx)
            .and_then(|()| crate::error::install_report_error(ctx, reporter.clone()))
            .and_then(|()| native::install(ctx, native::GENERAL, native::GENERAL_GROUPS));
        caught(ctx, started)?;

        let core = Rc::new(Core {
            engine,
            wake,
            deferred: RefCell::new(Vec::new()),
            idle: Cell::new(false),
            ended: Cell::new(false),
            turned: Notify::new(),
            modules,
        });
        let (stop, stopped) = oneshot::channel();
        let access = Handle {
            core: Rc::downgrade(&core),
        };
        let task = tokio::task::spawn_local(drive(core, stopped));
        Ok(Self {
            access,
            reporter,
            stop,
            stopping: StopOnDrop { stopping, token },
            deadline,
            installed: RefCell::new(Vec::new()),
            task,
        })
    }

    /// Run `f` with the context of the engine as one macrotask, and return its answer: the jobs and the ticks that `f`
    /// started run before this returns.
    ///
    /// # Errors
    ///
    /// Returns the error of `f`, and [`Error::Stopped`] when the engine has ended.
    pub fn with<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        self.access.with(f)
    }

    /// Store `value` in the app data, which the host and the natives share: a native reads it with its type, with
    /// [`native::state`]. A later value of the same type replaces it.
    pub fn set_app_data<T: 'static>(&self, value: T) {
        if let Some(core) = self.access.core.upgrade() {
            core.engine.ctx().set_userdata(value);
        }
    }

    /// A copy of the app data of type `T`, or `None` when the runtime has none.
    pub fn app_data<T: Clone + 'static>(&self) -> Option<T> {
        let core = self.access.core.upgrade()?;
        core.engine.ctx().userdata::<T>().map(|data| T::clone(&data))
    }

    /// Send each entry of `console` to `console`, in place of a line on stdout (`log`, `info`, `debug`) or stderr
    /// (`warn`, `error`).
    pub fn set_console_function(&self, console: impl Fn(Level, String) + 'static) {
        self.reporter.set_console(Rc::new(console));
    }

    /// Send each fault to `fault`, in place of a line on stderr. A fault is a throw that belongs to no call, such as a
    /// throw in a timer callback or a promise rejection with no handler.
    pub fn set_fault_function(&self, fault: impl Fn(ScriptError) + 'static) {
        self.reporter.set_fault(Rc::new(fault));
    }

    /// Add the modules of `extension`, before the first import of one of them: its baked modules and its native
    /// module, and then the import of its globals module.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when a native group or the globals
    /// module fails.
    ///
    /// # Panics
    ///
    /// Panics when the runtime lacks a dependency of `extension`, and when a module of `extension` has the name of a
    /// module that the runtime has, as after a second install: each one is a fault of the host.
    pub async fn install(&self, extension: &Extension) -> Result<(), Error> {
        {
            let mut installed = self.installed.borrow_mut();
            for dependency in extension.dependencies {
                assert!(
                    installed.contains(dependency),
                    "the extension {} needs the extension {dependency}: install it first",
                    extension.name
                );
            }
            installed.push(extension.name);
        }
        let core = self.access.core.upgrade().ok_or(Error::Stopped)?;
        core.modules.borrow_mut().insert_baked(extension.modules);
        core.modules.borrow_mut().insert_native(extension.native);
        drop(core);
        let (native, groups) = (extension.native, extension.groups);
        self.with(|ctx| caught(ctx, native::install(ctx, native, groups)))?;
        if let Some(globals) = extension.globals {
            self.import(globals).await?;
        }
        Ok(())
    }

    /// Import the module `name`: a built-in module such as `node:fs`, or the absolute path of a file. Wait for its
    /// evaluation, top-level `await` included.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Script`] when a module of the import graph fails to resolve, to load, or to evaluate.
    /// Returns [`Error::Stopped`] when the task has ended or ends during the import.
    pub async fn import(&self, name: &str) -> Result<(), Error> {
        self.settle(|ctx| ctx.import(name)).await
    }

    /// Import the module `name` as [`Runtime::import`] does, as the main module of the program: its `import.meta.main`
    /// is `true`, as in Deno. Give one main module to a runtime.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Runtime::import`].
    pub async fn import_main(&self, name: &str) -> Result<(), Error> {
        self.settle(|ctx| ctx.import_main(name)).await
    }

    /// Wait until the promise that `start` gives settles.
    async fn settle(&self, start: impl FnOnce(Ctx<'_>) -> Result<Value<'_>, Thrown>) -> Result<(), Error> {
        let settled = self.with(|ctx| {
            let promise = caught(ctx, start(ctx))?;
            caught(ctx, on_settled(ctx, &promise))
        })?;
        settled.await.map_err(|_| Error::Stopped)?
    }

    /// Wait until the event loop is idle: no timer that is referenced, no native operation, no hold, and no queued
    /// work. A program of `kvik run` ends after this wait.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Stopped`] when the engine has ended.
    pub async fn wait_for_idle(&self) -> Result<(), Error> {
        let core = self.access.core.upgrade().ok_or(Error::Stopped)?;
        loop {
            let turned = core.turned.notified();
            if core.ended.get() {
                return Err(Error::Stopped);
            }
            if core.idle.get() && core.deferred.borrow().is_empty() {
                return Ok(());
            }
            turned.await;
        }
    }

    /// Stop each later stretch of JavaScript, and each future of a native. The task stays until
    /// [`Runtime::shutdown`].
    pub fn interrupt(&self) {
        self.stopping.stopping.set(true);
        self.stopping.token.cancel();
    }

    /// Stop each stretch of JavaScript after `deadline`, or never with `None`.
    pub fn set_deadline(&self, deadline: Option<Instant>) {
        self.deadline.set(deadline);
    }

    /// Weak access to the engine, for code that can outlive this runtime.
    pub fn handle(&self) -> Handle {
        self.access.clone()
    }

    /// Stop the JavaScript and wait for the end of the task.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Panicked`] when the task panicked, and [`Error::Stopped`] when the tokio runtime of the caller
    /// ends during the wait.
    pub async fn shutdown(self) -> Result<(), Error> {
        let Self {
            stop, stopping, task, ..
        } = self;
        drop(stopping);
        drop(stop);
        task.await.map_err(|error| {
            if !error.is_panic() {
                return Error::Stopped;
            }
            let panic = error.into_panic();
            let message = match panic.downcast::<String>() {
                Ok(text) => *text,
                Err(panic) => panic
                    .downcast_ref::<&str>()
                    .map_or_else(String::new, |text| (*text).to_owned()),
            };
            Error::Panicked(message)
        })
    }
}

/// A receiver of the settlement of `promise`: `Ok` when it fulfills, and the error of its reason when it rejects.
fn on_settled<'js>(ctx: Ctx<'js>, promise: &Value<'js>) -> Result<oneshot::Receiver<Result<(), Error>>, Thrown> {
    let (settle, settled) = oneshot::channel();
    let settle = Rc::new(Cell::new(Some(settle)));
    let rejected_settle = Rc::clone(&settle);
    let fulfilled = Function::new(ctx, "fulfilled", 1, move |ctx, _args| {
        if let Some(settle) = settle.take() {
            _ = settle.send(Ok(()));
        }
        Ok(ctx.undefined())
    })?;
    let rejected = Function::new(ctx, "rejected", 1, move |ctx, args| {
        if let Some(settle) = rejected_settle.take() {
            _ = settle.send(Err(error_of(ctx, &args.value(0))));
        }
        Ok(ctx.undefined())
    })?;
    let object = Object::from_value(promise.clone()).ok_or_else(|| ctx.throw_type_error("expected a promise"))?;
    let then: Function<'js> = object.get("then")?;
    then.call_with_this(promise, &[fulfilled.into_value(), rejected.into_value()])?;
    Ok(settled)
}

impl Handle {
    /// Run `f` with the context of the engine as one macrotask, as [`Runtime::with`] does.
    ///
    /// # Errors
    ///
    /// Returns the error of `f`, and [`Error::Stopped`] when the engine has ended.
    pub fn with<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        self.core.upgrade().ok_or(Error::Stopped)?.enter(f)
    }

    /// Run `f` on the engine as a macrotask before the next turn, with no wait. A drop, which cannot enter the engine,
    /// starts its cleanup this way. Nothing runs when the engine has ended.
    pub fn defer(&self, f: impl for<'js> FnOnce(Ctx<'js>) + 'static) {
        let Some(core) = self.core.upgrade() else {
            return;
        };
        core.deferred.borrow_mut().push(Box::new(f));
        core.wake.notify_one();
    }
}

/// Turn the loop of the engine until the runtime stops. Between turns, wait for the deadline of the next timer, for a
/// wake, or for the stop.
async fn drive(core: Rc<Core>, mut stopped: oneshot::Receiver<()>) {
    loop {
        core.run_deferred();
        let turn = core.engine.turn();
        core.idle.set(turn == Turn::Done);
        core.turned.notify_waiters();
        let deadline = match turn {
            Turn::Ready => {
                tokio::task::yield_now().await;
                continue;
            }
            Turn::Wait(deadline) => deadline,
            Turn::Done => None,
        };
        tokio::select! {
            _ = &mut stopped => break,
            () = core.wake.notified() => {}
            () = sleep_until(deadline) => {}
        }
    }
    core.ended.set(true);
    core.turned.notify_waiters();
}

/// Sleep until `deadline`, or for good without one.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}
