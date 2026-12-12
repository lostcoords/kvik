//! The system functions of `kvik:internal/node/native`: the working folder, the platform, the proxy check, and the
//! facts of the machine and the user for `node:os`.

use std::ffi::CStr;

use kvik_core::engine::{Ctx, Function, IntoJs, Object, Str, Thrown, Value};

/// A C string of the system as a `String`.
fn text(value: &CStr) -> String {
    value.to_string_lossy().into_owned()
}

/// The memory and the uptime, which each system reads in its own way, as libuv reads them.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
mod machine {
    /// The value of the `sysctl` variable `name`, or zero when it cannot be read.
    #[expect(
        unsafe_code,
        reason = "sysctlbyname(3) writes at most size_of::<T>() bytes into a zeroed integer or timeval"
    )]
    fn sysctl<T: Copy>(name: &std::ffi::CStr) -> T {
        let mut value: T = unsafe { std::mem::zeroed() };
        let mut len = size_of::<T>();
        unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                (&raw mut value).cast(),
                &raw mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        value
    }

    /// The total and the free memory in bytes.
    #[expect(clippy::cast_precision_loss, reason = "bytes of memory stay far below 2^53")]
    pub(crate) fn memory() -> [f64; 2] {
        let free = u64::from(sysctl::<u32>(c"vm.page_free_count")) * u64::from(sysctl::<u32>(c"hw.pagesize"));
        [sysctl::<u64>(c"hw.memsize") as f64, free as f64]
    }

    /// The whole seconds since the boot.
    #[expect(clippy::cast_precision_loss, reason = "seconds stay far below 2^53")]
    pub(crate) fn uptime() -> f64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        (now.as_secs().cast_signed() - sysctl::<libc::timeval>(c"kern.boottime").tv_sec) as f64
    }
}

