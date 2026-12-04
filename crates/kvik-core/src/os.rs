//! The errors of the operating system, as Deno gives them to JavaScript: the class of the `io::ErrorKind`, the POSIX
//! name of the error number as `code`, and the text of the error. A native rejects with an [`OsError`], and
//! `kvik:internal/errors` turns it into the instance of its class.

use std::io;

use rquickjs::IntoJs;
use rustix::io::Errno;

/// The record of an error of the operating system.
#[derive(Debug, Clone, PartialEq, Eq, IntoJs)]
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

/// The class that Deno gives to `error`.
fn class(error: &io::Error) -> &'static str {
    use io::ErrorKind;
    // `io::ErrorKind::FilesystemLoop` is not stable, so the error number decides it.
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

/// The POSIX name of `error`: the name of its error number, else the name of its kind, as Deno gives them.
fn code(error: &io::Error) -> Option<&'static str> {
    use io::ErrorKind;
    // The names of libuv, which Node and Deno give.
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
        (Errno::HOSTUNREACH, "EHOSTUNREACH"),
        (Errno::INVAL, "EINVAL"),
        (Errno::IO, "EIO"),
        (Errno::ISCONN, "EISCONN"),
        (Errno::ISDIR, "EISDIR"),
        (Errno::LOOP, "ELOOP"),
        (Errno::MFILE, "EMFILE"),
        (Errno::MSGSIZE, "EMSGSIZE"),
        (Errno::NAMETOOLONG, "ENAMETOOLONG"),
        (Errno::NETUNREACH, "ENETUNREACH"),
        (Errno::NOBUFS, "ENOBUFS"),
        (Errno::NOENT, "ENOENT"),
        (Errno::NOMEM, "ENOMEM"),
        (Errno::NOSPC, "ENOSPC"),
        (Errno::NOTCONN, "ENOTCONN"),
        (Errno::NOTDIR, "ENOTDIR"),
        (Errno::NOTEMPTY, "ENOTEMPTY"),
        (Errno::NOTSOCK, "ENOTSOCK"),
        (Errno::NOTSUP, "ENOTSUP"),
        (Errno::PERM, "EPERM"),
        (Errno::PIPE, "EPIPE"),
        (Errno::PROTONOSUPPORT, "EPROTONOSUPPORT"),
        (Errno::ROFS, "EROFS"),
        (Errno::TIMEDOUT, "ETIMEDOUT"),
        (Errno::XDEV, "EXDEV"),
        (Errno::SOCKTNOSUPPORT, "ESOCKTNOSUPPORT"),
    ];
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

    use super::OsError;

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
    fn an_error_without_a_number_takes_the_code_of_its_kind() {
        let interrupted = OsError::new(&io::Error::new(io::ErrorKind::Interrupted, "operation canceled"));
        assert_eq!(interrupted.name, "Interrupted");
        assert_eq!(interrupted.code, Some("EINTR"));
        assert_eq!(interrupted.message, "operation canceled");

        let data = OsError::new(&io::Error::new(io::ErrorKind::InvalidData, "bad"));
        assert_eq!((data.name, data.code), ("InvalidData", None));
    }
}
