//! The natives of the `process` of Node: the facts of the process, the environment, the working folder, signals to
//! other processes, the standard output and error, the terminal size, and the clocks.

use std::io::Write;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Persistent, Thrown, Value};
use kvik_core::error::FaultHook;
use kvik_core::native::{reject, state};
use kvik_core::os::SystemError;
use rustix::process::{Pid, Signal};

use crate::Host;
use crate::programs::signal_of;

/// The start of the clocks of `hrtime` and `uptime`.
static START: OnceLock<Instant> = OnceLock::new();

/// The function of `node:process` that emits `beforeExit` and `exit`, which the host calls at the end.
pub(crate) struct ExitHook(pub(crate) Persistent);

/// The function of `node:process` that emits a signal: it takes the name and the number, and gives whether a listener
/// heard the signal.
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

/// Receive the signal `number`, named `name`, from now until the runtime ends, once for each runtime, or give the
/// handler back after [`unwatch_signal`]: each one calls the signal hook of `node:process`, and a signal that no
/// listener hears, which came before the unwatch, acts as the default of the system. The watch keeps no hold: a program with only a
/// listener of a signal ends, as in Node. Two differences from Node: tokio merges the signals that come before the watch
/// runs into one, and its handler stays for the life of the process, so after the runtime ends the signal does nothing.
fn watch_signal(ctx: Ctx<'_>, name: String, number: i32) -> rustix::io::Result<()> {
    let host = state::<Rc<Host>>(ctx).map_err(|_| rustix::io::Errno::INVAL)?;
    if host.signals.borrow().contains(&number) {
        let mut stopped = host.stopped.borrow_mut();
        if let Some(index) = stopped.iter().position(|(signal, _)| *signal == number) {
            set_action(number, &stopped.swap_remove(index).1);
        }
        return Ok(());
    }
    let handle = host.handle.get().cloned().ok_or(rustix::io::Errno::INVAL)?;
    let mut stream = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::from_raw(number))
        .map_err(|_| rustix::io::Errno::INVAL)?;
    host.signals.borrow_mut().push(number);
    tokio::task::spawn_local(async move {
        while stream.recv().await.is_some() {
            let heard = handle.with(|ctx| {
                let Some(hook) = ctx.userdata::<SignalHook>() else {
                    return Ok(false);
                };
                let Some(function) = Function::from_value(hook.0.restore(ctx)) else {
                    return Ok(false);
                };
                let called = (name.as_str().into_js(ctx), number.into_js(ctx));
                let heard = match called {
                    (Ok(name), Ok(number)) => function.call(&[name, number]),
                    (Err(thrown), _) | (_, Err(thrown)) => Err(thrown),
                };
                if let Ok(heard) = heard {
                    return Ok(heard.as_bool() == Some(true));
                }
                kvik_core::error::report_uncaught(ctx, ctx.catch());
                Ok(true)
            });
            match heard {
                Ok(true) => {}
                Ok(false) => default_action(number),
                Err(_) => return,
            }
        }
    });
    Ok(())
}

/// Act as the default of the system for the signal `number`, after a write of the buffered output: give the signal the
/// default action, raise it, and put the handler back for a signal that did not end the process. The kernel then
/// decides, so a stop signal in an orphaned process group is discarded.
#[expect(unsafe_code, reason = "raise sends the signal to this thread")]
fn default_action(number: i32) {
    _ = std::io::stdout().flush();
    _ = std::io::stderr().flush();
    if let Some(previous) = set_default(number) {
        unsafe { libc::raise(number) };
        set_action(number, &previous);
    }
}

/// Give the signal `number` the default action of the system, and give the action before it.
#[expect(unsafe_code, reason = "sigaction reads and writes only the local actions")]
fn set_default(number: i32) -> Option<libc::sigaction> {
    let mut default = std::mem::MaybeUninit::<libc::sigaction>::zeroed();
    let mut previous = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    unsafe {
        (*default.as_mut_ptr()).sa_sigaction = libc::SIG_DFL;
        (libc::sigaction(number, default.as_ptr(), previous.as_mut_ptr()) == 0).then(|| previous.assume_init())
    }
}

/// Give the signal `number` the action `action`, which [`set_default`] gave.
#[expect(unsafe_code, reason = "sigaction reads only the action")]
fn set_action(number: i32, action: &libc::sigaction) {
    unsafe { libc::sigaction(number, action, std::ptr::null_mut()) };
}

/// Give the signal `number` the default action while it has no listener, as libuv does when Node removes the last
/// one, so a signal that comes then, also one that the program sends itself, acts at once. The handler of the watch
/// waits in the host for the next listener.
fn unwatch_signal(host: &Host, number: i32) {
    let stopped = host.stopped.borrow().iter().any(|(signal, _)| *signal == number);
    if !stopped
        && host.signals.borrow().contains(&number)
        && let Some(handler) = set_default(number)
    {
        host.stopped.borrow_mut().push((number, handler));
    }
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
    )?;
    object.set(
        "processSetFaultHook",
        Function::new(ctx, "processSetFaultHook", 1, |ctx, args| {
            if state::<Rc<Host>>(ctx)?.main.borrow().is_some() {
                ctx.set_userdata(FaultHook(Persistent::save(&args.get::<Function<'_>>(0)?)));
            }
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
                std::io::stderr().write_all(&bytes)
            } else {
                let mut stdout = std::io::stdout().lock();
                stdout.write_all(&bytes).and_then(|()| stdout.flush())
            };
            written.map_err(|error| reject(ctx, SystemError::new(&error, "write")))?;
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processTerminal",
        Function::new(ctx, "processTerminal", 1, |ctx, args| {
            let size = match args.get::<i32>(0)? {
                0 => terminal_size(std::io::stdin()),
                1 => terminal_size(std::io::stdout()),
                2 => terminal_size(std::io::stderr()),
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
