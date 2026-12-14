//! The file operations of `kvik:internal/fs/native`, the native module of `node:fs`. Each operation has a sync
//! function, such as `stat`, and an async one, such as `statAsync`, which runs the same work on a blocking thread of
//! tokio and gives a promise. A failure throws, or rejects with, a [`SystemError`] that names the system call and the
//! paths as Node does.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::os::fd::{BorrowedFd, IntoRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use kvik_core::engine::{Class, Ctx, Function, Instance, IntoJs, Object, Promise, Thrown, Value};
use kvik_core::native::{reject, spawn_blocking};
use kvik_core::os::SystemError;
use rustix::fs::{AtFlags, Mode, OFlags, Stat, Timespec, Timestamps};
use rustix::io::Errno;

/// The result of the work of an operation.
type Done<T> = Result<T, SystemError>;

/// Turn the result of `work` into a JavaScript value, or throw its system error.
fn finish<'js, T: IntoJs<'js>>(ctx: Ctx<'js>, done: Done<T>) -> Result<Value<'js>, Thrown> {
    done.map_err(|error| reject(ctx, error))?.into_js(ctx)
}

/// Add the sync function `$name` and the async function `$name` + `Async` for each operation: both run `$body` with
/// the arguments.
macro_rules! operations {
    ($ctx:ident, $object:ident; $(($name:literal, $length:literal) => |$($index:literal => $argument:ident: $type:ty),*| $body:expr;)*) => {
        $(
            $object.set(
                $name,
                Function::new($ctx, $name, $length, |ctx, args| {
                    $(let $argument = args.get::<$type>($index)?;)*
                    finish(ctx, $body)
                })?,
            )?;
            $object.set(
                concat!($name, "Async"),
                Function::new($ctx, concat!($name, "Async"), $length, |ctx, args| {
                    $(let $argument = args.get::<$type>($index)?;)*
                    spawn_blocking(ctx, move || $body, |ctx, done| finish(ctx, done)).map(Promise::into_value)
                })?,
            )?;
        )*
    };
}

/// Add the file operations and `constants` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    operations! { ctx, object;
        ("access", 2) => |0 => path: String, 1 => mode: u32| access(&path, mode);
        ("stat", 2) => |0 => path: String, 1 => follow: bool| stat(&path, follow);
        ("fstat", 1) => |0 => fd: RawFd| {
            on_fd(fd, "fstat", |fd| rustix::fs::fstat(fd)).map(|stat| facts(&stat))
        };
        ("readFile", 3) => |0 => path: String, 1 => flags: i32, 2 => named: bool| read_file(&path, flags, named);
        ("readFd", 3) => |0 => fd: RawFd, 1 => length: Option<usize>, 2 => position: Option<u64>| read_fd(fd, length, position);
        ("writeFile", 5) => |0 => path: String, 1 => data: Vec<u8>, 2 => flags: i32, 3 => mode: u32, 4 => flush: bool| {
            write_file(&path, &data, flags, mode, flush)
        };
        ("writeFd", 3) => |0 => fd: RawFd, 1 => data: Vec<u8>, 2 => position: Option<u64>| write_fd(fd, &data, position);
        ("open", 3) => |0 => path: String, 1 => flags: i32, 2 => mode: u32| open_file(&path, flags, mode).map(IntoRawFd::into_raw_fd);
        ("close", 1) => |0 => fd: RawFd| close(fd);
        ("fsync", 1) => |0 => fd: RawFd| on_fd(fd, "fsync", |fd| rustix::fs::fsync(fd));
        ("ftruncate", 2) => |0 => fd: RawFd, 1 => length: u64| on_fd(fd, "ftruncate", |fd| rustix::fs::ftruncate(fd, length));
        ("fchmod", 2) => |0 => fd: RawFd, 1 => mode: u32| on_fd(fd, "fchmod", |fd| rustix::fs::fchmod(fd, permissions(mode)));
        ("truncate", 2) => |0 => path: String, 1 => length: u64| truncate(&path, length);
        ("readdir", 2) => |0 => path: String, 1 => recursive: bool| read_dir(&path, recursive);
        ("mkdir", 3) => |0 => path: String, 1 => recursive: bool, 2 => mode: u32| make_dir(&path, recursive, mode);
        ("rmdir", 1) => |0 => path: String| fs::remove_dir(&path).map_err(|error| failure(&error, "rmdir", &path));
        ("unlink", 1) => |0 => path: String| fs::remove_file(&path).map_err(|error| failure(&error, "unlink", &path));
        ("rm", 3) => |0 => path: String, 1 => recursive: bool, 2 => force: bool| remove(&path, recursive, force);
        ("rename", 2) => |0 => source: String, 1 => destination: String| {
            fs::rename(&source, &destination).map_err(|error| failure(&error, "rename", &source).dest(destination))
        };
        ("copyFile", 3) => |0 => source: String, 1 => destination: String, 2 => exclusive: bool| copy_file(&source, &destination, exclusive);
        ("realpath", 2) => |0 => path: String, 1 => native: bool| real_path(&path, native);
        ("readlink", 1) => |0 => path: String| {
            fs::read_link(&path).map(text).map_err(|error| failure(&error, "readlink", &path))
        };
        ("symlink", 2) => |0 => target: String, 1 => path: String| {
            std::os::unix::fs::symlink(&target, &path).map_err(|error| failure(&error, "symlink", &target).dest(path))
        };
        ("link", 2) => |0 => existing: String, 1 => path: String| {
            fs::hard_link(&existing, &path).map_err(|error| failure(&error, "link", &existing).dest(path))
        };
        ("chmod", 2) => |0 => path: String, 1 => mode: u32| {
            rustix::fs::chmod(&path, permissions(mode)).map_err(|errno| path_failure(errno, "chmod", &path))
        };
        ("chown", 4) => |0 => path: String, 1 => uid: i64, 2 => gid: i64, 3 => follow: bool| change_owner(&path, uid, gid, follow);
        ("utimes", 4) => |0 => path: String, 1 => atime: f64, 2 => mtime: f64, 3 => follow: bool| set_times(&path, atime, mtime, follow);
        ("futimes", 3) => |0 => fd: RawFd, 1 => atime: f64, 2 => mtime: f64| {
            on_fd(fd, "futime", |fd| rustix::fs::futimens(fd, &timestamps(atime, mtime)))
        };
        ("mkdtemp", 1) => |0 => prefix: String| make_temporary_dir(&prefix);
    }
    add_dir(ctx, object)?;
    object.set("constants", Function::new(ctx, "constants", 0, constants)?)?;
    object.set(
        "exists",
        Function::new(ctx, "exists", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            rustix::fs::access(path.as_str(), rustix::fs::Access::EXISTS)
                .is_ok()
                .into_js(ctx)
        })?,
    )?;
    Ok(())
}

