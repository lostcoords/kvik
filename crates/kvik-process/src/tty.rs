//! The natives of `node:tty`: the size of a terminal, its raw mode as libuv sets it, and writes to a descriptor. As
//! Node does, the install takes the settings of each standard stream that is a terminal, and [`restore_terminals`] puts
//! them back at the exit, as does a `SIGINT` or a `SIGTERM` that ends the process, so a program that left a terminal raw,
//! or a child that did, leaves it as it found it.

use std::io::{self, Write};
use std::os::fd::{BorrowedFd, RawFd};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Thrown, Uint8Array};
use kvik_core::native::reject;
use kvik_core::os::SystemError;
use rustix::termios::{
    self, ControlModes, InputModes, LocalModes, OptionalActions, OutputModes, SpecialCodeIndex, Termios,
};

/// The settings of each terminal before its first change of mode, which the normal mode puts back.
static SAVED: Mutex<Vec<(RawFd, Termios)>> = Mutex::new(Vec::new());

/// The settings of each standard stream that was a terminal at the install, which the exit puts back. A signal handler
/// reads it, so it never changes after its start.
static STARTUP: OnceLock<Vec<(RawFd, Termios)>> = OnceLock::new();

/// The standard streams whose mode the program set, one bit each. A signal handler reads it.
static CHANGED: AtomicU8 = AtomicU8::new(0);

/// The descriptor `fd` of kvik, borrowed for one call: a script names it, and a bad one fails with `EBADF`.
#[expect(
    unsafe_code,
    reason = "a descriptor number from the script becomes a borrowed fd for one system call"
)]
fn borrowed(fd: RawFd) -> BorrowedFd<'static> {
    // SAFETY: the borrow lives for one system call, and never closes the descriptor; a closed or bad number makes
    // the call fail with `EBADF`, and the guard of the caller keeps it at 0 or above.
    unsafe { BorrowedFd::borrow_raw(fd) }
}

/// Put back the settings of the standard streams at the install, with `SIGTTOU` blocked, as Node does. When stdout is
/// no terminal, only the streams whose mode the program set, as Bun does.
pub fn restore_terminals() {
    let Some(taken) = STARTUP.get() else {
        return;
    };
    let piped = taken.iter().all(|(fd, _)| *fd != 1);
    let changed = CHANGED.load(Ordering::Relaxed);
    #[expect(
        unsafe_code,
        reason = "the calls fill local signal sets and set the mask of this thread"
    )]
    // SAFETY: sigemptyset initializes the zeroed sets, and the mask goes back to the previous one.
    unsafe {
        let mut blocked = std::mem::zeroed::<libc::sigset_t>();
        let mut previous = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&raw mut blocked);
        libc::sigaddset(&raw mut blocked, libc::SIGTTOU);
        libc::pthread_sigmask(libc::SIG_BLOCK, &raw const blocked, &raw mut previous);
        for (fd, settings) in taken.iter().filter(|(fd, _)| !piped || changed & (1 << fd) != 0) {
            while termios::tcsetattr(borrowed(*fd), OptionalActions::Now, settings) == Err(rustix::io::Errno::INTR) {}
        }
        libc::pthread_sigmask(libc::SIG_SETMASK, &raw const previous, std::ptr::null_mut());
    }
}

/// End the process for `signal` as its default action does, after the settings of the terminals are back. It runs in a
/// signal handler, so it makes only system calls.
extern "C" fn restore_and_raise(signal: libc::c_int) {
    restore_terminals();
    #[expect(unsafe_code, reason = "signal(2) and raise(3) are async-signal-safe")]
    // SAFETY: both calls are async-signal-safe, and the default action ends the process.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

/// Take the settings of each standard stream that is a terminal, once, and make a `SIGINT` or a `SIGTERM` with the
/// default action put them back before it ends the process. An ignored signal stays ignored.
pub(crate) fn take_terminals() {
    STARTUP.get_or_init(|| {
        let taken: Vec<_> = (0..=2)
            .filter_map(|fd| termios::tcgetattr(borrowed(fd)).ok().map(|settings| (fd, settings)))
            .collect();
        if !taken.is_empty() {
            restore_on_signals();
        }
        taken
    });
}

/// Make `SIGINT` and `SIGTERM`, while they have the default action, run [`restore_and_raise`].
#[expect(unsafe_code, reason = "sigaction(2) reads and sets the disposition of a signal")]
fn restore_on_signals() {
    for signal in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: the structures are zeroed, and the handler makes only async-signal-safe calls.
        unsafe {
            let mut current = std::mem::zeroed::<libc::sigaction>();
            if libc::sigaction(signal, std::ptr::null(), &raw mut current) != 0 || current.sa_sigaction != libc::SIG_DFL
            {
                continue;
            }
            let mut action = std::mem::zeroed::<libc::sigaction>();
            action.sa_sigaction = restore_and_raise as *const () as usize;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, std::ptr::null_mut());
        }
    }
}

