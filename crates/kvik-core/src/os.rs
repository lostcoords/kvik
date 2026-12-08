//! The errors of the operating system. A module of Node throws a [`SystemError`]: the `Error` of Node with the POSIX
//! name, the error number, the system call, and the paths.

use std::io;

use kvik_engine::{Ctx, IntoJs, Thrown, Value};
use rustix::io::Errno;

/// An error of the operating system that a module of Node throws: the `Error` of Node with the message
/// `ENOENT: no such file or directory, open 'a.txt'`, and `errno`, `code`, `syscall`, `path`, and `dest`, in the order
/// of Node.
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
}

impl<'js> IntoJs<'js> for SystemError {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let path = self.path.as_ref().map_or_default(|path| format!(" '{path}'"));
        let dest = self.dest.as_ref().map_or_default(|dest| format!(" -> '{dest}'"));
        let message = format!("{}: {}, {}{path}{dest}", self.code, self.description, self.syscall);
        let error = ctx.new_error(&message)?;
        error.set("errno", self.errno)?;
        error.set("code", self.code)?;
        error.set("syscall", self.syscall)?;
        if let Some(path) = self.path {
            error.set("path", path)?;
        }
        if let Some(dest) = self.dest {
            error.set("dest", dest)?;
        }
        Ok(error.into_value())
    }
}

impl SystemError {
    /// The error of `error` from the system call `syscall`, without paths. An error without a number takes the code of
    /// its kind.
    pub fn new(error: &io::Error, syscall: &'static str) -> Self {
        let errno = Errno::from_io_error(error).or_else(|| errno_of(error.kind()));
        Self::from_errno(errno.unwrap_or(Errno::IO), syscall)
    }

    /// The error of `errno` from the system call `syscall`, without paths. A number that libuv does not know is
    /// `UNKNOWN`.
    pub fn from_errno(errno: Errno, syscall: &'static str) -> Self {
        let (name, text) = ERRORS
            .iter()
            .find(|row| row.0 == errno)
            .map_or(("UNKNOWN", "unknown error"), |row| (row.1, row.2));
        Self {
            code: name,
            errno: -errno.raw_os_error(),
            description: text,
            syscall,
            path: None,
            dest: None,
        }
    }

    /// The error with `path` as the path of the call.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// The error with `dest` as the second path of the call.
    #[must_use]
    pub fn dest(mut self, dest: impl Into<String>) -> Self {
        self.dest = Some(dest.into());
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

/// The error number of an error of the kind `kind` without one, as Node names it.
fn errno_of(kind: io::ErrorKind) -> Option<Errno> {
    use io::ErrorKind;
    Some(match kind {
        ErrorKind::AddrInUse => Errno::ADDRINUSE,
        ErrorKind::AddrNotAvailable => Errno::ADDRNOTAVAIL,
        ErrorKind::ConnectionAborted => Errno::CONNABORTED,
        ErrorKind::ConnectionRefused => Errno::CONNREFUSED,
        ErrorKind::ConnectionReset => Errno::CONNRESET,
        ErrorKind::AlreadyExists => Errno::EXIST,
        ErrorKind::Interrupted => Errno::INTR,
        ErrorKind::InvalidInput => Errno::INVAL,
        ErrorKind::NotFound => Errno::NOENT,
        ErrorKind::OutOfMemory => Errno::NOMEM,
        ErrorKind::Unsupported => Errno::NOSYS,
        ErrorKind::NotConnected => Errno::NOTCONN,
        ErrorKind::BrokenPipe => Errno::PIPE,
        ErrorKind::TimedOut => Errno::TIMEDOUT,
        ErrorKind::PermissionDenied => Errno::ACCESS,
        ErrorKind::WouldBlock => Errno::AGAIN,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::io;

    use rustix::io::Errno;

    use super::SystemError;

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
}