/// The error of `error` from `syscall` on `path`.
fn failure(error: &io::Error, syscall: &'static str, path: &str) -> SystemError {
    SystemError::new(error, syscall).path(path)
}

/// The error of `errno` from `syscall` on `path`.
fn path_failure(errno: Errno, syscall: &'static str, path: &str) -> SystemError {
    SystemError::from_errno(errno, syscall).path(path)
}

/// The text of `path`. A part that is not UTF-8 becomes U+FFFD.
#[expect(clippy::needless_pass_by_value, reason = "a map of a result gives the path by value")]
fn text(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

/// The permission bits of `mode`, without the bits of the file type.
fn permissions(mode: u32) -> Mode {
    Mode::from_bits_truncate(rustix::fs::RawMode::try_from(mode & 0o7777).unwrap_or_default())
}

/// The file descriptor `fd` that the script gives, as Node takes it.
fn borrow(fd: RawFd) -> rustix::io::Result<BorrowedFd<'static>> {
    if fd < 0 {
        return Err(Errno::BADF);
    }
    #[expect(unsafe_code, reason = "a script names a file descriptor by its number, as in Node")]
    // SAFETY: the script owns its descriptors, as in Node. A number that names no open descriptor makes each call fail
    // with EBADF, and the borrow never closes the descriptor.
    Ok(unsafe { BorrowedFd::borrow_raw(fd) })
}

/// Run `call` on `fd`. A failure is an error of `syscall` without a path.
fn on_fd<T>(fd: RawFd, syscall: &'static str, call: impl FnOnce(BorrowedFd<'_>) -> rustix::io::Result<T>) -> Done<T> {
    borrow(fd)
        .and_then(call)
        .map_err(|errno| SystemError::from_errno(errno, syscall))
}

