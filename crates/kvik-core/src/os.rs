//! The errors of the operating system. A module of Node throws a [`SystemError`]: the POSIX name, the error number,
//! the system call, and the paths, as Node gives them. `kvik:net` and `kvik:process` reject with an [`OsError`], the
//! class of Deno. `kvik:internal/errors` turns each record into its error.

use std::io;

use kvik_engine::{Ctx, IntoJs, Object, Thrown, Value};
use rustix::io::Errno;

/// The record of an error of the operating system.
#[derive(Debug)]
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

impl<'js> IntoJs<'js> for OsError {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let record = Object::new(ctx)?;
        record.set("name", self.name)?;
        record.set("code", self.code)?;
        record.set("message", self.message)?;
        Ok(record.into_value())
    }
}

/// The error of Node that wraps a failure of the system, such as `ERR_FS_EISDIR` of `rm`: a `SystemError` of Node with
/// `info`, and the message `Path is a directory: rm returned EISDIR (is a directory) a`.
#[derive(Debug)]
pub struct Wrapper {
    /// The code of the error of Node, such as `ERR_FS_EISDIR`.
    pub code: &'static str,
    /// The start of its message, such as `Path is a directory`.
    pub text: &'static str,
}

impl<'js> IntoJs<'js> for Wrapper {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let record = Object::new(ctx)?;
        record.set("code", self.code)?;
        record.set("text", self.text)?;
        Ok(record.into_value())
    }
}

/// The record of an error of the operating system that a module of Node throws. `kvik:internal/errors` makes the
/// error of Node from it: `ENOENT: no such file or directory, open 'a.txt'`, with `errno`, `code`, `syscall`, `path`,
/// and `dest`.
#[derive(Debug)]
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
    /// The error of Node that wraps this failure, when there is one.
    pub wrapper: Option<Box<Wrapper>>,
}

impl<'js> IntoJs<'js> for SystemError {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let record = Object::new(ctx)?;
        record.set("code", self.code)?;
        record.set("errno", self.errno)?;
        record.set("description", self.description)?;
        record.set("syscall", self.syscall)?;
        record.set("path", self.path)?;
        record.set("dest", self.dest)?;
        record.set("wrapper", self.wrapper.map(|wrapper| *wrapper))?;
        Ok(record.into_value())
    }
}

impl SystemError {
    /// The record of `error` from the system call `syscall`, without paths. An error without a number takes the code of
    /// its kind.
    pub fn new(error: &io::Error, syscall: &'static str) -> Self {
        if let Some(errno) = Errno::from_io_error(error) {
            return Self::from_errno(errno, syscall);
        }
        let known = code(error).and_then(|name| ERRORS.iter().find(|row| row.1 == name));
        let (errno, name, text) = known.copied().unwrap_or((Errno::IO, "EIO", "i/o error"));
        Self::from_row(errno.raw_os_error(), name, text, syscall)
    }

    /// The record of `errno` from the system call `syscall`, without paths. A number that libuv does not know is
    /// `UNKNOWN`.
    pub fn from_errno(errno: Errno, syscall: &'static str) -> Self {
        let (name, text) = ERRORS
            .iter()
            .find(|row| row.0 == errno)
            .map_or(("UNKNOWN", "unknown error"), |row| (row.1, row.2));
        Self::from_row(errno.raw_os_error(), name, text, syscall)
    }

