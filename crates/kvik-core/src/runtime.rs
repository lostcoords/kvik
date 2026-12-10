//! The JavaScript engine and the local task that turns its event loop.
//!
//! The engine keeps the queues of the loop of Node and runs one turn at a time without blocking. The drive task turns
//! it, hands the blocking work of the turn to the runners of the natives, and between turns waits for the next timer,
//! for the waker of the completions of the natives, or for work of the host. The host enters the engine only between
//! turns, with [`Runtime::with`]: its call is one macrotask, and the checkpoint runs at its end. The runtime owns the
//! engine: its drop frees the engine at once, and ends the task.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

use kvik_engine::{Ctx, Engine, FromJs, Function, Object, Persistent, Promise, Thrown, Turn, Value};
use tokio::sync::{Notify, oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Level, Origin, Reporter, ScriptError, caught, error_of, fault, offer, report};
use crate::extension::Extension;
use crate::loader::{ModuleLoader, Modules};
use crate::native::{Stopping, Workers};
use crate::resolve::Resolvers;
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

/// The cache folder of kvik: `kvik` in `$XDG_CACHE_HOME` when it is absolute, else in `~/.cache`, else none.
pub fn cache_folder() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))
        .map(|folder| folder.join("kvik"))
}

/// The cache folder of the default [`Options`]: `js` in [`cache_folder`], else in the temporary folder.
fn default_cache() -> PathBuf {
    cache_folder()
        .unwrap_or_else(|| std::env::temp_dir().join("kvik"))
        .join("js")
}

/// Whether the event loop has work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Work waits, or the host entered the engine since the last turn.
    Running,
    /// The last turn left nothing that keeps the loop alive.
    Idle,
}

/// The engine of a runtime, and what its drive task and its host share.
struct Core {
    engine: Engine,
    /// Wakes the drive task: a completion, a hold that ends, or work of the host.
    wake: Arc<Notify>,
    phase: watch::Sender<Phase>,
    /// The built-in modules, which the loader reads and an install adds to.
    modules: Rc<RefCell<Modules>>,
}

impl Core {
    /// Run `f` as a macrotask, and wake the drive task: `f` can add work to the loop.
    fn enter<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        let ctx = self.engine.ctx();
        let result = ctx.macrotask(|| f(ctx));
        self.phase.send_replace(Phase::Running);
        self.wake.notify_one();
        result
    }
}

/// A QuickJS runtime with a local drive task. It owns the engine: a drop of the runtime frees it, stops the futures of
/// its natives, and ends the task.
pub struct Runtime {
    core: Rc<Core>,
    reporter: Reporter,
    /// Stops each stretch of JavaScript, each future of a native, and the drive task.
    stop: CancellationToken,
    /// The engine stops each stretch of JavaScript after this time, also a busy loop.
    deadline: Rc<Cell<Option<Instant>>>,
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime").finish_non_exhaustive()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// Weak access to the engine of a runtime, for code that can outlive the runtime, such as a frame loop:
/// [`Handle::with`] runs code with the context.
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
    /// Returns [`Error::Script`] when the globals of the engine do not start.
    ///
    /// # Panics
    ///
    /// Panics outside a [`tokio::runtime::LocalRuntime`] or a [`tokio::task::LocalSet`], and on a thread with a live
    /// runtime.
    pub fn new(options: Options) -> Result<Self, Error> {
        let reporter = Reporter::new();
        let engine = Engine::new(STACK);
        let resolvers = Rc::new(
            options
                .program
                .as_ref()
                .map_or_else(Resolvers::new, crate::Program::resolvers),
        );
        let mut modules = Modules::new(crate::baked::MODULES);
        if let Some(program) = options.program {
            modules.insert_program(program);
        }
        let modules = Rc::new(RefCell::new(modules));
        engine.set_loader(ModuleLoader {
            modules: Rc::clone(&modules),
            resolvers: Rc::clone(&resolvers),
            cache: Cache::new(options.cache.unwrap_or_else(default_cache)),
            internal_imports: options.internal_imports,
        });

        let stop = CancellationToken::new();
        let deadline = Rc::new(Cell::new(None));
        let (stopped, until) = (stop.clone(), Rc::clone(&deadline));
        engine.set_interrupt(move || {
            stopped.is_cancelled() || until.get().is_some_and(|deadline| Instant::now() >= deadline)
        });

        engine.set_uncaught(|ctx, error| report(ctx, error, Origin::Exception, None));
        engine.set_unhandled(|ctx, promise, reason| {
            report(ctx, reason.clone(), Origin::Rejection, Some(promise));
            Ok(())
        });
        let wake = Arc::new(Notify::new());
        let waker = Arc::clone(&wake);
        engine.set_waker(move || waker.notify_one());
        engine.set_clock(|| tokio::time::Instant::now().into_std());

        let ctx = engine.ctx();
        ctx.set_userdata(reporter.clone());
        ctx.set_userdata(Stopping(stop.clone()));
        ctx.set_userdata(Workers::default());
        ctx.set_userdata(resolvers);
        ctx.set_userdata(Rc::clone(&modules));
        let started = timers::install(ctx)
            .and_then(|()| crate::error::install_report_error(ctx))
            .and_then(|()| crate::error::install_stack_header(ctx));
        caught(ctx, started)?;

        let core = Rc::new(Core {
            engine,
            wake,
            phase: watch::Sender::new(Phase::Running),
            modules,
        });
        tokio::task::spawn_local(drive(Rc::downgrade(&core), stop.clone()));
        Ok(Self {
            core,
            reporter,
            stop,
            deadline,
        })
    }

