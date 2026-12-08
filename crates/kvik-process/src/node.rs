//! The natives of the `process` of Node: the facts of the process, the environment, the working folder, signals to
//! other processes, the standard output and error, the terminal size, and the clocks.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::os::fd::AsRawFd as _;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Persistent, Promise, Thrown, Uint8Array, Value};
use kvik_core::error::FaultHook;
use kvik_core::native::{Operations, reject, state};
use kvik_core::os::SystemError;
use rustix::process::{Pid, Signal};

use crate::Host;
use crate::programs::signal_of;
use crate::signals;

/// The start of the clocks of `hrtime` and `uptime`.
static START: OnceLock<Instant> = OnceLock::new();

/// The function of `node:process` that emits `beforeExit` and `exit`, which the host calls at the end.
pub(crate) struct ExitHook(pub(crate) Persistent);

/// The function of `node:process` that emits a signal: it takes the name and the number.
struct SignalHook(Persistent);

/// The name of the platform as Node names it.
fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

/// The name of the architecture as Node names it.
fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        "x86" => "ia32",
        other => other,
    }
}

/// Send `signal` as `kill(2)` does: to the process `pid`, to the process group of the current process for 0, and to
/// the group `-pid` for a negative `pid`.
fn kill(pid: i32, signal: Signal) -> rustix::io::Result<()> {
    match pid {
        0 => rustix::process::kill_current_process_group(signal),
        pid if pid > 0 => rustix::process::kill_process(Pid::from_raw(pid).ok_or(rustix::io::Errno::SRCH)?, signal),
        pid => rustix::process::kill_process_group(group(pid)?, signal),
    }
}

/// Test whether a signal could reach `pid`, as [`kill`] chooses its target.
fn test_kill(pid: i32) -> rustix::io::Result<()> {
    match pid {
        0 => rustix::process::test_kill_current_process_group(),
        pid if pid > 0 => rustix::process::test_kill_process(Pid::from_raw(pid).ok_or(rustix::io::Errno::SRCH)?),
        pid => rustix::process::test_kill_process_group(group(pid)?),
    }
}

/// The code and the number of `errno` of `syscall`, from which JavaScript makes the error of Node.
fn failure<'js>(ctx: Ctx<'js>, errno: rustix::io::Errno, syscall: &'static str) -> Result<Value<'js>, Thrown> {
    let failure = SystemError::from_errno(errno, syscall);
    let record = Object::new(ctx)?;
    record.set("code", failure.code)?;
    record.set("errno", failure.errno)?;
    Ok(record.into_value())
}

/// Receive the signal `number`, named `name`, until [`unwatch_signal`] or the runtime ends: each delivery calls the
/// signal hook of `node:process`. The watch keeps no hold: a program with only a listener of a signal ends, as in Node.
fn watch_signal(ctx: Ctx<'_>, name: String, number: i32) -> rustix::io::Result<()> {
    let host = state::<Rc<Host>>(ctx).map_err(|_| rustix::io::Errno::INVAL)?;
    if host.signals.borrow().iter().any(|(signal, _, _)| *signal == number) {
        return Ok(());
    }
    let tx = if let Some(tx) = host.signal_tx.get() {
        tx.clone()
    } else {
        let tx = start_signal_dispatch(&host)?;
        _ = host.signal_tx.set(tx.clone());
        tx
    };
    let subscription = signals::subscribe(number, tx)?;
    host.signals.borrow_mut().push((number, name, subscription));
    Ok(())
}

/// Start the local dispatch task for `host`, returning its sender. The task holds a weak reference to `host` so it does
/// not keep `host` alive past the end of its runtime.
fn start_signal_dispatch(host: &Rc<Host>) -> rustix::io::Result<tokio::sync::mpsc::UnboundedSender<i32>> {
    let handle = host.handle.get().cloned().ok_or(rustix::io::Errno::INVAL)?;
    let weak = Rc::downgrade(host);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::task::spawn_local(async move {
        while let Some(number) = rx.recv().await {
            let Some(host) = weak.upgrade() else {
                return;
            };
            let name = host
                .signals
                .borrow()
                .iter()
                .find(|(signal, _, _)| *signal == number)
                .map(|(_, name, _)| name.clone());
            let Some(name) = name else {
                continue;
            };
            let delivered = handle.with(|ctx| {
                let Some(hook) = ctx.userdata::<SignalHook>() else {
                    return Ok(());
                };
                let Some(function) = Function::from_value(hook.0.restore(ctx)) else {
                    return Ok(());
                };
                let called = (name.as_str().into_js(ctx), number.into_js(ctx));
                let result = match called {
                    (Ok(name), Ok(number)) => function.call(&[name, number]),
                    (Err(thrown), _) | (_, Err(thrown)) => Err(thrown),
                };
                if result.is_err() {
                    kvik_core::error::report_uncaught(ctx, ctx.catch());
                }
                Ok(())
            });
            if delivered.is_err() {
                return;
            }
        }
    });
    Ok(tx)
}

