//! The file operations of `kvik:internal/fs/native`, the native module of `node:fs`. Each operation has a sync
//! function, such as `stat`, and an async one, such as `statAsync`, which runs the same work on a blocking thread of
//! tokio and gives a promise. A failure throws, or rejects with, a [`SystemError`] that names the system call and the
//! paths as Node does.

use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::os::fd::{BorrowedFd, IntoRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rquickjs::{Ctx, FromJs, Function, IntoJs, Object, Promise, TypedArray, Value};
use rustix::fs::{AtFlags, Mode, OFlags, Timespec, Timestamps};

use kvik_core::bytes::Bytes;
use kvik_core::error::{ErrorClass, throw};
use kvik_core::native::reject;
use kvik_core::os::SystemError;

/// The result of the work of an operation.
type Done<T> = Result<T, SystemError>;

/// Bytes that JavaScript gives as a `Uint8Array`, copied out of the engine.
struct Data(Vec<u8>);

impl<'js> FromJs<'js> for Data {
    fn from_js(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Self> {
        let array = TypedArray::<u8>::from_js(ctx, value)?;
        Ok(Self(kvik_core::bytes::copy(&array)?))
    }
}

/// Throw the record of `done` when it failed.
fn finish<T>(ctx: &Ctx<'_>, done: Done<T>) -> rquickjs::Result<T> {
    done.map_err(|error| reject(ctx, error))
}

/// Run `work` on a blocking thread, and give the promise of its value.
fn blocking<'js, T: IntoJs<'js> + Send + 'static>(
    ctx: &Ctx<'js>,
    work: impl FnOnce() -> Done<T> + Send + 'static,
) -> rquickjs::Result<Promise<'js>> {
    let ctx2 = ctx.clone();
    Promise::wrap_future(ctx, async move {
        match tokio::task::spawn_blocking(work).await {
            Ok(done) => finish(&ctx2, done),
            Err(error) => Err(throw(
                &ctx2,
                ErrorClass::Error,
                &format!("the file operation failed: {error}"),
            )),
        }
    })
}

/// Add the sync function `$name` and the async function `$name` + `Async` for each operation: both run `$body` with
/// the arguments.
macro_rules! operations {
    ($ctx:ident, $object:ident; $($name:literal => |$($argument:ident: $type:ty),*| $body:expr;)*) => {
        $(
            $object.set(
                $name,
                Function::new($ctx.clone(), |ctx: Ctx<'js>, $($argument: $type),*| finish(&ctx, $body))?,
            )?;
            $object.set(
                concat!($name, "Async"),
                Function::new($ctx.clone(), |ctx: Ctx<'js>, $($argument: $type),*| {
                    blocking(&ctx, move || $body)
                })?,
            )?;
        )*
    };
}

/// Add the file operations and `constants` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    operations! { ctx, object;
        "access" => |path: String, mode: u32| access(&path, mode);
        "stat" => |path: String, follow: bool| stat(&path, follow);
        "fstat" => |fd: RawFd| fstat(fd);
        "readFile" => |path: String, flags: u32| read_file(&path, flags);
        "readFd" => |fd: RawFd, length: Option<usize>, position: Option<u64>| read_fd(fd, length, position);
        "writeFile" => |path: String, data: Data, flags: u32, mode: u32| write_file(&path, &data.0, flags, mode);
        "writeFd" => |fd: RawFd, data: Data, position: Option<u64>| write_fd(fd, &data.0, position);
        "open" => |path: String, flags: u32, mode: u32| open(&path, flags, mode);
        "close" => |fd: RawFd| close(fd);
        "fsync" => |fd: RawFd| on_fd(fd, "fsync", |fd| rustix::fs::fsync(fd));
        "ftruncate" => |fd: RawFd, length: u64| on_fd(fd, "ftruncate", |fd| rustix::fs::ftruncate(fd, length));
        "fchmod" => |fd: RawFd, mode: u32| on_fd(fd, "fchmod", |fd| rustix::fs::fchmod(fd, permissions(mode)));
        "truncate" => |path: String, length: u64| truncate(&path, length);
        "readdir" => |path: String| read_dir(&path);
        "mkdir" => |path: String, recursive: bool, mode: u32| make_dir(&path, recursive, mode);
        "rmdir" => |path: String| fs::remove_dir(&path).map_err(|error| failure(&error, "rmdir", &path));
        "unlink" => |path: String| fs::remove_file(&path).map_err(|error| failure(&error, "unlink", &path));
        "rmTree" => |path: String| remove_tree(&path);
        "rename" => |source: String, destination: String| {
            fs::rename(&source, &destination).map_err(|error| failure(&error, "rename", &source).dest(destination))
        };
        "copyFile" => |source: String, destination: String, exclusive: bool| copy_file(&source, &destination, exclusive);
        "realpath" => |path: String| real_path(&path);
        "readlink" => |path: String| {
            fs::read_link(&path).map(text).map_err(|error| failure(&error, "readlink", &path))
        };
        "symlink" => |target: String, path: String| {
            std::os::unix::fs::symlink(&target, &path).map_err(|error| failure(&error, "symlink", &target).dest(path))
        };
        "link" => |existing: String, path: String| {
            fs::hard_link(&existing, &path).map_err(|error| failure(&error, "link", &existing).dest(path))
        };
        "chmod" => |path: String, mode: u32| {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).map_err(|error| failure(&error, "chmod", &path))
        };
        "chown" => |path: String, uid: u32, gid: u32, follow: bool| change_owner(&path, uid, gid, follow);
        "utimes" => |path: String, atime: f64, mtime: f64, follow: bool| set_times(&path, atime, mtime, follow);
        "futimes" => |fd: RawFd, atime: f64, mtime: f64| {
            on_fd(fd, "futime", |fd| rustix::fs::futimens(fd, &timestamps(atime, mtime)))
        };
        "mkdtemp" => |prefix: String| make_temporary_dir(&prefix);
    }
    object.set("constants", Function::new(ctx.clone(), constants)?)?;
    Ok(())
}