/// The bits of `access(2)` by the names of Node. Each Unix gives them the same values.
const ACCESS: [(&str, u32, rustix::fs::Access); 3] = [
    ("R_OK", 4, rustix::fs::Access::READ_OK),
    ("W_OK", 2, rustix::fs::Access::WRITE_OK),
    ("X_OK", 1, rustix::fs::Access::EXEC_OK),
];

/// `access(path, mode)`: check that the process can reach `path` with the bits of `mode`, such as `R_OK`.
fn access(path: &str, mode: u32) -> Done<()> {
    let wanted = ACCESS
        .into_iter()
        .filter(|(_, bit, _)| mode & bit != 0)
        .fold(rustix::fs::Access::EXISTS, |all, (_, _, flag)| all | flag);
    rustix::fs::access(path, wanted).map_err(|errno| path_failure(errno, "access", path))
}

/// The facts of a path, which `node:fs` makes a `Stats` of. Each time is in milliseconds since the epoch.
type Facts = Vec<f64>;

/// The milliseconds of `seconds` and `nanoseconds`.
fn milliseconds(seconds: f64, nanoseconds: f64) -> f64 {
    seconds * 1000.0 + nanoseconds / 1_000_000.0
}

/// Make the facts of `stat` in the order that `node:fs` gives them.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_lossless,
    reason = "each field is a number in JavaScript, as in Node, and its type depends on the system: a cast is lossless on one system and not on another"
)]
fn facts(stat: &Stat) -> Facts {
    #[cfg(target_vendor = "apple")]
    let birthtime_ms = milliseconds(stat.st_birthtime as f64, stat.st_birthtime_nsec as f64);
    #[cfg(not(target_vendor = "apple"))]
    let birthtime_ms = milliseconds(stat.st_ctime as f64, stat.st_ctime_nsec as f64);
    vec![
        stat.st_dev as f64,
        stat.st_mode as f64,
        stat.st_nlink as f64,
        stat.st_uid as f64,
        stat.st_gid as f64,
        stat.st_rdev as f64,
        stat.st_blksize as f64,
        stat.st_ino as f64,
        stat.st_size as f64,
        stat.st_blocks as f64,
        milliseconds(stat.st_atime as f64, stat.st_atime_nsec as f64),
        milliseconds(stat.st_mtime as f64, stat.st_mtime_nsec as f64),
        milliseconds(stat.st_ctime as f64, stat.st_ctime_nsec as f64),
        birthtime_ms,
    ]
}

/// `stat(path, follow)`: the facts of `path`, of the target of a link when `follow`.
fn stat(path: &str, follow: bool) -> Done<Facts> {
    let (stat, syscall) = if follow {
        (rustix::fs::stat(path), "stat")
    } else {
        (rustix::fs::lstat(path), "lstat")
    };
    stat.map(|stat| facts(&stat))
        .map_err(|errno| path_failure(errno, syscall, path))
}

/// Open `path` with the bits `flags` of `open(2)` and the permissions `mode` of a new file.
fn open_file(path: &str, flags: i32, mode: u32) -> Done<File> {
    rustix::fs::open(
        path,
        OFlags::from_bits_retain(flags.cast_unsigned()) | OFlags::CLOEXEC,
        permissions(mode),
    )
    .map(File::from)
    .map_err(|errno| path_failure(errno, "open", path))
}

/// `close(fd)`: close the file descriptor `fd`.
fn close(fd: RawFd) -> Done<()> {
    on_fd(fd, "close", |fd| rustix::io::fcntl_getfd(fd))?;
    #[expect(unsafe_code, reason = "a script closes its file descriptor by number, as in Node")]
    // SAFETY: the descriptor is open, and the script owns it, as in Node.
    unsafe {
        rustix::io::close(fd);
    }
    Ok(())
}

/// `readFile(path, flags, named)`: the bytes of the file at `path`, from its position to its end. A failed read names
/// the path when `named` is set, as the async `readFile` of Node does.
fn read_file(path: &str, flags: i32, named: bool) -> Done<Vec<u8>> {
    let mut bytes = Vec::new();
    io::Read::read_to_end(&mut &open_file(path, flags, 0o666)?, &mut bytes).map_err(|error| {
        let failure = SystemError::new(&error, "read");
        if named { failure.path(path) } else { failure }
    })?;
    Ok(bytes)
}