/// Drop this runtime's subscription for `number`, restoring the original OS disposition when no subscriber remains.
fn unwatch_signal(host: &Host, number: i32) {
    host.signals.borrow_mut().retain(|(signal, _, _)| *signal != number);
}

/// The group of a negative `pid`.
fn group(pid: i32) -> rustix::io::Result<Pid> {
    pid.checked_neg().and_then(Pid::from_raw).ok_or(rustix::io::Errno::SRCH)
}

/// The resident bytes of the process: from `/proc/self/statm` on Linux, else `None`.
fn resident_bytes() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * u64::try_from(rustix::param::page_size()).ok()?)
}

/// The size of `stream`, or `None` when it is no terminal. A terminal that gives no size has 0 columns and rows.
fn terminal_size(stream: impl std::os::fd::AsFd) -> Option<(u16, u16)> {
    rustix::termios::isatty(&stream)
        .then(|| rustix::termios::tcgetwinsize(&stream).map_or((0, 0), |size| (size.ws_col, size.ws_row)))
}

/// Add the natives of the `process` of Node to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    START.get_or_init(Instant::now);
    add_facts(ctx, object)?;
    add_memory(ctx, object)?;
    add_signals(ctx, object)?;
    add_hooks(ctx, object)?;
    add_io(ctx, object)
}

/// Add the natives of the memory and of the file mode creation mask.
fn add_memory<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processMemory",
        Function::new(ctx, "processMemory", 0, |ctx, _args| {
            let (total, used) = ctx.memory_usage();
            let memory = Object::new(ctx)?;
            memory.set("rss", byte_count(resident_bytes().unwrap_or(total)))?;
            memory.set("heapTotal", byte_count(total))?;
            memory.set("heapUsed", byte_count(used))?;
            Ok(memory.into_value())
        })?,
    )?;
    object.set(
        "processResident",
        Function::new(ctx, "processResident", 0, |ctx, _args| match resident_bytes() {
            Some(bytes) => byte_count(bytes).into_js(ctx),
            None => Ok(ctx.undefined()),
        })?,
    )?;
    object.set(
        "processUmask",
        Function::new(ctx, "processUmask", 1, |ctx, args| {
            let next = args.get::<Option<u32>>(0)?;
            let mask = rustix::fs::RawMode::try_from(next.unwrap_or(0) & 0o777).unwrap_or(0);
            let previous = rustix::process::umask(rustix::fs::Mode::from_bits_truncate(mask));
            if next.is_none() {
                rustix::process::umask(previous);
            }
            u32::from(previous.bits()).into_js(ctx)
        })?,
    )
}

/// A count of bytes as a JavaScript number.
#[expect(clippy::cast_precision_loss, reason = "a count of bytes stays below 2^53")]
fn byte_count(bytes: u64) -> f64 {
    bytes as f64
}

