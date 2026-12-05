//! The errors of the operating system. A module of Node throws a [`SystemError`]: the POSIX name, the error number,
//! the system call, and the paths, as Node gives them. `kvik:net` and `kvik:process` reject with an [`OsError`], the
//! class of Deno. `kvik:internal/errors` turns each record into its error.

use std::io;

use rquickjs::IntoJs;
use rustix::io::Errno;

/// The record of an error of the operating system.
#[derive(Debug, IntoJs)]
pub struct OsError {
    /// The class of the error, such as `NotFound`, `TypeError`, or `Error`.
    pub name: &'static str,
    /// The POSIX name of the error, such as `ENOENT`, when it has one.
    pub code: Option<&'static str>,
    /// The text of the error, and the context that a caller adds.
    pub message: String,
}

impl OsError {
    /// The record of `error`, with the text of `error`, as in Deno.
    pub fn new(error: &io::Error) -> Self {
        Self {
            name: class(error),
            code: code(error),
            message: error.to_string(),
        }
    }

    /// The record of `error` with `context` after its text, as Deno names the operation and its path:
    /// `No such file or directory (os error 2): readfile 'a.txt'`.
    pub fn with_context(error: &io::Error, context: &str) -> Self {
        let mut record = Self::new(error);
        record.message = format!("{}: {context}", record.message);
        record
    }
}

/// The record of an error of the operating system that a module of Node throws. `kvik:internal/errors` makes the
/// error of Node from it: `ENOENT: no such file or directory, open 'a.txt'`, with `errno`, `code`, `syscall`, `path`,
/// and `dest`.
#[derive(Debug, IntoJs)]
pub struct SystemError {
    /// The POSIX name of the error, such as `ENOENT`.
    pub code: &'static str,
    /// The negative error number, as libuv gives it, such as -2.
    pub errno: i32,
    /// The text of libuv for the code, such as `no such file or directory`.
    pub description: &'static str,
    /// The system call, such as `open`.
    pub syscall: &'static str,
    /// The path of the call, when it has one.
    pub path: Option<String>,
    /// The second path of the call, such as the destination of a rename.
    pub dest: Option<String>,
}

impl SystemError {
    /// The record of `error` from the system call `syscall`, without paths.
    pub fn new(error: &io::Error, syscall: &'static str) -> Self {
        let code = code(error).unwrap_or("EIO");
        let errno = error
            .raw_os_error()
            .or_else(|| {
                NAMES
                    .iter()
                    .find(|(_, name)| *name == code)
                    .map(|(errno, _)| errno.raw_os_error())
            })
            .unwrap_or(0);
        Self {
            code,
            errno: -errno,
            description: description(code),
            syscall,
            path: None,
            dest: None,
        }
    }

    /// The record with `path` as the path of the call.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// The record with `dest` as the second path of the call.
    #[must_use]
    pub fn dest(mut self, dest: impl Into<String>) -> Self {
        self.dest = Some(dest.into());
        self
    }
}

/// The text of libuv for the POSIX name `code`, as `uv_strerror` gives it.
fn description(code: &str) -> &'static str {
    match code {
        "E2BIG" => "argument list too long",
        "EACCES" => "permission denied",
        "EADDRINUSE" => "address already in use",
        "EADDRNOTAVAIL" => "address not available",
        "EAFNOSUPPORT" => "address family not supported",
        "EAGAIN" | "EWOULDBLOCK" => "resource temporarily unavailable",
        "EALREADY" => "connection already in progress",
        "EBADF" => "bad file descriptor",
        "EBUSY" => "resource busy or locked",
        "ECANCELED" => "operation canceled",
        "ECONNABORTED" => "software caused connection abort",
        "ECONNREFUSED" => "connection refused",
        "ECONNRESET" => "connection reset by peer",
        "EEXIST" => "file already exists",
        "EFAULT" => "bad address in system call argument",
        "EFBIG" => "file too large",
        "EHOSTUNREACH" => "host is unreachable",
        "EINTR" => "interrupted system call",
        "EINVAL" => "invalid argument",
        "EISCONN" => "socket is already connected",
        "EISDIR" => "illegal operation on a directory",
        "ELOOP" => "too many symbolic links encountered",
        "EMFILE" => "too many open files",
        "EMLINK" => "too many links",
        "EMSGSIZE" => "message too long",
        "ENAMETOOLONG" => "name too long",
        "ENETUNREACH" => "network is unreachable",
        "ENFILE" => "file table overflow",
        "ENOBUFS" => "no buffer space available",
        "ENODEV" => "no such device",
        "ENOENT" => "no such file or directory",
        "ENOMEM" => "not enough memory",
        "ENOSPC" => "no space left on device",
        "ENOSYS" => "function not implemented",
        "ENOTCONN" => "socket is not connected",
        "ENOTDIR" => "not a directory",
        "ENOTEMPTY" => "directory not empty",
        "ENOTSOCK" => "socket operation on non-socket",
        "ENOTSUP" => "operation not supported on socket",
        "EPERM" => "operation not permitted",
        "EPIPE" => "broken pipe",
        "EROFS" => "read-only file system",
        "ESPIPE" => "invalid seek",
        "ESRCH" => "no such process",
        "ETIMEDOUT" => "connection timed out",
        "ETXTBSY" => "text file is busy",
        "EXDEV" => "cross-device link not permitted",
        _ => "i/o error",
    }
}

