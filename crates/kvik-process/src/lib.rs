//! The process modules of kvik: `node:process` and the global `process`, `node:child_process`, `node:tty`, and their
//! native module `kvik:internal/process/native`. A host adds them to a runtime with [`install`], then gives the
//! arguments with [`set_args`].

mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod node;
mod process;
mod programs;
mod signals;
mod tty;

use std::cell::{Cell, OnceCell, RefCell};
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;

use kvik_core::native::Operations;
use kvik_core::{Error, Extension, Handle, Runtime};
pub use tty::restore_terminals;

/// The name of the native module of the process modules.
pub const NATIVE: &str = "kvik:internal/process/native";

/// The process modules. They build on the web globals and the modules of Node.
const EXTENSION: Extension = Extension {
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[process::add, process::add_own, node::add, tty::add],
    globals: Some("kvik:internal/process/globals"),
};

/// Add the process modules and the global `process` to `runtime`, before the first script.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    _ = host(runtime).handle.set(runtime.handle());
    tty::take_terminals();
    runtime.install(&EXTENSION).await?;
    runtime.with(|ctx| kvik_core::error::caught(ctx, node::set_fault_hook(ctx)))
}

/// Give `args` to the script as the rest of `process.argv`: the arguments after the script. The default is no
/// arguments. Call it before [`install`], which makes the global `process`.
pub fn set_args(runtime: &Runtime, args: Vec<String>) {
    *host(runtime).args.borrow_mut() = args.into();
}

/// Give `args`, the flags of `kvik` before the script such as `--jitless`, to the script as `process.execArgv`. The
/// default is none. Call it before [`install`], which makes the global `process`.
pub fn set_exec_args(runtime: &Runtime, args: Vec<String>) {
    *host(runtime).exec_args.borrow_mut() = args.into();
}

/// Give `path`, the absolute path of the main module, to the script as the second item of `process.argv`, after the
/// path of the executable. Call it before [`install`], which makes the global `process`.
pub fn set_main(runtime: &Runtime, path: &str) {
    *host(runtime).main.borrow_mut() = Some(path.to_owned());
}

/// Emit `beforeExit` on `process` with the exit code, as Node does when the event loop has nothing left, and give
/// whether a listener made the loop alive again: the host then waits for the loop and calls it again. Without
/// `node:process`, it does nothing. A throw of a listener is an uncaught exception, as in Node.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended.
pub fn emit_before_exit(runtime: &Runtime) -> Result<bool, Error> {
    if !emit(runtime, "beforeExit", None)? {
        return Ok(false);
    }
    runtime.with(|ctx| Ok(ctx.loop_alive()))
}

/// Emit `exit` on `process` with the exit code, as Node does at the end of the program: `code`, such as code 13 of Node
/// for a top-level `await` that never settles, becomes the exit code first when it is 0, also when no script loaded
/// `node:process`. A throw of a listener is an uncaught exception, as in Node.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended.
pub fn emit_exit(runtime: &Runtime, code: Option<i32>) -> Result<(), Error> {
    let exit_code = &host(runtime).exit_code;
    if let Some(code) = code
        && exit_code.get() == 0
    {
        exit_code.set(code);
    }
    emit(runtime, "exit", code).map(drop)
}

/// Call the exit hook of `node:process` with `event` and `code`, and give whether it ran.
fn emit(runtime: &Runtime, event: &str, code: Option<i32>) -> Result<bool, Error> {
    runtime.with(|ctx| {
        let Some(hook) = ctx.userdata::<node::ExitHook>() else {
            return Ok(false);
        };
        let function = kvik_core::engine::Function::from_value(hook.0.restore(ctx));
        let Some(function) = function else {
            return Ok(false);
        };
        let arguments = kvik_core::engine::IntoJs::into_js(event, ctx)
            .and_then(|event| Ok([event, kvik_core::engine::IntoJs::into_js(code, ctx)?]));
        let arguments = kvik_core::error::caught(ctx, arguments)?;
        if function.call(&arguments).is_err() {
            kvik_core::error::report_uncaught(ctx, ctx.catch());
        }
        Ok(true)
    })
}