/// Add the natives of the facts, the environment, and the working folder.
fn add_facts<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processArgv",
        Function::new(ctx, "processArgv", 0, |ctx, _args| {
            let host = state::<Rc<Host>>(ctx)?;
            let exec = std::env::current_exe().map_or_default(|path| path.to_string_lossy().into_owned());
            let mut argv = vec![exec];
            argv.extend(host.main.borrow().clone());
            argv.extend(host.args.borrow().iter().cloned());
            argv.into_js(ctx)
        })?,
    )?;
    object.set(
        "processEnvironment",
        Function::new(ctx, "processEnvironment", 0, |ctx, _args| {
            let pairs: Vec<String> = std::env::vars_os()
                .filter_map(|(name, value)| Some([name.into_string().ok()?, value.into_string().ok()?]))
                .flatten()
                .collect();
            pairs.into_js(ctx)
        })?,
    )?;
    object.set(
        "processFacts",
        Function::new(ctx, "processFacts", 0, |ctx, _args| {
            let facts = Object::new(ctx)?;
            facts.set("pid", rustix::process::getpid().as_raw_nonzero().get())?;
            facts.set(
                "ppid",
                rustix::process::getppid().map_or(0, |pid| pid.as_raw_nonzero().get()),
            )?;
            facts.set("platform", platform())?;
            facts.set("arch", arch())?;
            facts.set(
                "execPath",
                std::env::current_exe().map_or_default(|path| path.to_string_lossy().into_owned()),
            )?;
            facts.set("uid", rustix::process::getuid().as_raw())?;
            facts.set("gid", rustix::process::getgid().as_raw())?;
            facts.set("euid", rustix::process::geteuid().as_raw())?;
            facts.set("egid", rustix::process::getegid().as_raw())?;
            facts.set("argv0", std::env::args().next().unwrap_or_default())?;
            facts.set("version", env!("CARGO_PKG_VERSION"))?;
            Ok(facts.into_value())
        })?,
    )?;
    object.set(
        "processCwd",
        Function::new(ctx, "processCwd", 0, |ctx, _args| match std::env::current_dir() {
            Ok(folder) => folder.to_string_lossy().into_owned().into_js(ctx),
            Err(error) => Err(reject(ctx, SystemError::new(&error, "uv_cwd"))),
        })?,
    )?;
    object.set(
        "processChdir",
        Function::new(ctx, "processChdir", 1, |ctx, args| {
            let folder = args.get::<String>(0)?;
            let from = std::env::current_dir().map_or_default(|path| path.to_string_lossy().into_owned());
            match std::env::set_current_dir(&folder) {
                Ok(()) => Ok(ctx.undefined()),
                Err(error) => Err(reject(ctx, SystemError::new(&error, "chdir").path(from).dest(folder))),
            }
        })?,
    )?;
    Ok(())
}