/// The memory and the uptime, which each system reads in its own way, as libuv reads them.
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
mod machine {
    /// The total memory in bytes, and the memory that a program can still take: `MemAvailable` of `/proc/meminfo`,
    /// else the free memory.
    #[expect(clippy::cast_precision_loss, reason = "bytes of memory stay far below 2^53")]
    pub(crate) fn memory() -> [f64; 2] {
        let info = rustix::system::sysinfo();
        let unit = u64::from(info.mem_unit);
        let available = std::fs::read_to_string("/proc/meminfo").ok().and_then(|text| {
            let line = text.lines().find(|line| line.starts_with("MemAvailable:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        });
        let free = available.map_or(info.freeram * unit, |kib| kib * 1024);
        [(info.totalram * unit) as f64, free as f64]
    }

    /// The whole seconds since the boot.
    #[expect(clippy::cast_precision_loss, reason = "seconds stay far below 2^53")]
    pub(crate) fn uptime() -> f64 {
        rustix::system::sysinfo().uptime as f64
    }
}

/// The 1, 5, and 15 minute load averages.
#[expect(unsafe_code, reason = "getloadavg(3) writes at most 3 doubles into the array")]
fn loadavg() -> Vec<f64> {
    let mut average = [0.0; 3];
    unsafe { libc::getloadavg(average.as_mut_ptr(), 3) };
    average.to_vec()
}

/// The names and the values of libc constants, in the order of `os.constants` of Node.
macro_rules! named {
    ($($name:ident),* $(,)?) => {
        &[$((stringify!($name), libc::$name)),*]
    };
}

/// The error numbers of `os.constants.errno`.
const ERRNO: &[(&str, i32)] = named!(
    E2BIG,
    EACCES,
    EADDRINUSE,
    EADDRNOTAVAIL,
    EAFNOSUPPORT,
    EAGAIN,
    EALREADY,
    EBADF,
    EBADMSG,
    EBUSY,
    ECANCELED,
    ECHILD,
    ECONNABORTED,
    ECONNREFUSED,
    ECONNRESET,
    EDEADLK,
    EDESTADDRREQ,
    EDOM,
    EDQUOT,
    EEXIST,
    EFAULT,
    EFBIG,
    EHOSTUNREACH,
    EIDRM,
    EILSEQ,
    EINPROGRESS,
    EINTR,
    EINVAL,
    EIO,
    EISCONN,
    EISDIR,
    ELOOP,
    EMFILE,
    EMLINK,
    EMSGSIZE,
    EMULTIHOP,
    ENAMETOOLONG,
    ENETDOWN,
    ENETRESET,
    ENETUNREACH,
    ENFILE,
    ENOBUFS,
    ENODATA,
    ENODEV,
    ENOENT,
    ENOEXEC,
    ENOLCK,
    ENOLINK,
    ENOMEM,
    ENOMSG,
    ENOPROTOOPT,
    ENOSPC,
    ENOSR,
    ENOSTR,
    ENOSYS,
    ENOTCONN,
    ENOTDIR,
    ENOTEMPTY,
    ENOTSOCK,
    ENOTSUP,
    ENOTTY,
    ENXIO,
    EOPNOTSUPP,
    EOVERFLOW,
    EPERM,
    EPIPE,
    EPROTO,
    EPROTONOSUPPORT,
    EPROTOTYPE,
    ERANGE,
    EROFS,
    ESPIPE,
    ESRCH,
    ESTALE,
    ETIME,
    ETIMEDOUT,
    ETXTBSY,
    EWOULDBLOCK,
    EXDEV,
);

/// The signals of `os.constants.signals`.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const SIGNALS: &[(&str, i32)] = named!(
    SIGHUP, SIGINT, SIGQUIT, SIGILL, SIGTRAP, SIGABRT, SIGIOT, SIGBUS, SIGFPE, SIGKILL, SIGUSR1, SIGSEGV, SIGUSR2,
    SIGPIPE, SIGALRM, SIGTERM, SIGCHLD, SIGCONT, SIGSTOP, SIGTSTP, SIGTTIN, SIGTTOU, SIGURG, SIGXCPU, SIGXFSZ,
    SIGVTALRM, SIGPROF, SIGWINCH, SIGIO, SIGINFO, SIGSYS,
);

/// The signals of `os.constants.signals`.
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
const SIGNALS: &[(&str, i32)] = named!(
    SIGHUP, SIGINT, SIGQUIT, SIGILL, SIGTRAP, SIGABRT, SIGIOT, SIGBUS, SIGFPE, SIGKILL, SIGUSR1, SIGSEGV, SIGUSR2,
    SIGPIPE, SIGALRM, SIGTERM, SIGCHLD, SIGSTKFLT, SIGCONT, SIGSTOP, SIGTSTP, SIGTTIN, SIGTTOU, SIGURG, SIGXCPU,
    SIGXFSZ, SIGVTALRM, SIGPROF, SIGWINCH, SIGIO, SIGPOLL, SIGPWR, SIGSYS,
);

/// The flags of `os.constants.dlopen`.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const DLOPEN: &[(&str, i32)] = named!(RTLD_LAZY, RTLD_NOW, RTLD_GLOBAL, RTLD_LOCAL);

/// The flags of `os.constants.dlopen`.
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
const DLOPEN: &[(&str, i32)] = named!(RTLD_LAZY, RTLD_NOW, RTLD_GLOBAL, RTLD_LOCAL, RTLD_DEEPBIND);

/// An object with the pairs of `table`.
fn table<'js>(ctx: Ctx<'js>, table: &[(&str, i32)]) -> Result<Object<'js>, Thrown> {
    let object = Object::new(ctx)?;
    for (name, value) in table {
        object.set(name, *value)?;
    }
    Ok(object)
}

/// The name, the home folder, and the shell of the user `uid`, from the password database.
#[expect(
    unsafe_code,
    reason = "getpwuid_r(3) fills the record with pointers into the buffer, which outlives them"
)]
fn password_entry(uid: u32) -> Option<(String, String, String)> {
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::zeroed();
    let mut buffer = vec![0; 4096];
    let mut found = std::ptr::null_mut();
    unsafe {
        libc::getpwuid_r(
            uid,
            entry.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        )
    };
    if found.is_null() {
        return None;
    }
    let entry = unsafe { entry.assume_init() };
    let field = |pointer: *const libc::c_char| unsafe { text(CStr::from_ptr(pointer)) };
    Some((field(entry.pw_name), field(entry.pw_dir), field(entry.pw_shell)))
}