/// Let `process.exit` call `exit` with the exit code. The function ends the process, after the cleanup of the
/// host, such as a restore of the terminal. When it returns, `exit` throws. The default writes the buffered output, and
/// ends the process.
///
/// # Panics
///
/// Panics when `runtime` lacks the process modules: call [`install`] first.
pub fn set_exit_function(runtime: &Runtime, exit: impl Fn(i32) + 'static) {
    *host(runtime).exit.borrow_mut() = Rc::new(exit);
}

/// A reader of the exit code of the normal end of the program, which `process.exitCode` sets. It
/// is 0 until the script sets it. An uncaught exception sets it as Node does, 1, or 7 when a listener of
/// `uncaughtException` throws, so a fault function of the host reads it too.
///
/// # Panics
///
/// Panics when `runtime` lacks the process modules: call [`install`] first.
pub fn exit_code(runtime: &Runtime) -> impl Fn() -> i32 + Clone + 'static {
    let code = Rc::clone(&host(runtime).exit_code);
    move || code.get()
}

/// The part of the process modules that the host gives and reads.
struct Host {
    args: RefCell<Rc<[String]>>,
    /// The flags of `kvik` before the script, `process.execArgv`.
    exec_args: RefCell<Rc<[String]>>,
    /// The path of the main module, the second item of `process.argv`.
    main: RefCell<Option<String>>,
    exit_code: Rc<Cell<i32>>,
    exit: RefCell<Rc<dyn Fn(i32)>>,
    /// The runtime, which a watch of a signal calls.
    handle: OnceCell<Handle>,
    /// The signals watched by this runtime, with their subscriptions. Dropping one unsubscribes it.
    signals: RefCell<Vec<(i32, String, signals::Subscription)>>,
    /// The channel into the local signal dispatch task of this runtime.
    signal_tx: OnceCell<tokio::sync::mpsc::UnboundedSender<i32>>,
    /// The cancellable native reader of fd 0 (`process.stdin`).
    stdin: RefCell<StdinState>,
}

/// Native state for `process.stdin` reads on fd 0.
#[derive(Default)]
pub(crate) struct StdinState {
    /// Read end of the cancel pipe shared with in-flight `poll(2)` reads.
    pub(crate) cancel_rx: Option<Arc<std::io::PipeReader>>,
    /// Write end of the cancel pipe; dropping it wakes `poll(2)` with `POLLHUP`.
    pub(crate) cancel_tx: Rc<RefCell<Option<std::io::PipeWriter>>>,
    /// Whether a blocking read is currently active for the current cancel pipe.
    pub(crate) in_flight: Rc<Cell<bool>>,
    /// Whether `processStdinClose` closed stdin for this runtime.
    pub(crate) closed: bool,
    /// In-flight reads, aborted on close or host drop.
    pub(crate) operations: Operations,
}

impl Drop for StdinState {
    fn drop(&mut self) {
        self.cancel_tx.borrow_mut().take();
        self.cancel_rx.take();
        self.operations.close();
    }
}

impl Default for Host {
    fn default() -> Self {
        Self {
            args: RefCell::default(),
            exec_args: RefCell::default(),
            main: RefCell::default(),
            exit_code: Rc::new(Cell::new(0)),
            exit: RefCell::new(Rc::new(|code| {
                _ = std::io::stdout().flush();
                _ = std::io::stderr().flush();
                std::process::exit(code);
            })),
            handle: OnceCell::new(),
            signals: RefCell::default(),
            signal_tx: OnceCell::new(),
            stdin: RefCell::default(),
        }
    }
}

/// The part of the process modules of `runtime`, which the first call makes.
fn host(runtime: &Runtime) -> Rc<Host> {
    runtime.app_data::<Rc<Host>>().unwrap_or_else(|| {
        let host = Rc::new(Host::default());
        runtime.set_app_data(Rc::clone(&host));
        host
    })
}