    /// Run `f` with the context of the engine as one macrotask, and return its answer: the jobs and the ticks that `f`
    /// started run before this returns.
    ///
    /// # Errors
    ///
    /// Returns the error of `f`.
    pub fn with<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        self.core.enter(f)
    }

    /// Store `value` in the app data, which the host and the natives share: a native reads it with its type, with
    /// [`crate::native::state`]. A later value of the same type replaces it.
    pub fn set_app_data<T: 'static>(&self, value: T) {
        self.core.engine.ctx().set_userdata(value);
    }

    /// A copy of the app data of type `T`, or `None` when the runtime has none.
    pub fn app_data<T: Clone + 'static>(&self) -> Option<T> {
        self.core.engine.ctx().userdata::<T>().map(|data| T::clone(&data))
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
    /// Returns [`Error::Script`] when the globals module fails.
    ///
    /// # Panics
    ///
    /// Panics when a module of `extension` has the name of a module that the runtime has, as after a second install: a
    /// fault of the host.
    pub async fn install(&self, extension: &Extension) -> Result<(), Error> {
        {
            let mut modules = self.core.modules.borrow_mut();
            modules.insert_baked(extension.modules);
            modules.insert_native(extension.native, extension.groups);
        }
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
    /// Returns [`Error::Script`] when a module of the import graph fails to resolve, to load, or to evaluate, and
    /// [`Error::Unsettled`] when its top-level `await` never settles.
    pub async fn import(&self, name: &str) -> Result<(), Error> {
        self.settle(|ctx| ctx.import(name), |_ctx, _namespace| Ok(())).await
    }

    /// Import the module `name` as [`Runtime::import`] does, as the main module of the program: its `import.meta.main`
    /// is `true`, as in Node. The top level of an ES module runs in a job, as in Node, so its promises run before its
    /// ticks; a CommonJS file runs in the call, so its ticks run first. Give one
    /// main module to a runtime. Its failure goes to the [`FaultHook`](crate::error::FaultHook) first, as the
    /// rejection of the main module of Node goes to `uncaughtException`; a failure that the hook handles is no error.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Runtime::import`].
    pub async fn import_main(&self, name: &str) -> Result<(), Error> {
        let main = self.main(name, false)?;
        tokio::select! {
            biased;
            result = main => result,
            () = self.wait_for_idle() => Err(Error::Unsettled),
        }
    }

    /// Start the main module `name` as a program does, and give the future of its end. A failure that the
    /// [`FaultHook`](crate::error::FaultHook) does not handle goes to the fault function at once, as a fault of Node
    /// ends the process before more JavaScript runs, and the future then ends with `Ok`. The future waits as long as
    /// the module does, also while the loop is idle: a host such as `kvik <file>` waits for the idle loop beside it, and
    /// emits `beforeExit`, which can settle a top-level `await`.
    ///
    /// # Errors
    ///
    /// Returns the throw of the start, and [`Error::Stopped`] when the runtime has ended. The future gives
    /// [`Error::Unsettled`] when the engine frees the promise of the module.
    pub fn start_main(&self, name: &str) -> Result<impl Future<Output = Result<(), Error>> + 'static, Error> {
        self.main(name, true)
    }

    /// Start the main module `name`, and give the future of its end: a failure that the hook does not handle goes to
    /// the fault function when `faults`, else to the future.
    fn main(&self, name: &str, faults: bool) -> Result<impl Future<Output = Result<(), Error>> + 'static, Error> {
        let name = name.to_owned();
        let main_name = name.clone();
        self.start(
            move |ctx| {
                let (promise, resolve, reject) = Promise::new(ctx)?;
                let (resolve, reject) = (Persistent::save(&resolve), Persistent::save(&reject));
                let start = Function::new(ctx, "runMain", 0, move |ctx, _args| {
                    let failed = Function::new(ctx, "failed", 1, move |ctx, args| {
                        match offer(ctx, args.value(0), Origin::Rejection, None) {
                            None => Ok(ctx.undefined()),
                            Some(error) if faults => {
                                fault(ctx, &error);
                                Ok(ctx.undefined())
                            }
                            Some(error) => Err(ctx.throw(error)),
                        }
                    })?;
                    let ended = match ctx.import_main(&name) {
                        Ok(evaluation) => {
                            let then: Function<'_> = Object::from_js(&evaluation)?.get("then")?;
                            then.call_with_this(&evaluation, &[ctx.undefined(), failed.into_value()])
                        }
                        Err(Thrown { .. }) => failed.call(&[ctx.catch()]),
                    };
                    let (settle, value) = match ended {
                        Ok(value) => (resolve.restore(ctx), value),
                        Err(Thrown { .. }) => (reject.restore(ctx), ctx.catch()),
                    };
                    Function::from_js(&settle)?.call(&[value])
                })?;
                if crate::loader::is_commonjs_main(ctx, &main_name) {
                    start.call(&[])?;
                } else {
                    ctx.enqueue_job(&start)?;
                }
                Ok(promise.into_value())
            },
            |_ctx, _namespace| Ok(()),
        )
    }

    /// Wait for the promise that `start` gives, and give `fulfilled` of its value. A rejection gives the error of its
    /// reason. A promise that the collector frees while it waits never settles: its reactions drop.
    ///
    /// # Errors
    ///
    /// Returns the throw of `start` or of `fulfilled`, and the reason of a rejection, as [`Error::Script`];
    /// [`Error::Unsettled`] when the event loop has nothing left to do and the promise still waits; and
    /// [`Error::Stopped`] when an interrupt stops the JavaScript.
    pub async fn settle<T: 'static>(
        &self,
        start: impl FnOnce(Ctx<'_>) -> Result<Value<'_>, Thrown>,
        fulfilled: impl for<'v> FnOnce(Ctx<'v>, Value<'v>) -> Result<T, Error> + 'static,
    ) -> Result<T, Error> {
        let settled = self.start(start, fulfilled)?;
        tokio::select! {
            biased;
            result = settled => result,
            () = self.wait_for_idle() => Err(Error::Unsettled),
        }
    }

    /// Run `start`, and give the future of `fulfilled` of the value of its promise, as [`Runtime::settle`] says, with
    /// no end at an idle loop.
    fn start<T: 'static>(
        &self,
        start: impl FnOnce(Ctx<'_>) -> Result<Value<'_>, Thrown>,
        fulfilled: impl for<'v> FnOnce(Ctx<'v>, Value<'v>) -> Result<T, Error> + 'static,
    ) -> Result<impl Future<Output = Result<T, Error>> + 'static, Error> {
        let settled = self.with(|ctx| {
            let promise = caught(ctx, start(ctx))?;
            caught(ctx, on_settled(ctx, &promise, fulfilled))
        })?;
        Ok(async move { settled.await.unwrap_or(Err(Error::Unsettled)) })
    }

    /// Wait until the event loop is idle: no timer, no native operation, no hold, and no queued work. A program of
    /// `kvik <file>` ends after this wait.
    pub async fn wait_for_idle(&self) {
        let mut phase = self.core.phase.subscribe();
        _ = phase.wait_for(|phase| *phase == Phase::Idle).await;
    }

    /// Stop each stretch of JavaScript after `deadline`, or never with `None`.
    pub fn set_deadline(&self, deadline: Option<Instant>) {
        self.deadline.set(deadline);
    }

    /// Weak access to the engine, for code that can outlive this runtime.
    pub fn handle(&self) -> Handle {
        Handle {
            core: Rc::downgrade(&self.core),
        }
    }
}