/// Add the natives of the signals: the numbers, `kill`, and the watch of the signals of this process.
fn add_signals<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processSignal",
        Function::new(ctx, "processSignal", 1, |ctx, args| {
            match signal_of(&args.get::<String>(0)?) {
                Some(signal) => signal.as_raw().into_js(ctx),
                None => Ok(ctx.undefined()),
            }
        })?,
    )?;
    object.set(
        "processKillPid",
        Function::new(ctx, "processKillPid", 2, |ctx, args| {
            let pid = args.get::<i32>(0)?;
            let number = args.get::<i32>(1)?;
            let result = if number == 0 {
                test_kill(pid)
            } else {
                match Signal::from_named_raw(number) {
                    Some(signal) => kill(pid, signal),
                    None => Err(rustix::io::Errno::INVAL),
                }
            };
            match result {
                Ok(()) => Ok(ctx.undefined()),
                Err(errno) => failure(ctx, errno, "kill"),
            }
        })?,
    )?;
    object.set(
        "processUnwatchSignal",
        Function::new(ctx, "processUnwatchSignal", 1, |ctx, args| {
            if let Some(signal) = signal_of(&args.get::<String>(0)?) {
                unwatch_signal(&*state::<Rc<Host>>(ctx)?, signal.as_raw());
            }
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processWatchSignal",
        Function::new(ctx, "processWatchSignal", 1, |ctx, args| {
            let name = args.get::<String>(0)?;
            match signal_of(&name).map(|signal| watch_signal(ctx, name, signal.as_raw())) {
                Some(Err(errno)) => failure(ctx, errno, "uv_signal_start"),
                Some(Ok(())) | None => Ok(ctx.undefined()),
            }
        })?,
    )
}

/// Add the natives that give the hooks of `node:process`: the signals, the faults, and the end.
fn add_hooks<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processSetSignalHook",
        Function::new(ctx, "processSetSignalHook", 1, |ctx, args| {
            ctx.set_userdata(SignalHook(Persistent::save(&args.get::<Function<'_>>(0)?)));
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processSetExitHook",
        Function::new(ctx, "processSetExitHook", 1, |ctx, args| {
            ctx.set_userdata(ExitHook(Persistent::save(&args.get::<Function<'_>>(0)?)));
            Ok(ctx.undefined())
        })?,
    )
}

/// Give each fault of the main program to `fault` of `kvik:internal/process/core`, which loads at the first fault, as
/// `process` of Node sees an uncaught exception. A fault of a runtime with no main module, or one that comes when the
/// module does not load, such as after a script broke an intrinsic that it uses, goes to the host as it is.
pub(crate) fn set_fault_hook(ctx: Ctx<'_>) -> Result<(), Thrown> {
    let hook = Function::new(ctx, "fault", 3, |ctx, args| {
        if state::<Rc<Host>>(ctx)?.main.borrow().is_none() {
            return Err(ctx.throw(args.value(0)));
        }
        let fault = ctx
            .import_sync("kvik:internal/process/core")
            .ok()
            .and_then(|core| core.as_object()?.get::<Function<'_>>("fault").ok());
        let Some(fault) = fault else {
            drop(ctx.catch());
            return Err(ctx.throw(args.value(0)));
        };
        fault.call(&[args.value(0), args.value(1), args.value(2)])
    })?;
    ctx.set_userdata(FaultHook(Persistent::save(&hook)));
    Ok(())
}

/// The most bytes read from fd 0 in one chunk.
const STDIN_CHUNK: usize = 64 * 1024;

/// Guard that clears `in_flight` and closes the stdin cancel pipe if dropped before its blocking read completes, so a
/// stopped runtime never hangs waiting on fd 0.
struct StdinCancelGuard {
    tx: Rc<RefCell<Option<io::PipeWriter>>>,
    in_flight: Rc<Cell<bool>>,
    armed: bool,
}

impl Drop for StdinCancelGuard {
    fn drop(&mut self) {
        self.in_flight.set(false);
        if self.armed {
            self.tx.borrow_mut().take();
        }
    }
}

/// Wait on fd 0 and `cancel_fd` using `select(2)` on Darwin/BSD where `poll(2)` returns `POLLNVAL` on `/dev/tty`.
/// Returns `Ok(true)` when fd 0 is ready and `Ok(false)` when cancelled.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
#[expect(
    unsafe_code,
    reason = "select(2) is required on Darwin/BSD where poll(2) returns POLLNVAL on /dev/tty"
)]
fn wait_stdin_select(cancel_fd: libc::c_int) -> io::Result<bool> {
    loop {
        let mut rfds = std::mem::MaybeUninit::<libc::fd_set>::zeroed();
        let ready = unsafe {
            libc::FD_ZERO(rfds.as_mut_ptr());
            libc::FD_SET(libc::STDIN_FILENO, rfds.as_mut_ptr());
            libc::FD_SET(cancel_fd, rfds.as_mut_ptr());
            libc::select(
                cancel_fd.max(libc::STDIN_FILENO) + 1,
                rfds.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        let rfds = unsafe { rfds.assume_init() };
        if unsafe { libc::FD_ISSET(cancel_fd, &raw const rfds) } {
            return Ok(false);
        }
        if unsafe { libc::FD_ISSET(libc::STDIN_FILENO, &raw const rfds) } {
            return Ok(true);
        }
    }
}

/// Read one chunk from fd 0 without setting `O_NONBLOCK` on the shared descriptor, polling alongside `cancel_rx` so
/// closing the cancel pipe wakes the blocking thread immediately.
#[expect(
    unsafe_code,
    reason = "poll(2) and read(2) on fd 0 need direct libc calls to stay cancellable without O_NONBLOCK"
)]
fn read_stdin_chunk(cancel_rx: &io::PipeReader) -> io::Result<Option<Vec<u8>>> {
    let mut buffer = vec![0_u8; STDIN_CHUNK];
    let cancel_fd = cancel_rx.as_raw_fd();
    loop {
        let mut fds = [
            libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: cancel_fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if fds[1].revents != 0 {
            return Ok(None);
        }
        if fds[0].revents == 0 {
            continue;
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
        if (fds[0].revents & libc::POLLNVAL) != 0
            && usize::try_from(cancel_fd).is_ok_and(|fd| fd < libc::FD_SETSIZE)
            && unsafe { libc::isatty(libc::STDIN_FILENO) } == 1
            && !wait_stdin_select(cancel_fd)?
        {
            return Ok(None);
        }
        let count = unsafe { libc::read(libc::STDIN_FILENO, buffer.as_mut_ptr().cast(), buffer.len()) };
        if count < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if error.kind() == io::ErrorKind::WouldBlock
                && (fds[0].revents & (libc::POLLNVAL | libc::POLLERR | libc::POLLHUP)) == 0
            {
                continue;
            }
            return Err(error);
        }
        let Ok(len) = usize::try_from(count) else {
            return Ok(None);
        };
        if len == 0 {
            return Ok(None);
        }
        buffer.truncate(len);
        return Ok(Some(buffer));
    }
}

/// Convert a stdin read result into JS bytes, `undefined` for EOF, or a Node `SystemError`.
fn settle_stdin(ctx: Ctx<'_>, result: io::Result<Option<Vec<u8>>>) -> Result<Value<'_>, Thrown> {
    match result {
        Ok(Some(bytes)) => Uint8Array::from_vec(ctx, bytes).and_then(|value| value.into_js(ctx)),
        Ok(None) => Ok(ctx.undefined()),
        Err(error) => Err(reject(ctx, SystemError::new(&error, "read"))),
    }
}

/// Add the native stdin functions (`processStdinRead`, `processStdinPause`, `processStdinClose`).
fn add_stdin<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processStdinRead",
        Function::new(ctx, "processStdinRead", 0, |ctx, _args| {
            let host = state::<Rc<Host>>(ctx)?;
            let mut stdin = host.stdin.borrow_mut();
            if stdin.closed {
                let (promise, resolve, _reject) = Promise::new(ctx)?;
                resolve.call(&[ctx.undefined()])?;
                return promise.into_js(ctx);
            }
            if stdin.in_flight.get() {
                return Err(ctx.throw_error("stdin read already in progress"));
            }
            let cancel_rx = if let Some(reader) = stdin.cancel_rx.as_ref() {
                Arc::clone(reader)
            } else {
                let (reader, writer) = io::pipe().map_err(|error| reject(ctx, SystemError::new(&error, "pipe")))?;
                let reader = Arc::new(reader);
                stdin.cancel_rx = Some(Arc::clone(&reader));
                *stdin.cancel_tx.borrow_mut() = Some(writer);
                reader
            };
            let cancel_tx = Rc::clone(&stdin.cancel_tx);
            let in_flight = Rc::clone(&stdin.in_flight);
            in_flight.set(true);
            stdin
                .operations
                .promise(
                    ctx,
                    async move {
                        let mut guard = StdinCancelGuard {
                            tx: cancel_tx,
                            in_flight,
                            armed: true,
                        };
                        let result = tokio::task::spawn_blocking(move || read_stdin_chunk(&cancel_rx)).await;
                        guard.armed = false;
                        match result {
                            Ok(outcome) => outcome,
                            Err(_) => Ok(None),
                        }
                    },
                    settle_stdin,
                )
                .and_then(|value| value.into_js(ctx))
        })?,
    )?;
    object.set(
        "processStdinPause",
        Function::new(ctx, "processStdinPause", 0, |ctx, _args| {
            let host = state::<Rc<Host>>(ctx)?;
            let mut stdin = host.stdin.borrow_mut();
            stdin.cancel_tx.borrow_mut().take();
            stdin.cancel_tx = Rc::new(RefCell::new(None));
            stdin.cancel_rx.take();
            stdin.in_flight = Rc::new(Cell::new(false));
            stdin.operations = Operations::default();
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processStdinClose",
        Function::new(ctx, "processStdinClose", 0, |ctx, _args| {
            let host = state::<Rc<Host>>(ctx)?;
            let mut stdin = host.stdin.borrow_mut();
            stdin.closed = true;
            stdin.cancel_tx.borrow_mut().take();
            stdin.cancel_rx.take();
            stdin.in_flight.set(false);
            stdin.operations.close();
            Ok(ctx.undefined())
        })?,
    )
}

/// Add the natives of the standard streams and the clock.
fn add_io<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processWrite",
        Function::new(ctx, "processWrite", 2, |ctx, args| {
            let bytes = args.get::<Vec<u8>>(0)?;
            let written = if args.get::<bool>(1)? {
                io::stderr().write_all(&bytes)
            } else {
                let mut stdout = io::stdout().lock();
                stdout.write_all(&bytes).and_then(|()| stdout.flush())
            };
            written.map_err(|error| reject(ctx, SystemError::new(&error, "write")))?;
            Ok(ctx.undefined())
        })?,
    )?;
    add_stdin(ctx, object)?;
    object.set(
        "processTerminal",
        Function::new(ctx, "processTerminal", 1, |ctx, args| {
            let size = match args.get::<i32>(0)? {
                0 => terminal_size(io::stdin()),
                1 => terminal_size(io::stdout()),
                2 => terminal_size(io::stderr()),
                _ => None,
            };
            let Some((columns, rows)) = size else {
                return Ok(ctx.undefined());
            };
            let facts = Object::new(ctx)?;
            facts.set("columns", (columns > 0).then_some(u32::from(columns)))?;
            facts.set("rows", (rows > 0).then_some(u32::from(rows)))?;
            Ok(facts.into_value())
        })?,
    )?;
    object.set(
        "processHrtime",
        Function::new(ctx, "processHrtime", 0, |ctx, _args| {
            let elapsed = START.get_or_init(Instant::now).elapsed();
            let seconds = u32::try_from(elapsed.as_secs()).unwrap_or(u32::MAX);
            vec![seconds, elapsed.subsec_nanos()].into_js(ctx)
        })?,
    )
}
