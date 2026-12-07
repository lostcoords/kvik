//! Process-global Unix signal subscriptions built on one async-signal-safe self-pipe.
//!
//! Each signal installs our C handler on `0 -> 1` active subscribers and restores the original `sigaction` (such as
//! `SIG_DFL` or `SIG_IGN` for `SIGPIPE` and `nohup`) on `1 -> 0`. If another handler (such as `signal-hook-registry`
//! for `kvik-term` or `kvik-tui`) was already installed before us, our handler chains to it and restores it on `1 -> 0`.
//! If another handler wraps ours while we are active, `1 -> 0` leaves that wrapper in place and marks the slot wrapped
//! so a later `0 -> 1` does not reinstall our handler in a cycle.

use std::io::{PipeWriter, Read as _};
use std::os::fd::AsRawFd as _;
use std::sync::atomic::{AtomicI32, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use rustix::io::Errno;
use tokio::sync::mpsc::UnboundedSender;

/// The upper bound (exclusive) of POSIX signal numbers handled by this module.
const MAX_SIGNAL: usize = 64;

/// Write descriptor of the global self-pipe, or `-1` before initialization.
static WRITE_FD: AtomicI32 = AtomicI32::new(-1);

/// Count of active JS subscribers per signal number.
static ACTIVE: [AtomicUsize; MAX_SIGNAL] = [const { AtomicUsize::new(0) }; MAX_SIGNAL];

/// Immutable previous-handler target published via [`PREV`] so the signal handler reads both the function address and
/// its calling convention atomically with no torn read and no use-after-free.
struct Prev {
    addr: libc::sighandler_t,
    siginfo: bool,
}

/// Previous handler to chain to per signal number, or null when none. Targets are leaked once and deduplicated in
/// [`Registry::prevs`] so concurrent signal handlers always see a valid `(addr, siginfo)` pair.
static PREV: [AtomicPtr<Prev>; MAX_SIGNAL] = [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_SIGNAL];

/// Process-global registry of signal slots and subscriber channels.
static REGISTRY: Mutex<Registry> = Mutex::new(Registry::new());

/// Guard for one runtime's subscription to one signal. Dropping it unsubscribes and restores the original OS
/// disposition when no subscriber remains.
#[derive(Debug)]
pub(crate) struct Subscription {
    signal: i32,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        unsubscribe(self.signal, self.id);
    }
}

/// Process-global signal state guarded by [`REGISTRY`].
struct Registry {
    next_id: u64,
    pipe: Option<PipeWriter>,
    slots: Vec<Slot>,
    prevs: Vec<&'static Prev>,
}

impl Registry {
    const fn new() -> Self {
        Self {
            next_id: 1,
            pipe: None,
            slots: Vec::new(),
            prevs: Vec::new(),
        }
    }

    /// Return a process-lifetime pointer for `(addr, siginfo)`, reusing an existing entry when present.
    fn intern_prev(&mut self, addr: libc::sighandler_t, siginfo: bool) -> *mut Prev {
        if let Some(&existing) = self
            .prevs
            .iter()
            .find(|prev| prev.addr == addr && prev.siginfo == siginfo)
        {
            return std::ptr::from_ref(existing).cast_mut();
        }
        let leaked: &'static Prev = Box::leak(Box::new(Prev { addr, siginfo }));
        self.prevs.push(leaked);
        std::ptr::from_ref(leaked).cast_mut()
    }
}

/// One signal tracked by [`Registry`].
struct Slot {
    signal: i32,
    original: libc::sigaction,
    wrapped: bool,
    subscribers: Vec<(u64, UnboundedSender<i32>)>,
}

/// Subscribe `sender` to POSIX signal `signal`. The returned [`Subscription`] delivers `signal` to `sender` until
/// dropped.
pub(crate) fn subscribe(signal: i32, sender: UnboundedSender<i32>) -> Result<Subscription, Errno> {
    let index = signal_index(signal)?;
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    ensure_pipe(&mut registry)?;
    let id = registry.next_id;
    registry.next_id += 1;

    if let Some(pos) = registry.slots.iter().position(|slot| slot.signal == signal) {
        if registry.slots[pos].subscribers.is_empty() && registry.slots[pos].wrapped {
            let current = get_action(signal)?;
            if is_function(&current) {
                ACTIVE[index].store(1, Ordering::Release);
            } else {
                store_prev(&mut registry, index, &current);
                ACTIVE[index].store(1, Ordering::Release);
                let original = install_handler(signal, current.sa_flags).inspect_err(|_| clear_atomics(index))?;
                store_prev(&mut registry, index, &original);
                registry.slots[pos].original = original;
                registry.slots[pos].wrapped = false;
            }
            registry.slots[pos].subscribers.push((id, sender));
            return Ok(Subscription { signal, id });
        }
        registry.slots[pos].subscribers.push((id, sender));
        ACTIVE[index].store(registry.slots[pos].subscribers.len(), Ordering::Release);
        return Ok(Subscription { signal, id });
    }

    let current = get_action(signal)?;
    store_prev(&mut registry, index, &current);
    ACTIVE[index].store(1, Ordering::Release);
    let original = install_handler(signal, current.sa_flags).inspect_err(|_| clear_atomics(index))?;
    store_prev(&mut registry, index, &original);
    registry.slots.push(Slot {
        signal,
        original,
        wrapped: false,
        subscribers: vec![(id, sender)],
    });
    Ok(Subscription { signal, id })
}