/// The POSIX name of each error number.
const NAMES: &[(Errno, &str)] = &[
    (Errno::TOOBIG, "E2BIG"),
    (Errno::ACCESS, "EACCES"),
    (Errno::ADDRINUSE, "EADDRINUSE"),
    (Errno::ADDRNOTAVAIL, "EADDRNOTAVAIL"),
    (Errno::AFNOSUPPORT, "EAFNOSUPPORT"),
    (Errno::AGAIN, "EAGAIN"),
    (Errno::ALREADY, "EALREADY"),
    (Errno::BADF, "EBADF"),
    (Errno::BUSY, "EBUSY"),
    (Errno::CANCELED, "ECANCELED"),
    (Errno::CONNABORTED, "ECONNABORTED"),
    (Errno::CONNREFUSED, "ECONNREFUSED"),
    (Errno::CONNRESET, "ECONNRESET"),
    (Errno::EXIST, "EEXIST"),
    (Errno::FAULT, "EFAULT"),
    (Errno::FBIG, "EFBIG"),
    (Errno::HOSTUNREACH, "EHOSTUNREACH"),
    (Errno::INTR, "EINTR"),
    (Errno::INVAL, "EINVAL"),
    (Errno::IO, "EIO"),
    (Errno::ISCONN, "EISCONN"),
    (Errno::ISDIR, "EISDIR"),
    (Errno::LOOP, "ELOOP"),
    (Errno::MFILE, "EMFILE"),
    (Errno::MLINK, "EMLINK"),
    (Errno::MSGSIZE, "EMSGSIZE"),
    (Errno::NAMETOOLONG, "ENAMETOOLONG"),
    (Errno::NETUNREACH, "ENETUNREACH"),
    (Errno::NFILE, "ENFILE"),
    (Errno::NOBUFS, "ENOBUFS"),
    (Errno::NODEV, "ENODEV"),
    (Errno::NOENT, "ENOENT"),
    (Errno::NOMEM, "ENOMEM"),
    (Errno::NOSPC, "ENOSPC"),
    (Errno::NOSYS, "ENOSYS"),
    (Errno::NOTCONN, "ENOTCONN"),
    (Errno::NOTDIR, "ENOTDIR"),
    (Errno::NOTEMPTY, "ENOTEMPTY"),
    (Errno::NOTSOCK, "ENOTSOCK"),
    (Errno::NOTSUP, "ENOTSUP"),
    (Errno::PERM, "EPERM"),
    (Errno::PIPE, "EPIPE"),
    (Errno::PROTONOSUPPORT, "EPROTONOSUPPORT"),
    (Errno::ROFS, "EROFS"),
    (Errno::SPIPE, "ESPIPE"),
    (Errno::SRCH, "ESRCH"),
    (Errno::TIMEDOUT, "ETIMEDOUT"),
    (Errno::TXTBSY, "ETXTBSY"),
    (Errno::XDEV, "EXDEV"),
    (Errno::SOCKTNOSUPPORT, "ESOCKTNOSUPPORT"),
];

