//! The module `kvik:process` of kvik: the arguments and the exit of the process, child programs, and its native module
//! `kvik:internal/process/native`. A host adds them to a runtime with [`install`], then gives the arguments with
//! [`set_args`]. [`programs`] starts and stops the programs, also for the natives of a host.

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod process;
pub mod programs;

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::Rc;

use kvik_core::{Error, Extension, Runtime};

/// The name of the native module of `kvik:process`.
pub const NATIVE: &str = "kvik:internal/process/native";

/// The modules of `kvik:process`. They build on the web globals.
const EXTENSION: Extension = Extension {
    name: "process",
    dependencies: &["web"],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[process::add, process::add_own],
    globals: None,
};

/// Add `kvik:process` to `runtime`, before the first import of it.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
///
/// # Panics
///
/// Panics when `runtime` has the extension already, or lacks the web globals of `kvik_web`.
pub async fn install(runtime: &Runtime) -> Result<(), Error> {
    runtime.set_app_data(Rc::new(Host::default()));
    runtime.install(&EXTENSION).await
}

/// Give `args` to the script as `args` of `kvik:process`, as `Deno.args`: the arguments after the script. The default
/// is no arguments. Call it before the first import of `kvik:process`, which reads them once.
///
/// # Panics
///
/// Panics when `runtime` lacks `kvik:process`: call [`install`] first.
pub fn set_args(runtime: &Runtime, args: Vec<String>) {
    *host(runtime).args.borrow_mut() = args.into();
}

/// Let `exit` of `kvik:process` call `exit` with the exit code. The function ends the process, after the cleanup of the
/// host, such as a restore of the terminal. When it returns, `exit` throws. The default writes the buffered output, and
/// ends the process.
///
/// # Panics
///
/// Panics when `runtime` lacks `kvik:process`: call [`install`] first.
pub fn set_exit_function(runtime: &Runtime, exit: impl Fn(i32) + 'static) {
    *host(runtime).exit.borrow_mut() = Rc::new(exit);
}

/// The `exitCode` of `kvik:process`, as `Deno.exitCode`: the exit code at the normal end of the program. It is 0 until
/// the script sets it.
///
/// # Panics
///
/// Panics when `runtime` lacks `kvik:process`: call [`install`] first.
pub fn exit_code(runtime: &Runtime) -> i32 {
    host(runtime).exit_code.get()
}

/// The part of `kvik:process` that the host gives and reads.
struct Host {
    args: RefCell<Rc<[String]>>,
    exit_code: Cell<i32>,
    exit: RefCell<Rc<dyn Fn(i32)>>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            args: RefCell::default(),
            exit_code: Cell::new(0),
            exit: RefCell::new(Rc::new(|code| {
                // The process ends with no unwind, so nothing else writes the buffers.
                _ = std::io::stdout().flush();
                _ = std::io::stderr().flush();
                std::process::exit(code);
            })),
        }
    }
}

#[expect(clippy::panic, reason = "a call before the install is a fault of the host")]
fn host(runtime: &Runtime) -> Rc<Host> {
    runtime
        .app_data::<Rc<Host>>()
        .unwrap_or_else(|| panic!("the runtime lacks kvik:process: install it first"))
}