/// A receiver of the settlement of `promise`: `fulfilled` of its value, or the error of its reason.
fn on_settled<'js, T: 'static>(
    ctx: Ctx<'js>,
    promise: &Value<'js>,
    fulfilled: impl for<'v> FnOnce(Ctx<'v>, Value<'v>) -> Result<T, Error> + 'static,
) -> Result<oneshot::Receiver<Result<T, Error>>, Thrown> {
    let promise = Promise::from_value(promise.clone()).ok_or_else(|| ctx.throw_type_error("expected a promise"))?;
    let (settle, settled) = oneshot::channel();
    let settle = Rc::new(Cell::new(Some((settle, fulfilled))));
    let rejected_settle = Rc::clone(&settle);
    let on_fulfilled = Function::new(ctx, "fulfilled", 1, move |ctx, args| {
        if let Some((settle, fulfilled)) = settle.take() {
            _ = settle.send(fulfilled(ctx, args.value(0)));
        }
        Ok(ctx.undefined())
    })?;
    let on_rejected = Function::new(ctx, "rejected", 1, move |ctx, args| {
        if let Some((settle, _)) = rejected_settle.take() {
            _ = settle.send(Err(error_of(ctx, &args.value(0))));
        }
        Ok(ctx.undefined())
    })?;
    promise.then(&on_fulfilled, &on_rejected)?;
    Ok(settled)
}