/// Set the mode of the terminal `fd` as `uv_tty_set_mode`: 0 normal, 1 raw (`setRawMode(true)` of Node, which keeps
/// the output newline translation), 2 for the full raw mode of `io`.
fn set_mode(fd: RawFd, mode: i32) -> rustix::io::Result<()> {
    let terminal = borrowed(fd);
    let mut saved = SAVED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let index = saved.iter().position(|(known, _)| *known == fd);
    if mode == 0 {
        if let Some(index) = index {
            let (_, settings) = saved.remove(index);
            termios::tcsetattr(terminal, OptionalActions::Drain, &settings)?;
        }
        return Ok(());
    }
    if (0..=2).contains(&fd) {
        CHANGED.fetch_or(1 << fd, Ordering::Relaxed);
    }
    let original = if let Some(index) = index {
        saved[index].1.clone()
    } else {
        let current = termios::tcgetattr(terminal)?;
        saved.push((fd, current.clone()));
        current
    };
    let mut settings = original;
    if mode == 2 {
        settings.make_raw();
    } else {
        settings.input_modes -=
            InputModes::BRKINT | InputModes::ICRNL | InputModes::INPCK | InputModes::ISTRIP | InputModes::IXON;
        settings.output_modes |= OutputModes::ONLCR;
        settings.control_modes |= ControlModes::CS8;
        settings.local_modes -= LocalModes::ECHO | LocalModes::ICANON | LocalModes::IEXTEN | LocalModes::ISIG;
        settings.special_codes[SpecialCodeIndex::VMIN] = 1;
        settings.special_codes[SpecialCodeIndex::VTIME] = 0;
    }
    termios::tcsetattr(terminal, OptionalActions::Drain, &settings)
}

/// The size of the terminal `fd`, or `None` when it is no terminal. A terminal that gives no size has 0 columns and
/// rows.
pub(crate) fn terminal_size(fd: RawFd) -> Option<(u16, u16)> {
    let terminal = borrowed(fd);
    termios::isatty(terminal).then(|| termios::tcgetwinsize(terminal).map_or((0, 0), |size| (size.ws_col, size.ws_row)))
}

/// The kind of the descriptor `fd`, as `uv_guess_handle` of libuv: `TTY`, `PIPE` for a pipe or a socket, `FILE` for a
/// file or another character device, and `UNKNOWN`.
fn handle_type(fd: RawFd) -> &'static str {
    let terminal = borrowed(fd);
    let Ok(stat) = rustix::fs::fstat(terminal) else {
        return "UNKNOWN";
    };
    match rustix::fs::FileType::from_raw_mode(stat.st_mode) {
        rustix::fs::FileType::CharacterDevice if termios::isatty(terminal) => "TTY",
        rustix::fs::FileType::RegularFile | rustix::fs::FileType::CharacterDevice => "FILE",
        rustix::fs::FileType::Fifo | rustix::fs::FileType::Socket => "PIPE",
        _ => "UNKNOWN",
    }
}

/// Write all of `bytes` to `fd`: the streams of kvik through their buffers, flushed, and any other descriptor at once.
fn write_all(fd: RawFd, bytes: &[u8]) -> io::Result<()> {
    match fd {
        1 => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(bytes).and_then(|()| stdout.flush())
        }
        2 => io::stderr().write_all(bytes),
        _ => {
            let mut rest = bytes;
            while !rest.is_empty() {
                match rustix::io::write(borrowed(fd), rest) {
                    Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                    Ok(count) => rest = &rest[count..],
                    Err(rustix::io::Errno::INTR) => {}
                    Err(errno) => return Err(errno.into()),
                }
            }
            Ok(())
        }
    }
}

/// Add `processWrite`, `processTerminal`, `processHandleType`, and `processSetRawMode` to `object`.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "processWrite",
        Function::new(ctx, "processWrite", 2, |ctx, args| {
            let bytes = args.get::<Uint8Array<'_>>(0)?.to_vec()?;
            let fd = args.get::<i32>(1)?;
            let written = if fd < 0 {
                Err(rustix::io::Errno::BADF.into())
            } else {
                write_all(fd, &bytes)
            };
            written.map_err(|error| reject(ctx, SystemError::new(&error, "write")))?;
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processTerminal",
        Function::new(ctx, "processTerminal", 1, |ctx, args| {
            let fd = args.get::<i32>(0)?;
            let Some((columns, rows)) = (fd >= 0).then(|| terminal_size(fd)).flatten() else {
                return Ok(ctx.undefined());
            };
            let facts = Object::new(ctx)?;
            facts.set("columns", (columns > 0).then_some(u32::from(columns)))?;
            facts.set("rows", (rows > 0).then_some(u32::from(rows)))?;
            Ok(facts.into_value())
        })?,
    )?;
    object.set(
        "processHandleType",
        Function::new(ctx, "processHandleType", 1, |ctx, args| {
            let fd = args.get::<i32>(0)?;
            (if fd >= 0 { handle_type(fd) } else { "UNKNOWN" }).into_js(ctx)
        })?,
    )?;
    object.set(
        "processSetRawMode",
        Function::new(ctx, "processSetRawMode", 2, |ctx, args| {
            let fd = args.get::<i32>(0)?;
            let set = if fd < 0 {
                Err(rustix::io::Errno::BADF)
            } else {
                set_mode(fd, args.get::<i32>(1)?)
            };
            match set {
                Ok(()) => Ok(ctx.undefined()),
                Err(errno) => {
                    let failure = SystemError::from_errno(errno, "setRawMode");
                    let record = Object::new(ctx)?;
                    record.set("code", failure.code)?;
                    record.set("errno", failure.errno)?;
                    record.into_js(ctx)
                }
            }
        })?,
    )
}