/// `readFd(fd, length, position)`: at most `length` bytes of `fd` from `position`, or from its position. Without
/// `length`, every byte to the end.
fn read_fd(fd: RawFd, length: Option<usize>, position: Option<u64>) -> Done<Vec<u8>> {
    let fail = |errno| SystemError::from_errno(errno, "read");
    let fd = borrow(fd).map_err(fail)?;
    let Some(length) = length else {
        let (mut bytes, mut chunk) = (Vec::new(), vec![0; 65_536]);
        loop {
            match rustix::io::read(fd, &mut chunk) {
                Ok(0) => return Ok(bytes),
                Ok(count) => bytes.extend_from_slice(&chunk[..count]),
                Err(Errno::INTR) => {}
                Err(errno) => return Err(fail(errno)),
            }
        }
    };
    let mut bytes = vec![0; length];
    let read = match position {
        Some(position) => rustix::io::pread(fd, &mut bytes, position),
        None => rustix::io::read(fd, &mut bytes),
    }
    .map_err(fail)?;
    bytes.truncate(read);
    Ok(bytes)
}

/// `writeFile(path, data, flags, mode, flush)`: write each byte of `data` to the file at `path`, and with `flush` force
/// it to the disk.
fn write_file(path: &str, data: &[u8], flags: i32, mode: u32, flush: bool) -> Done<()> {
    let mut file = open_file(path, flags, mode)?;
    file.write_all(data)
        .map_err(|error| SystemError::new(&error, "write"))?;
    if flush {
        file.sync_all().map_err(|error| SystemError::new(&error, "fsync"))?;
    }
    Ok(())
}

/// `writeFd(fd, data, position)`: write `data` to `fd` at `position`, or at its position, with one call, and give the
/// count of the written bytes.
fn write_fd(fd: RawFd, data: &[u8], position: Option<u64>) -> Done<usize> {
    on_fd(fd, "write", |fd| match position {
        Some(position) => rustix::io::pwrite(fd, data, position),
        None => rustix::io::write(fd, data),
    })
}

/// `truncate(path, length)`: cut or grow the file at `path` to `length` bytes.
fn truncate(path: &str, length: u64) -> Done<()> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| failure(&error, "open", path))?;
    file.set_len(length)
        .map_err(|error| SystemError::new(&error, "ftruncate"))
}

/// The `UV_DIRENT_*` number of `kind`: 1 file, 2 directory, 3 link, 4 FIFO, 5 socket, 6 character device, 7 block
/// device, 0 unknown.
fn kind_number(kind: fs::FileType) -> u8 {
    use std::os::unix::fs::FileTypeExt;
    if kind.is_file() {
        1
    } else if kind.is_dir() {
        2
    } else if kind.is_symlink() {
        3
    } else if kind.is_fifo() {
        4
    } else if kind.is_socket() {
        5
    } else if kind.is_char_device() {
        6
    } else if kind.is_block_device() {
        7
    } else {
        0
    }
}

/// `readdir(path, recursive)`: the entries of the directory at `path`, by the bytes of their names, as libuv sorts
/// them. A recursive call goes on with the directories in breadth-first order, as Node does.
fn read_dir(path: &str, recursive: bool) -> Done<Vec<String>> {
    let mut entries = Vec::new();
    let mut folders = VecDeque::from([path.to_owned()]);
    while let Some(folder) = folders.pop_front() {
        let fail = |error: io::Error| failure(&error, "scandir", &folder);
        let mut found = Vec::new();
        for entry in fs::read_dir(&folder).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            found.push((entry.file_name(), entry.file_type().map_or(0, kind_number)));
        }
        found.sort_by(|first, second| first.0.as_encoded_bytes().cmp(second.0.as_encoded_bytes()));
        for (name, kind) in found {
            let name = name.to_string_lossy().into_owned();
            if recursive && kind == 2 {
                folders.push_back(if folder.ends_with('/') {
                    format!("{folder}{name}")
                } else {
                    format!("{folder}/{name}")
                });
            }
            entries.extend([folder.clone(), name, kind.to_string()]);
        }
    }
    Ok(entries)
}