/// Add the native OS and utility functions to `object`, the export object of `kvik:internal/node/native`.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "cwd",
        Function::new(ctx, "cwd", 0, |ctx, _args| {
            let folder = std::env::current_dir()
                .map_err(|error| ctx.throw_error(&format!("cannot read the current folder: {error}")))?;
            folder
                .to_str()
                .map(str::to_owned)
                .ok_or_else(|| ctx.throw_error("the current folder is not valid UTF-8"))?
                .into_js(ctx)
        })?,
    )?;
    object.set(
        "platform",
        Function::new(ctx, "platform", 0, |ctx, _args| {
            match std::env::consts::OS {
                "macos" => "darwin",
                "windows" => "win32",
                other => other,
            }
            .into_js(ctx)
        })?,
    )?;
    object.set(
        "isProxy",
        Function::new(ctx, "isProxy", 1, |ctx, args| {
            let value = args.get::<Value<'_>>(0)?;
            value.is_proxy().into_js(ctx)
        })?,
    )?;
    object.set(
        "utf8Length",
        Function::new(ctx, "utf8Length", 1, |ctx, args| {
            Str::of(&args.get::<Value<'_>>(0)?)?.byte_length().into_js(ctx)
        })?,
    )?;
    add_os(ctx, object)
}

/// Add the facts of the machine and the user for `node:os` to `object`.
fn add_os<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "osUname",
        Function::new(ctx, "osUname", 0, |ctx, _args| {
            let name = rustix::system::uname();
            [
                name.sysname(),
                name.release(),
                name.version(),
                name.machine(),
                name.nodename(),
            ]
            .map(text)
            .to_vec()
            .into_js(ctx)
        })?,
    )?;
    object.set(
        "osMemory",
        Function::new(ctx, "osMemory", 0, |ctx, _args| machine::memory().to_vec().into_js(ctx))?,
    )?;
    object.set(
        "osUptime",
        Function::new(ctx, "osUptime", 0, |ctx, _args| machine::uptime().into_js(ctx))?,
    )?;
    object.set(
        "osLoadavg",
        Function::new(ctx, "osLoadavg", 0, |ctx, _args| loadavg().into_js(ctx))?,
    )?;
    object.set(
        "osParallelism",
        Function::new(ctx, "osParallelism", 0, |ctx, _args| {
            std::thread::available_parallelism()
                .map_or(1, std::num::NonZeroUsize::get)
                .into_js(ctx)
        })?,
    )?;
    object.set(
        "osConstants",
        Function::new(ctx, "osConstants", 0, |ctx, _args| {
            let constants = Object::new(ctx)?;
            constants.set("errno", table(ctx, ERRNO)?)?;
            constants.set("signals", table(ctx, SIGNALS)?)?;
            constants.set("dlopen", table(ctx, DLOPEN)?)?;
            Ok(constants.into_value())
        })?,
    )?;
    object.set(
        "osUserInfo",
        Function::new(ctx, "osUserInfo", 0, |ctx, _args| {
            let uid = rustix::process::getuid().as_raw();
            let (username, homedir, shell) = password_entry(uid).ok_or_else(|| {
                ctx.throw_error("A system error occurred: uv_os_get_passwd returned ENOENT (no such file or directory)")
            })?;
            let info = Object::new(ctx)?;
            info.set("uid", uid)?;
            info.set("gid", rustix::process::getgid().as_raw())?;
            info.set("username", username)?;
            info.set("homedir", homedir)?;
            info.set("shell", shell)?;
            Ok(info.into_value())
        })?,
    )
}