/// The class that Deno gives to `error`.
fn class(error: &io::Error) -> &'static str {
    use io::ErrorKind;
    // External: `io::ErrorKind::FilesystemLoop` is unstable, so the error number decides it.
    if Errno::from_io_error(error) == Some(Errno::LOOP) {
        return "FilesystemLoop";
    }
    match error.kind() {
        ErrorKind::NotFound => "NotFound",
        ErrorKind::PermissionDenied => "PermissionDenied",
        ErrorKind::ConnectionRefused => "ConnectionRefused",
        ErrorKind::ConnectionReset => "ConnectionReset",
        ErrorKind::ConnectionAborted => "ConnectionAborted",
        ErrorKind::NotConnected => "NotConnected",
        ErrorKind::AddrInUse => "AddrInUse",
        ErrorKind::AddrNotAvailable => "AddrNotAvailable",
        ErrorKind::BrokenPipe => "BrokenPipe",
        ErrorKind::AlreadyExists => "AlreadyExists",
        ErrorKind::InvalidInput => "TypeError",
        ErrorKind::InvalidData => "InvalidData",
        ErrorKind::TimedOut => "TimedOut",
        ErrorKind::Interrupted => "Interrupted",
        ErrorKind::WriteZero => "WriteZero",
        ErrorKind::UnexpectedEof => "UnexpectedEof",
        ErrorKind::WouldBlock => "WouldBlock",
        ErrorKind::IsADirectory => "IsADirectory",
        ErrorKind::NetworkUnreachable => "NetworkUnreachable",
        ErrorKind::NotADirectory => "NotADirectory",
        _ => "Error",
    }
}

/// The POSIX name of `error`: the name of its error number, else the name of its kind, as Deno and Node give them.
fn code(error: &io::Error) -> Option<&'static str> {
    use io::ErrorKind;
    if let Some(errno) = Errno::from_io_error(error) {
        return NAMES.iter().find(|(known, _)| *known == errno).map(|(_, name)| *name);
    }
    match error.kind() {
        ErrorKind::AddrInUse => Some("EADDRINUSE"),
        ErrorKind::AddrNotAvailable => Some("EADDRNOTAVAIL"),
        ErrorKind::ConnectionAborted => Some("ECONNABORTED"),
        ErrorKind::ConnectionRefused => Some("ECONNREFUSED"),
        ErrorKind::ConnectionReset => Some("ECONNRESET"),
        ErrorKind::AlreadyExists => Some("EEXIST"),
        ErrorKind::Interrupted => Some("EINTR"),
        ErrorKind::InvalidInput => Some("EINVAL"),
        ErrorKind::NotFound => Some("ENOENT"),
        ErrorKind::OutOfMemory => Some("ENOMEM"),
        ErrorKind::Unsupported => Some("ENOSYS"),
        ErrorKind::NotConnected => Some("ENOTCONN"),
        ErrorKind::BrokenPipe => Some("EPIPE"),
        ErrorKind::TimedOut => Some("ETIMEDOUT"),
        ErrorKind::PermissionDenied => Some("EACCES"),
        ErrorKind::WouldBlock => Some("EWOULDBLOCK"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use rustix::io::Errno;

    use super::{OsError, SystemError};

    #[test]
    fn an_error_number_gives_the_class_the_code_and_the_text_of_deno() {
        let missing = OsError::with_context(&Errno::NOENT.into(), "readfile 'a.txt'");
        assert_eq!(missing.name, "NotFound");
        assert_eq!(missing.code, Some("ENOENT"));
        assert!(
            missing.message.ends_with("(os error 2): readfile 'a.txt'"),
            "{}",
            missing.message
        );

        let full = OsError::new(&Errno::NOTEMPTY.into());
        assert_eq!((full.name, full.code), ("Error", Some("ENOTEMPTY")));
        let looped = OsError::new(&Errno::LOOP.into());
        assert_eq!((looped.name, looped.code), ("FilesystemLoop", Some("ELOOP")));
        let invalid = OsError::new(&Errno::INVAL.into());
        assert_eq!((invalid.name, invalid.code), ("TypeError", Some("EINVAL")));
    }

    #[test]
    fn a_system_error_has_the_negative_number_and_the_text_of_libuv() {
        let missing = SystemError::new(&Errno::NOENT.into(), "open").path("a.txt");
        assert_eq!(
            (
                missing.code,
                missing.errno,
                missing.description,
                missing.path.as_deref()
            ),
            ("ENOENT", -2, "no such file or directory", Some("a.txt"))
        );

        let canceled = SystemError::new(&io::Error::new(io::ErrorKind::NotFound, "gone"), "stat");
        assert_eq!((canceled.code, canceled.errno), ("ENOENT", -2));
    }

    #[test]
    fn an_error_without_a_number_takes_the_code_of_its_kind() {
        let interrupted = OsError::new(&io::Error::new(io::ErrorKind::Interrupted, "operation canceled"));
        assert_eq!(interrupted.name, "Interrupted");
        assert_eq!(interrupted.code, Some("EINTR"));
        assert_eq!(interrupted.message, "operation canceled");

        let data = OsError::new(&io::Error::new(io::ErrorKind::InvalidData, "bad"));
        assert_eq!((data.name, data.code), ("InvalidData", None));
    }
}