/// An open directory of `opendir`. A close, or the drop of the object, closes its descriptor.
struct DirHandle {
    /// The entries not read yet, or `None` after a close.
    entries: Arc<Mutex<Option<fs::ReadDir>>>,
}

impl Class for DirHandle {
    const NAME: &'static str = "DirHandle";
}

/// The open directory at `path`. A failure names the path when `named`, as the async form of Node does.
fn open_dir(path: &str, named: bool) -> Done<fs::ReadDir> {
    fs::read_dir(path).map_err(|error| {
        let failure = SystemError::new(&error, "opendir");
        if named { failure.path(path) } else { failure }
    })
}

/// Up to `count` entries of `entries`, as a flat list of name and `UV_DIRENT_*` number, in the order of the system, or
/// `None` at the end.
fn read_entries(entries: &Mutex<Option<fs::ReadDir>>, count: usize) -> Done<Option<Vec<String>>> {
    let mut entries = entries.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(entries) = entries.as_mut() else {
        return Ok(None);
    };
    let mut found = Vec::new();
    for entry in entries.take(count) {
        let entry = entry.map_err(|error| SystemError::new(&error, "scandir"))?;
        let kind = entry.file_type().map_or(0, kind_number);
        found.extend([entry.file_name().to_string_lossy().into_owned(), kind.to_string()]);
    }
    Ok((!found.is_empty()).then_some(found))
}