impl Handle {
    /// Run `f` with the context of the engine as one macrotask, as [`Runtime::with`] does.
    ///
    /// # Errors
    ///
    /// Returns the error of `f`, and [`Error::Stopped`] when the runtime has ended.
    pub fn with<R>(&self, f: impl FnOnce(Ctx<'_>) -> Result<R, Error>) -> Result<R, Error> {
        self.core.upgrade().ok_or(Error::Stopped)?.enter(f)
    }
}

/// Turn the loop of the engine until the runtime drops. Between turns, wait for the deadline of the next timer, for a
/// wake, or for the stop; the task keeps the engine only during a turn.
async fn drive(core: Weak<Core>, stop: CancellationToken) {
    loop {
        let Some(strong) = core.upgrade() else {
            return;
        };
        let turn = strong.engine.turn();
        if let Some(workers) = strong.engine.ctx().userdata::<Workers>() {
            workers.end_turn();
        }
        strong.phase.send_replace(if turn == Turn::Done {
            Phase::Idle
        } else {
            Phase::Running
        });
        let wake = Arc::clone(&strong.wake);
        drop(strong);
        let deadline = match turn {
            Turn::Ready => {
                tokio::task::yield_now().await;
                continue;
            }
            Turn::Wait(deadline) => deadline,
            Turn::Done => None,
        };
        tokio::select! {
            () = stop.cancelled() => return,
            () = wake.notified() => {}
            () = sleep_until(deadline) => {}
        }
    }
}

/// Sleep until `deadline`, or for good without one.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}