/// The record of `error` from `syscall` on `path`.
fn failure(error: &io::Error, syscall: &'static str, path: &str) -> SystemError {
    SystemError::new(error, syscall).path(path)
}

/// The text of `path`. A part that is not UTF-8 becomes U+FFFD.
#[expect(clippy::needless_pass_by_value, reason = "a map of a result gives the path by value")]
fn text(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

/// The permission bits of `mode`, without the bits of the file type.
fn permissions(mode: u32) -> Mode {
    Mode::from_raw_mode(rustix::fs::RawMode::try_from(mode & 0o7777).unwrap_or_default())
}

/// The file descriptor `fd` that the script gives, as Node takes it.
fn borrow(fd: RawFd) -> BorrowedFd<'static> {
    #[expect(unsafe_code, reason = "a script names a file descriptor by its number, as in Node")]
    // SAFETY: the script owns its descriptors, as in Node. A number that names no open descriptor makes each call fail
    // with EBADF, and the borrow never closes the descriptor.
    unsafe {
        BorrowedFd::borrow_raw(fd)
    }
}

/// Run `call` on `fd`. A failure is a record of `syscall` without a path.
fn on_fd(fd: RawFd, syscall: &'static str, call: impl FnOnce(BorrowedFd<'_>) -> rustix::io::Result<()>) -> Done<()> {
    call(borrow(fd)).map_err(|errno| SystemError::new(&errno.into(), syscall))
}

/// A file that owns a copy of `fd`, for the calls of the standard library.
fn file_of(fd: RawFd, syscall: &'static str) -> Done<File> {
    rustix::io::dup(borrow(fd))
        .map(File::from)
        .map_err(|errno| SystemError::new(&errno.into(), syscall))
}

/// `access(path, mode)`: check that the process can reach `path` with the bits of `mode`, such as `R_OK`.
fn access(path: &str, mode: u32) -> Done<()> {
    rustix::fs::access(path, rustix::fs::Access::from_bits_retain(mode.cast_signed()))
        .map_err(|errno| failure(&errno.into(), "access", path))
}

/// The facts of a path, which `node:fs` makes a `Stats` of. Each time is in milliseconds since the epoch.
#[derive(IntoJs)]
#[qjs(rename_all = "camelCase")]
struct Facts {
    dev: f64,
    mode: f64,
    nlink: f64,
    uid: f64,
    gid: f64,
    rdev: f64,
    blksize: f64,
    ino: f64,
    size: f64,
    blocks: f64,
    atime_ms: f64,
    mtime_ms: f64,
    ctime_ms: f64,
    birthtime_ms: f64,
}

/// The milliseconds of `seconds` and `nanoseconds`.
#[expect(
    clippy::cast_precision_loss,
    reason = "a time in milliseconds is a number in JavaScript"
)]
fn milliseconds(seconds: i64, nanoseconds: i64) -> f64 {
    seconds as f64 * 1000.0 + nanoseconds as f64 / 1_000_000.0
}