    fn from_row(errno: i32, code: &'static str, description: &'static str, syscall: &'static str) -> Self {
        Self {
            code,
            errno: -errno,
            description,
            syscall,
            path: None,
            dest: None,
            wrapper: None,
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

    /// The record that the error of Node `code` wraps, with a message that starts with `text`.
    #[must_use]
    pub fn wrapped(mut self, code: &'static str, text: &'static str) -> Self {
        self.wrapper = Some(Box::new(Wrapper { code, text }));
        self
    }
}

/// Each error of the system that libuv names: the number, the POSIX name, and the text of `uv_strerror`, as
/// `util.getSystemErrorMap()` of Node gives them.
const ERRORS: &[(Errno, &str, &str)] = &[
    (Errno::TOOBIG, "E2BIG", "argument list too long"),
    (Errno::ACCESS, "EACCES", "permission denied"),
    (Errno::ADDRINUSE, "EADDRINUSE", "address already in use"),
    (Errno::ADDRNOTAVAIL, "EADDRNOTAVAIL", "address not available"),
    (Errno::AFNOSUPPORT, "EAFNOSUPPORT", "address family not supported"),
    (Errno::AGAIN, "EAGAIN", "resource temporarily unavailable"),
    (Errno::ALREADY, "EALREADY", "connection already in progress"),
    (Errno::BADF, "EBADF", "bad file descriptor"),
    (Errno::BUSY, "EBUSY", "resource busy or locked"),
    (Errno::CANCELED, "ECANCELED", "operation canceled"),
    (Errno::CONNABORTED, "ECONNABORTED", "software caused connection abort"),
    (Errno::CONNREFUSED, "ECONNREFUSED", "connection refused"),
    (Errno::CONNRESET, "ECONNRESET", "connection reset by peer"),
    (Errno::DESTADDRREQ, "EDESTADDRREQ", "destination address required"),
    (Errno::EXIST, "EEXIST", "file already exists"),
    (Errno::FAULT, "EFAULT", "bad address in system call argument"),
    (Errno::FBIG, "EFBIG", "file too large"),
    (Errno::HOSTDOWN, "EHOSTDOWN", "host is down"),
    (Errno::HOSTUNREACH, "EHOSTUNREACH", "host is unreachable"),
    (Errno::ILSEQ, "EILSEQ", "illegal byte sequence"),
    (Errno::INTR, "EINTR", "interrupted system call"),
    (Errno::INVAL, "EINVAL", "invalid argument"),
    (Errno::IO, "EIO", "i/o error"),
    (Errno::ISCONN, "EISCONN", "socket is already connected"),
    (Errno::ISDIR, "EISDIR", "illegal operation on a directory"),
    (Errno::LOOP, "ELOOP", "too many symbolic links encountered"),
    (Errno::MFILE, "EMFILE", "too many open files"),
    (Errno::MLINK, "EMLINK", "too many links"),
    (Errno::MSGSIZE, "EMSGSIZE", "message too long"),
    (Errno::NAMETOOLONG, "ENAMETOOLONG", "name too long"),
    (Errno::NETDOWN, "ENETDOWN", "network is down"),
    (Errno::NETUNREACH, "ENETUNREACH", "network is unreachable"),
    (Errno::NFILE, "ENFILE", "file table overflow"),
    (Errno::NOBUFS, "ENOBUFS", "no buffer space available"),
    (Errno::NODATA, "ENODATA", "no data available"),
    (Errno::NODEV, "ENODEV", "no such device"),
    (Errno::NOENT, "ENOENT", "no such file or directory"),
    (Errno::NOEXEC, "ENOEXEC", "exec format error"),
    (Errno::NOMEM, "ENOMEM", "not enough memory"),
    (Errno::NOPROTOOPT, "ENOPROTOOPT", "protocol not available"),
    (Errno::NOSPC, "ENOSPC", "no space left on device"),
    (Errno::NOSYS, "ENOSYS", "function not implemented"),
    (Errno::NOTCONN, "ENOTCONN", "socket is not connected"),
    (Errno::NOTDIR, "ENOTDIR", "not a directory"),
    (Errno::NOTEMPTY, "ENOTEMPTY", "directory not empty"),
    (Errno::NOTSOCK, "ENOTSOCK", "socket operation on non-socket"),
    (Errno::NOTSUP, "ENOTSUP", "operation not supported on socket"),
    (Errno::NOTTY, "ENOTTY", "inappropriate ioctl for device"),
    (Errno::NXIO, "ENXIO", "no such device or address"),
    (Errno::OVERFLOW, "EOVERFLOW", "value too large for defined data type"),
    (Errno::PERM, "EPERM", "operation not permitted"),
    (Errno::PIPE, "EPIPE", "broken pipe"),
    (Errno::PROTO, "EPROTO", "protocol error"),
    (Errno::PROTONOSUPPORT, "EPROTONOSUPPORT", "protocol not supported"),
    (Errno::PROTOTYPE, "EPROTOTYPE", "protocol wrong type for socket"),
    (Errno::RANGE, "ERANGE", "result too large"),
    (Errno::ROFS, "EROFS", "read-only file system"),
    (
        Errno::SHUTDOWN,
        "ESHUTDOWN",
        "cannot send after transport endpoint shutdown",
    ),
    (Errno::SOCKTNOSUPPORT, "ESOCKTNOSUPPORT", "socket type not supported"),
    (Errno::SPIPE, "ESPIPE", "invalid seek"),
    (Errno::SRCH, "ESRCH", "no such process"),
    (Errno::TIMEDOUT, "ETIMEDOUT", "connection timed out"),
    (Errno::TXTBSY, "ETXTBSY", "text file is busy"),
    (Errno::XDEV, "EXDEV", "cross-device link not permitted"),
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
        return ERRORS.iter().find(|row| row.0 == errno).map(|row| row.1);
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
        ErrorKind::WouldBlock => Some("EAGAIN"),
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
    fn an_error_number_has_the_name_and_the_text_of_libuv_and_an_unknown_one_is_unknown() {
        for (errno, code, text) in [
            (Errno::NXIO, "ENXIO", "no such device or address"),
            (Errno::NOTTY, "ENOTTY", "inappropriate ioctl for device"),
            (Errno::OVERFLOW, "EOVERFLOW", "value too large for defined data type"),
            (Errno::RANGE, "ERANGE", "result too large"),
            (Errno::ILSEQ, "EILSEQ", "illegal byte sequence"),
        ] {
            let error = SystemError::from_errno(errno, "read");
            assert_eq!(
                (error.code, error.description, error.errno),
                (code, text, -errno.raw_os_error())
            );
        }
        assert_eq!(
            SystemError::from_errno(Errno::from_raw_os_error(9999), "read").code,
            "UNKNOWN"
        );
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