/// Remove subscriber `id` from `signal`, restoring the original disposition when it was the last subscriber and our
/// handler is still the top-level OS action.
fn unsubscribe(signal: i32, id: u64) {
    let Ok(index) = signal_index(signal) else {
        return;
    };
    let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(pos) = registry.slots.iter().position(|slot| slot.signal == signal) else {
        return;
    };
    let slot = &mut registry.slots[pos];
    slot.subscribers.retain(|(sub_id, _)| *sub_id != id);
    if !slot.subscribers.is_empty() {
        ACTIVE[index].store(slot.subscribers.len(), Ordering::Release);
        return;
    }
    cleanup_empty_slot(&mut registry, pos, index);
}

/// Tear down an empty slot at `pos`, restoring its original disposition when our handler is still top-level, or
/// restoring any concurrently installed wrapper and marking the slot wrapped.
fn cleanup_empty_slot(registry: &mut Registry, pos: usize, index: usize) {
    let signal = registry.slots[pos].signal;
    let original = registry.slots[pos].original;
    ACTIVE[index].store(0, Ordering::Release);
    if get_action(signal).is_ok_and(|current| current.sa_sigaction == handler_addr()) {
        match set_action(signal, &original) {
            Some(replaced) if replaced.sa_sigaction != handler_addr() => {
                _ = set_action(signal, &replaced);
                registry.slots[pos].wrapped = true;
            }
            _ => {
                clear_atomics(index);
                registry.slots.swap_remove(pos);
            }
        }
    } else {
        registry.slots[pos].wrapped = true;
    }
}

/// Validate `signal` and return its table index.
fn signal_index(signal: i32) -> Result<usize, Errno> {
    let index = usize::try_from(signal).map_err(|_| Errno::INVAL)?;
    if index == 0 || index >= MAX_SIGNAL {
        return Err(Errno::INVAL);
    }
    Ok(index)
}

/// Lazily create the global self-pipe and spawn the dispatcher thread.
fn ensure_pipe(registry: &mut Registry) -> Result<(), Errno> {
    if registry.pipe.is_some() {
        return Ok(());
    }
    let (reader, writer) = std::io::pipe().map_err(|error| io_errno(&error))?;
    let flags = rustix::fs::fcntl_getfl(&writer)?;
    rustix::fs::fcntl_setfl(&writer, flags | rustix::fs::OFlags::NONBLOCK)?;
    let write_fd = writer.as_raw_fd();
    std::thread::Builder::new()
        .name("kvik-signal-dispatch".to_owned())
        .spawn(move || dispatch(reader))
        .map_err(|error| io_errno(&error))?;
    WRITE_FD.store(write_fd, Ordering::Release);
    registry.pipe = Some(writer);
    Ok(())
}

/// Read signal numbers from the self-pipe and fan each one out to every active subscriber for that signal.
fn dispatch(mut reader: std::io::PipeReader) {
    let mut buffer = [0_u8; 64];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        let mut registry = REGISTRY.lock().unwrap_or_else(PoisonError::into_inner);
        for &byte in &buffer[..count] {
            let signal = i32::from(byte);
            let Some(pos) = registry.slots.iter().position(|slot| slot.signal == signal) else {
                continue;
            };
            let slot = &mut registry.slots[pos];
            slot.subscribers.retain(|(_, sender)| sender.send(signal).is_ok());
            if let Ok(index) = signal_index(signal) {
                if slot.subscribers.is_empty() {
                    cleanup_empty_slot(&mut registry, pos, index);
                } else {
                    ACTIVE[index].store(slot.subscribers.len(), Ordering::Release);
                }
            }
        }
    }
}