/// The `DirHandle` object of an opened directory, or throw its system error.
fn dir_handle(ctx: Ctx<'_>, done: Done<fs::ReadDir>) -> Result<Value<'_>, Thrown> {
    let entries = done.map_err(|error| reject(ctx, error))?;
    let entries = Arc::new(Mutex::new(Some(entries)));
    Instance::new(ctx, DirHandle { entries })?.into_js(ctx)
}

/// Add `opendir`, `dirRead`, their async forms, and `dirClose` to `object`.
fn add_dir<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "opendir",
        Function::new(ctx, "opendir", 1, |ctx, args| {
            dir_handle(ctx, open_dir(&args.get::<String>(0)?, false))
        })?,
    )?;
    object.set(
        "opendirAsync",
        Function::new(ctx, "opendirAsync", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            spawn_blocking(ctx, move || open_dir(&path, true), dir_handle).map(Promise::into_value)
        })?,
    )?;
    object.set(
        "dirRead",
        Function::new(ctx, "dirRead", 2, |ctx, args| {
            let dir = args.get::<Instance<'_, DirHandle>>(0)?;
            finish(ctx, read_entries(&dir.data().entries, args.get::<usize>(1)?))
        })?,
    )?;
    object.set(
        "dirReadAsync",
        Function::new(ctx, "dirReadAsync", 2, |ctx, args| {
            let entries = Arc::clone(&args.get::<Instance<'_, DirHandle>>(0)?.data().entries);
            let count = args.get::<usize>(1)?;
            spawn_blocking(
                ctx,
                move || read_entries(&entries, count),
                |ctx, done| finish(ctx, done),
            )
            .map(Promise::into_value)
        })?,
    )?;
    object.set(
        "dirClose",
        Function::new(ctx, "dirClose", 1, |ctx, args| {
            let dir = args.get::<Instance<'_, DirHandle>>(0)?;
            drop(dir.data().entries.lock().unwrap_or_else(PoisonError::into_inner).take());
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// `mkdir(path, recursive, mode)`: create the directory at `path`. A recursive call also creates the missing parents,
/// and gives the first directory that it created, or `undefined` when the directory existed.
fn make_dir(path: &str, recursive: bool, mode: u32) -> Done<Option<String>> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(recursive).mode(mode);
    let first = if recursive {
        Path::new(path)
            .ancestors()
            .take_while(|ancestor| !ancestor.as_os_str().is_empty() && fs::symlink_metadata(ancestor).is_err())
            .last()
            .map(|missing| text(missing.to_path_buf()))
    } else {
        None
    };
    builder.create(path).map_err(|error| failure(&error, "mkdir", path))?;
    Ok(first)
}

/// `rm(path, recursive, force)`: remove the file or the link at `path`, or the directory and its entries with
/// `recursive`. A directory without `recursive` is the `ERR_FS_EISDIR` of Node, and a missing path is no failure with
/// `force`.
fn remove(path: &str, recursive: bool, force: bool) -> Done<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if force && error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(failure(&error, "lstat", path)),
    };
    if metadata.is_dir() && !recursive {
        return Err(path_failure(Errno::ISDIR, "rm", path));
    }
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
    .map_err(|error| failure(&error, "rm", path))
}

/// `copyFile(source, destination, exclusive)`: copy the file at `source` to `destination`, as libuv does: copying a
/// file onto itself changes nothing, and an `exclusive` copy fails when `destination` exists.
fn copy_file(source: &str, destination: &str, exclusive: bool) -> Done<()> {
    let fail = |error: io::Error| failure(&error, "copyfile", source).dest(destination);
    let mut from = File::open(source).map_err(fail)?;
    let facts = from.metadata().map_err(fail)?;
    let mut to = OpenOptions::new()
        .write(true)
        .create(true)
        .create_new(exclusive)
        .mode(facts.mode())
        .open(destination)
        .map_err(fail)?;
    let target = to.metadata().map_err(fail)?;
    if (target.dev(), target.ino()) == (facts.dev(), facts.ino()) {
        return Ok(());
    }
    to.set_len(0).map_err(fail)?;
    to.set_permissions(facts.permissions()).map_err(fail)?;
    io::copy(&mut from, &mut to).map(drop).map_err(fail)
}

/// `realpath(path, native)`: the absolute path of `path` without links, `.`, and `..`. The `native` form is
/// `realpath(3)`, and a failure names `realpath` and `path`. The other form is the `realpath` of Node, which first
/// removes each `..` with the part before it, and in a failure names `lstat` or `stat` and the first part of the path
/// that it cannot read.
fn real_path(path: &str, native: bool) -> Done<String> {
    if native {
        return fs::canonicalize(path)
            .map(text)
            .map_err(|error| failure(&error, "realpath", path));
    }
    let mut target = PathBuf::new();
    for part in std::path::absolute(path).unwrap_or_else(|_| path.into()).components() {
        match part {
            Component::ParentDir => {
                target.pop();
            }
            Component::CurDir => {}
            _ => target.push(part),
        }
    }
    let error = match fs::canonicalize(&target) {
        Ok(real) => return Ok(text(real)),
        Err(error) => error,
    };
    let mut resolved = PathBuf::new();
    for part in target.components() {
        resolved.push(part);
        match fs::symlink_metadata(&resolved) {
            Err(error) => return Err(failure(&error, "lstat", &text(resolved))),
            Ok(metadata) if metadata.is_symlink() => match fs::canonicalize(&resolved) {
                Ok(real) => resolved = real,
                Err(error) => return Err(failure(&error, "stat", &text(resolved))),
            },
            Ok(_) => {}
        }
    }
    Err(failure(&error, "lstat", &text(resolved)))
}

/// `chown(path, uid, gid, follow)`: give the file at `path` the owner `uid` and the group `gid`, of the target of a
/// link when `follow`. A number below 0 leaves the owner or the group as it is.
fn change_owner(path: &str, uid: i64, gid: i64, follow: bool) -> Done<()> {
    let known = |id: i64| u32::try_from(id).ok().filter(|id| *id != u32::MAX);
    let owner = known(uid).map(rustix::fs::Uid::from_raw);
    let group = known(gid).map(rustix::fs::Gid::from_raw);
    let flags = if follow {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    rustix::fs::chownat(rustix::fs::CWD, path, owner, group, flags)
        .map_err(|errno| path_failure(errno, if follow { "chown" } else { "lchown" }, path))
}

/// The time of `seconds`, a number of seconds since the epoch.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a time in seconds fits an i64, and the nanoseconds fit an i64"
)]
fn timespec(seconds: f64) -> Timespec {
    let whole = seconds.floor();
    Timespec {
        tv_sec: whole as i64,
        tv_nsec: ((seconds - whole) * 1e9) as _,
    }
}

/// The access time `atime` and the change time `mtime`, in seconds since the epoch.
fn timestamps(atime: f64, mtime: f64) -> Timestamps {
    Timestamps {
        last_access: timespec(atime),
        last_modification: timespec(mtime),
    }
}