impl Facts {
    #[expect(
        clippy::cast_precision_loss,
        reason = "each field is a number in JavaScript, as in Node"
    )]
    fn new(metadata: &fs::Metadata) -> Self {
        let birthtime = metadata
            .created()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0.0, |since| since.as_secs_f64() * 1000.0);
        Self {
            dev: metadata.dev() as f64,
            mode: f64::from(metadata.mode()),
            nlink: metadata.nlink() as f64,
            uid: f64::from(metadata.uid()),
            gid: f64::from(metadata.gid()),
            rdev: metadata.rdev() as f64,
            blksize: metadata.blksize() as f64,
            ino: metadata.ino() as f64,
            size: metadata.size() as f64,
            blocks: metadata.blocks() as f64,
            atime_ms: milliseconds(metadata.atime(), metadata.atime_nsec()),
            mtime_ms: milliseconds(metadata.mtime(), metadata.mtime_nsec()),
            ctime_ms: milliseconds(metadata.ctime(), metadata.ctime_nsec()),
            birthtime_ms: birthtime,
        }
    }
}

/// `stat(path, follow)`: the facts of `path`, of the target of a link when `follow`.
fn stat(path: &str, follow: bool) -> Done<Facts> {
    let metadata = if follow {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    metadata
        .map(|metadata| Facts::new(&metadata))
        .map_err(|error| failure(&error, if follow { "stat" } else { "lstat" }, path))
}

/// `fstat(fd)`: the facts of the file of `fd`.
fn fstat(fd: RawFd) -> Done<Facts> {
    file_of(fd, "fstat")?
        .metadata()
        .map(|metadata| Facts::new(&metadata))
        .map_err(|error| SystemError::new(&error, "fstat"))
}

/// Open `path` with the bits `flags` of `open(2)` and the permissions `mode` of a new file.
fn open_file(path: &str, flags: u32, mode: u32) -> Done<File> {
    rustix::fs::open(
        path,
        OFlags::from_bits_retain(flags) | OFlags::CLOEXEC,
        permissions(mode),
    )
    .map(File::from)
    .map_err(|errno| failure(&errno.into(), "open", path))
}

/// `open(path, flags, mode)`: the file descriptor of `path`, which the script closes.
fn open(path: &str, flags: u32, mode: u32) -> Done<RawFd> {
    open_file(path, flags, mode).map(IntoRawFd::into_raw_fd)
}

/// `close(fd)`: close the file descriptor `fd`.
fn close(fd: RawFd) -> Done<()> {
    rustix::io::fcntl_getfd(borrow(fd)).map_err(|errno| SystemError::new(&errno.into(), "close"))?;
    #[expect(unsafe_code, reason = "a script closes its file descriptor by number, as in Node")]
    // SAFETY: the descriptor is open, and the script owns it, as in Node.
    unsafe {
        rustix::io::close(fd);
    }
    Ok(())
}

/// The bytes of `file` from its position to its end.
fn read_to_end(mut file: &File) -> Done<Vec<u8>> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| SystemError::new(&error, "read"))?;
    Ok(bytes)
}

/// `readFile(path, flags)`: the bytes of the file at `path`.
fn read_file(path: &str, flags: u32) -> Done<Bytes> {
    let file = open_file(path, flags, 0o666)?;
    read_to_end(&file).map(Bytes)
}

/// `readFd(fd, length, position)`: at most `length` bytes of `fd` from `position`, or from its position. Without
/// `length`, every byte to the end.
fn read_fd(fd: RawFd, length: Option<usize>, position: Option<u64>) -> Done<Bytes> {
    let Some(length) = length else {
        return read_to_end(&file_of(fd, "read")?).map(Bytes);
    };
    let mut bytes = vec![0; length];
    let read = match position {
        Some(position) => rustix::io::pread(borrow(fd), &mut bytes, position),
        None => rustix::io::read(borrow(fd), &mut bytes),
    }
    .map_err(|errno| SystemError::new(&errno.into(), "read"))?;
    bytes.truncate(read);
    Ok(Bytes(bytes))
}

/// `writeFile(path, data, flags, mode)`: write each byte of `data` to the file at `path`.
fn write_file(path: &str, data: &[u8], flags: u32, mode: u32) -> Done<()> {
    let mut file = open_file(path, flags, mode)?;
    file.write_all(data).map_err(|error| SystemError::new(&error, "write"))
}

/// `writeFd(fd, data, position)`: write `data` to `fd` at `position`, or at its position, with one call, and give the
/// count of the written bytes.
fn write_fd(fd: RawFd, data: &[u8], position: Option<u64>) -> Done<usize> {
    match position {
        Some(position) => rustix::io::pwrite(borrow(fd), data, position),
        None => rustix::io::write(borrow(fd), data),
    }
    .map_err(|errno| SystemError::new(&errno.into(), "write"))
}