/// Async-signal-safe OS signal handler: writes the signal byte to the self-pipe when JS subscribers exist, chains to any
/// previous non-default handler, and restores `errno`.
#[expect(
    unsafe_code,
    reason = "signal handler calls async-signal-safe write, chains to the saved handler, and preserves errno"
)]
extern "C" fn handler(sig: libc::c_int, info: *mut libc::siginfo_t, ucontext: *mut libc::c_void) {
    let saved_errno = unsafe { *errno_ptr() };
    if let Ok(index) = usize::try_from(sig)
        && index > 0
        && index < MAX_SIGNAL
    {
        if ACTIVE[index].load(Ordering::Acquire) > 0 {
            let fd = WRITE_FD.load(Ordering::Acquire);
            if fd >= 0
                && let Ok(byte) = u8::try_from(index)
            {
                unsafe {
                    libc::write(fd, (&raw const byte).cast::<libc::c_void>(), 1);
                }
            }
        }
        let prev = PREV[index].load(Ordering::Acquire);
        if !prev.is_null() {
            let target = unsafe { &*prev };
            if target.siginfo {
                let func: extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void) =
                    unsafe { std::mem::transmute(target.addr) };
                func(sig, info, ucontext);
            } else {
                let func: extern "C" fn(libc::c_int) = unsafe { std::mem::transmute(target.addr) };
                func(sig);
            }
        }
    }
    unsafe {
        *errno_ptr() = saved_errno;
    }
}

/// Address of [`handler`] as stored in `sigaction.sa_sigaction`.
fn handler_addr() -> libc::sighandler_t {
    handler as *const () as libc::sighandler_t
}

/// Whether `action` holds a user function pointer rather than `SIG_DFL` or `SIG_IGN`.
fn is_function(action: &libc::sigaction) -> bool {
    action.sa_sigaction != libc::SIG_DFL && action.sa_sigaction != libc::SIG_IGN
}

/// Publish `action` as a single atomic pointer in [`PREV`] when it is another handler function.
fn store_prev(registry: &mut Registry, index: usize, action: &libc::sigaction) {
    if is_function(action) && action.sa_sigaction != handler_addr() {
        let ptr = registry.intern_prev(action.sa_sigaction, (action.sa_flags & libc::SA_SIGINFO) != 0);
        PREV[index].store(ptr, Ordering::Release);
    } else {
        PREV[index].store(std::ptr::null_mut(), Ordering::Release);
    }
}

/// Clear lock-free per-signal state when a slot is torn down or fails to install.
fn clear_atomics(index: usize) {
    ACTIVE[index].store(0, Ordering::Release);
    PREV[index].store(std::ptr::null_mut(), Ordering::Release);
}

/// Read the current `sigaction` for `signal`.
#[expect(
    unsafe_code,
    reason = "sigaction with a null new action reads the current disposition"
)]
fn get_action(signal: i32) -> Result<libc::sigaction, Errno> {
    let mut current = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    unsafe {
        if libc::sigaction(signal, std::ptr::null(), current.as_mut_ptr()) != 0 {
            return Err(last_errno());
        }
        Ok(current.assume_init())
    }
}

/// Install [`handler`] for `signal` with `SA_SIGINFO | SA_RESTART` (preserving `SA_ONSTACK`) and all signals masked
/// during the handler, returning the previous `sigaction`.
#[expect(unsafe_code, reason = "sigaction installs our async-signal-safe handler")]
fn install_handler(signal: i32, existing_flags: libc::c_int) -> Result<libc::sigaction, Errno> {
    let mut next = std::mem::MaybeUninit::<libc::sigaction>::zeroed();
    let mut previous = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    unsafe {
        let ptr = next.as_mut_ptr();
        if libc::sigfillset(&raw mut (*ptr).sa_mask) != 0 {
            return Err(last_errno());
        }
        (*ptr).sa_sigaction = handler_addr();
        (*ptr).sa_flags = libc::SA_SIGINFO | libc::SA_RESTART | (existing_flags & libc::SA_ONSTACK);
        if libc::sigaction(signal, ptr, previous.as_mut_ptr()) != 0 {
            return Err(last_errno());
        }
        Ok(previous.assume_init())
    }
}

/// Restore `action` for `signal`, returning the disposition that it replaced.
#[expect(unsafe_code, reason = "sigaction restores a previously saved disposition")]
fn set_action(signal: i32, action: &libc::sigaction) -> Option<libc::sigaction> {
    let mut previous = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    unsafe { (libc::sigaction(signal, action, previous.as_mut_ptr()) == 0).then(|| previous.assume_init()) }
}

/// Convert `std::io::Error` into `rustix::io::Errno`.
fn io_errno(error: &std::io::Error) -> Errno {
    error.raw_os_error().map_or(Errno::INVAL, Errno::from_raw_os_error)
}

/// Current thread's `errno` as `rustix::io::Errno`.
fn last_errno() -> Errno {
    io_errno(&std::io::Error::last_os_error())
}

/// Thread-local `errno` pointer on Darwin and BSD platforms.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
#[expect(unsafe_code, reason = "__error returns the thread-local errno pointer")]
fn errno_ptr() -> *mut libc::c_int {
    unsafe { libc::__error() }
}

/// Thread-local `errno` pointer on Linux and Android platforms.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[expect(unsafe_code, reason = "__errno_location returns the thread-local errno pointer")]
fn errno_ptr() -> *mut libc::c_int {
    unsafe { libc::__errno_location() }
}