/// `utimes(path, atime, mtime, follow)`: set the times of the file at `path`, in seconds since the epoch, of the target
/// of a link when `follow`.
fn set_times(path: &str, atime: f64, mtime: f64, follow: bool) -> Done<()> {
    let flags = if follow {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    rustix::fs::utimensat(rustix::fs::CWD, path, &timestamps(atime, mtime), flags)
        .map_err(|errno| path_failure(errno, if follow { "utime" } else { "lutime" }, path))
}

/// `mkdtemp(prefix)`: create a directory with `prefix` and 6 random characters, and give its path.
fn make_temporary_dir(prefix: &str) -> Done<String> {
    const CHARACTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let template = format!("{prefix}XXXXXX");
    let random = RandomState::new();
    for attempt in 0..100_u64 {
        let mut seed = random.hash_one(attempt);
        let mut path = String::from(prefix);
        for _ in 0..6 {
            path.push(char::from(CHARACTERS[(seed % 62) as usize]));
            seed /= 62;
        }
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failure(&error, "mkdtemp", &template)),
        }
    }
    Err(path_failure(Errno::EXIST, "mkdtemp", &template))
}

/// `constants()`: the flags of `open(2)` and the bits of `access(2)` on this system, by the names of Node.
fn constants<'js>(ctx: Ctx<'js>, _args: &kvik_core::engine::Args<'_, 'js>) -> Result<Value<'js>, Thrown> {
    let object = Object::new(ctx)?;
    let flags = [
        ("O_RDONLY", OFlags::RDONLY),
        ("O_WRONLY", OFlags::WRONLY),
        ("O_RDWR", OFlags::RDWR),
        ("O_CREAT", OFlags::CREATE),
        ("O_EXCL", OFlags::EXCL),
        ("O_NOCTTY", OFlags::NOCTTY),
        ("O_TRUNC", OFlags::TRUNC),
        ("O_APPEND", OFlags::APPEND),
        ("O_DIRECTORY", OFlags::DIRECTORY),
        ("O_NOFOLLOW", OFlags::NOFOLLOW),
        ("O_SYNC", OFlags::SYNC),
        ("O_DSYNC", OFlags::DSYNC),
        ("O_NONBLOCK", OFlags::NONBLOCK),
    ];
    for (name, flag) in flags {
        object.set(name, flag.bits())?;
    }
    object.set("F_OK", 0)?;
    for (name, bit, _) in ACCESS {
        object.set(name, bit)?;
    }
    #[cfg(target_vendor = "apple")]
    object.set("O_SYMLINK", 0x20_0000_u32)?;
    Ok(object.into_value())
}

#[cfg(test)]
mod tests {
    use super::{make_dir, make_temporary_dir, read_dir};

    #[test]
    fn a_recursive_mkdir_gives_the_first_directory_that_it_created() {
        let folder = kvik_core::testing::folder("a_recursive_mkdir_gives_the_first_directory_that_it_created");
        let path = folder.join("a/b/c");
        let first = make_dir(path.to_str().unwrap(), true, 0o777).unwrap();
        assert_eq!(first.as_deref(), folder.join("a").to_str());
        assert_eq!(make_dir(path.to_str().unwrap(), true, 0o777).unwrap(), None);
    }

    #[test]
    fn readdir_sorts_by_the_bytes_of_the_names() {
        let folder = kvik_core::testing::folder("readdir_sorts_by_the_bytes_of_the_names");
        for name in ["b", "a", "_", "é", "10", "9"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let names: Vec<String> = read_dir(folder.to_str().unwrap(), false)
            .unwrap()
            .into_iter()
            .skip(1)
            .step_by(3)
            .collect();
        assert_eq!(names, ["10", "9", "_", "a", "b", "é"]);
    }

    #[test]
    fn mkdtemp_adds_six_characters_and_a_missing_folder_names_the_template() {
        let folder = kvik_core::testing::folder("mkdtemp_adds_six_characters");
        let prefix = folder.join("x-");
        let path = make_temporary_dir(prefix.to_str().unwrap()).unwrap();
        assert_eq!(path.len(), prefix.to_str().unwrap().len() + 6);
        assert!(std::path::Path::new(&path).is_dir());

        let missing = folder.join("no/x-");
        let error = make_temporary_dir(missing.to_str().unwrap()).unwrap_err();
        assert_eq!((error.code, error.syscall), ("ENOENT", "mkdtemp"));
        assert!(error.path.unwrap().ends_with("no/x-XXXXXX"));
    }
}