/// `truncate(path, length)`: cut or grow the file at `path` to `length` bytes.
fn truncate(path: &str, length: u64) -> Done<()> {
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|error| failure(&error, "open", path))?;
    file.set_len(length)
        .map_err(|error| SystemError::new(&error, "ftruncate"))
}

/// One entry of a directory: its name, and its kind as the `UV_DIRENT_*` number of libuv.
#[derive(IntoJs)]
struct Entry {
    name: String,
    kind: u8,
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

/// `readdir(path)`: the entries of the directory at `path`, by the bytes of their names, as libuv sorts them.
fn read_dir(path: &str) -> Done<Vec<Entry>> {
    let fail = |error: io::Error| failure(&error, "scandir", path);
    let mut entries = Vec::new();
    for entry in fs::read_dir(path).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let kind = entry.file_type().map_or(0, kind_number);
        entries.push((entry.file_name(), kind));
    }
    entries.sort_by(|first, second| first.0.as_encoded_bytes().cmp(second.0.as_encoded_bytes()));
    Ok(entries
        .into_iter()
        .map(|(name, kind)| Entry {
            name: name.to_string_lossy().into_owned(),
            kind,
        })
        .collect())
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

/// `rmTree(path)`: remove the file, the link, or the directory and its entries at `path`.
fn remove_tree(path: &str) -> Done<()> {
    let metadata = fs::symlink_metadata(path).map_err(|error| failure(&error, "lstat", path))?;
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
    .map_err(|error| failure(&error, "rm", path))
}

/// `copyFile(source, destination, exclusive)`: copy the file at `source` to `destination`. An `exclusive` copy fails
/// when `destination` exists.
fn copy_file(source: &str, destination: &str, exclusive: bool) -> Done<()> {
    let fail = |error: io::Error| failure(&error, "copyfile", source).dest(destination);
    if !exclusive {
        return fs::copy(source, destination).map(drop).map_err(fail);
    }
    let mut from = File::open(source).map_err(fail)?;
    let mode = from.metadata().map_err(fail)?.permissions().mode();
    let mut to = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(destination)
        .map_err(fail)?;
    io::copy(&mut from, &mut to).map(drop).map_err(fail)
}

/// `realpath(path)`: the absolute path of `path` without links, `.`, and `..`. A failure names the absolute path and
/// `lstat`, as the `realpath` of Node does.
fn real_path(path: &str) -> Done<String> {
    fs::canonicalize(path).map(text).map_err(|error| {
        let absolute = std::path::absolute(path).map_or_else(|_| path.to_owned(), text);
        failure(&error, "lstat", &absolute)
    })
}

/// `chown(path, uid, gid, follow)`: give the file at `path` the owner `uid` and the group `gid`, of the target of a
/// link when `follow`.
fn change_owner(path: &str, uid: u32, gid: u32, follow: bool) -> Done<()> {
    let (owner, group) = (rustix::fs::Uid::from_raw(uid), rustix::fs::Gid::from_raw(gid));
    let flags = if follow {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    rustix::fs::chownat(rustix::fs::CWD, path, Some(owner), Some(group), flags)
        .map_err(|errno| failure(&errno.into(), if follow { "chown" } else { "lchown" }, path))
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
        .map_err(|errno| failure(&errno.into(), if follow { "utime" } else { "lutime" }, path))
}

/// `mkdtemp(prefix)`: create a directory with `prefix` and 6 random characters, and give its path.
fn make_temporary_dir(prefix: &str) -> Done<String> {
    const CHARACTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let random = RandomState::new();
    for attempt in 0_u64.. {
        let mut seed = random.hash_one(attempt);
        let mut path = String::from(prefix);
        for _ in 0..6 {
            path.push(char::from(CHARACTERS[(seed % 62) as usize]));
            seed /= 62;
        }
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => {}
            Err(error) => return Err(failure(&error, "mkdtemp", &format!("{prefix}XXXXXX"))),
        }
    }
    unreachable!("the loop returns at its 100th attempt")
}

/// `constants()`: the flags of `open(2)` and the bits of `access(2)` on this system, by the names of Node.
fn constants(ctx: Ctx<'_>) -> rquickjs::Result<Object<'_>> {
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
    let access = [
        ("F_OK", rustix::fs::Access::EXISTS),
        ("R_OK", rustix::fs::Access::READ_OK),
        ("W_OK", rustix::fs::Access::WRITE_OK),
        ("X_OK", rustix::fs::Access::EXEC_OK),
    ];
    for (name, bits) in access {
        object.set(name, bits.bits())?;
    }
    Ok(object)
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
        let names: Vec<String> = read_dir(folder.to_str().unwrap())
            .unwrap()
            .into_iter()
            .map(|entry| entry.name)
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
