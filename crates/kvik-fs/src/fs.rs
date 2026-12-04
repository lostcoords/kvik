//! The file operations of `kvik:internal/fs/native`, the native module of `kvik:fs`. Each one runs on a blocking thread
//! of tokio and answers `{ promise, cancel }`. `cancel` asks the operation to stop at its next check: before the work,
//! between chunks of 1 MiB, and before the rename of an atomic write. A failure rejects with an [`OsError`] that names
//! the operation and its path as Deno does, and a stop with `{ cancelled: true }`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use rquickjs::{Ctx, FromJs, Function, IntoJs, Object, TypedArray, Value};
use rustix::io::Errno;
use tokio_util::sync::CancellationToken;

use kvik_core::bytes::Bytes;
use kvik_core::error::{ErrorClass, throw};
use kvik_core::native::{Operation, cancelled, reject};
use kvik_core::os::OsError;

/// The bytes of one chunk of a read or a write. A stop takes effect between two chunks.
const CHUNK: usize = 1 << 20;

/// Add the file operations to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    let functions: [(&str, Function<'js>); 8] = [
        (
            "fsReadFile",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, path: String, folder: Option<String>, position: u64, length: Option<u64>| {
                    read_file(&ctx, &path, folder.as_deref(), position, length)
                },
            )?,
        ),
        (
            "fsReadTextFile",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, path: String, folder: Option<String>, fatal: bool| {
                    read_text_file(&ctx, &path, folder.as_deref(), fatal)
                },
            )?,
        ),
        (
            "fsWriteFile",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>,
                 path: String,
                 folder: Option<String>,
                 data: TypedArray<'js, u8>,
                 placement: Placement,
                 creation: Creation,
                 mode: Option<u32>| {
                    write_file(&ctx, &path, folder.as_deref(), &data, (placement, creation), mode)
                },
            )?,
        ),
        (
            "fsReadDir",
            Function::new(ctx.clone(), |ctx: Ctx<'js>, path: String, folder: Option<String>| {
                read_dir_entries(&ctx, &path, folder.as_deref())
            })?,
        ),
        (
            "fsStat",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, path: String, folder: Option<String>, follow: bool| {
                    stat_path(&ctx, &path, folder.as_deref(), follow)
                },
            )?,
        ),
        (
            "fsMkdir",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, path: String, folder: Option<String>, recursive: bool, mode: Option<u32>| {
                    make_dir(&ctx, &path, folder.as_deref(), recursive, mode)
                },
            )?,
        ),
        (
            "fsRemove",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, path: String, folder: Option<String>, recursive: bool, force: bool| {
                    remove_path(&ctx, &path, folder.as_deref(), recursive, force)
                },
            )?,
        ),
        (
            "fsRename",
            Function::new(
                ctx.clone(),
                |ctx: Ctx<'js>, source: String, destination: String, folder: Option<String>| {
                    rename_path(&ctx, &source, &destination, folder.as_deref())
                },
            )?,
        ),
    ];
    for (name, function) in functions {
        object.set(name, function)?;
    }
    Ok(())
}

/// `fsReadFile(path, folder, position, length)`: the bytes of a file from `position`, at most `length`.
fn read_file<'js>(
    ctx: &Ctx<'js>,
    path: &str,
    folder: Option<&str>,
    position: u64,
    length: Option<u64>,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("readfile '{path}'");
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| read(&path, position, length, stop).map(Bytes))
}

/// `fsReadTextFile(path, folder, fatal)`: the whole file as UTF-8. Bytes that are not UTF-8 become U+FFFD, or fail
/// with `InvalidData` when `fatal`.
fn read_text_file<'js>(
    ctx: &Ctx<'js>,
    path: &str,
    folder: Option<&str>,
    fatal: bool,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("readfile '{path}'");
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| {
        let bytes = read(&path, 0, None, stop)?;
        match String::from_utf8(bytes) {
            Ok(text) => Ok(text),
            Err(_) if fatal => Err(Failure::Io(io::Error::new(
                io::ErrorKind::InvalidData,
                "stream did not contain valid UTF-8",
            ))),
            Err(error) => Ok(String::from_utf8_lossy(error.as_bytes()).into_owned()),
        }
    })
}

/// How a write puts its bytes into the file. The name in JavaScript is the lowercase name of the variant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    /// Replace the content of the file.
    Replace,
    /// Add to the end of the file.
    Append,
    /// Write a temporary file and rename it over the path.
    Atomic,
}

impl<'js> FromJs<'js> for Placement {
    fn from_js(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Self> {
        match String::from_js(ctx, value)?.as_str() {
            "replace" => Ok(Self::Replace),
            "append" => Ok(Self::Append),
            "atomic" => Ok(Self::Atomic),
            other => Err(throw(
                ctx,
                ErrorClass::TypeError,
                &format!("unknown placement of a write: {other}"),
            )),
        }
    }
}

/// When a write creates its file. The name in JavaScript is the lowercase name of the variant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Creation {
    /// Create the file when it is missing.
    Create,
    /// Fail when the file is missing.
    Existing,
    /// Fail when the path exists.
    New,
}

impl<'js> FromJs<'js> for Creation {
    fn from_js(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Self> {
        match String::from_js(ctx, value)?.as_str() {
            "create" => Ok(Self::Create),
            "existing" => Ok(Self::Existing),
            "new" => Ok(Self::New),
            other => Err(throw(
                ctx,
                ErrorClass::TypeError,
                &format!("unknown creation of a write: {other}"),
            )),
        }
    }
}

/// `fsWriteFile(path, folder, data, placement, creation, mode)`: write the bytes `data` to a file. `placement` is
/// `replace`, `append`, or `atomic`; `creation` is `create`, `existing`, or `new`. Any other text throws a
/// `TypeError`. `kvik:fs` sends `atomic` only with `create`.
fn write_file<'js>(
    ctx: &Ctx<'js>,
    path: &str,
    folder: Option<&str>,
    data: &TypedArray<'js, u8>,
    (placement, creation): (Placement, Creation),
    mode: Option<u32>,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("writefile '{path}'");
    let path = resolve(path, folder);
    let bytes = kvik_core::bytes::copy(data)?;
    operation(ctx, context, move |stop| {
        write(&path, &bytes, placement, creation, mode, stop)
    })
}

/// `fsReadDir(path, folder)`: the entries of a directory.
fn read_dir_entries<'js>(ctx: &Ctx<'js>, path: &str, folder: Option<&str>) -> rquickjs::Result<Operation<'js>> {
    let context = format!("readdir '{path}'");
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| read_dir(&path, stop))
}

/// `fsStat(path, folder, follow)`: the facts of a path, of the target of a link when `follow`.
fn stat_path<'js>(ctx: &Ctx<'js>, path: &str, folder: Option<&str>, follow: bool) -> rquickjs::Result<Operation<'js>> {
    let context = format!("{} '{path}'", if follow { "stat" } else { "lstat" });
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| stat(&path, follow, stop))
}

/// `fsMkdir(path, folder, recursive, mode)`: create a directory.
fn make_dir<'js>(
    ctx: &Ctx<'js>,
    path: &str,
    folder: Option<&str>,
    recursive: bool,
    mode: Option<u32>,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("mkdir '{path}'");
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| {
        check(stop)?;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(recursive);
        if let Some(mode) = mode {
            builder.mode(mode);
        }
        builder.create(&path).map_err(Failure::Io)
    })
}

/// `fsRemove(path, folder, recursive, force)`: remove a path.
fn remove_path<'js>(
    ctx: &Ctx<'js>,
    path: &str,
    folder: Option<&str>,
    recursive: bool,
    force: bool,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("remove '{path}'");
    let path = resolve(path, folder);
    operation(ctx, context, move |stop| remove(&path, recursive, force, stop))
}

/// `fsRename(source, destination, folder)`: move a path.
fn rename_path<'js>(
    ctx: &Ctx<'js>,
    source: &str,
    destination: &str,
    folder: Option<&str>,
) -> rquickjs::Result<Operation<'js>> {
    let context = format!("rename '{source}' -> '{destination}'");
    let source = resolve(source, folder);
    let destination = resolve(destination, folder);
    operation(ctx, context, move |stop| {
        check(stop)?;
        fs::rename(&source, &destination).map_err(Failure::Io)
    })
}

/// The path of `path` in `folder`. An absolute `path` ignores `folder`, and the system resolves a relative result in
/// the working folder of the process, as Deno does.
fn resolve(path: &str, folder: Option<&str>) -> PathBuf {
    folder.map_or_else(|| PathBuf::from(path), |folder| Path::new(folder).join(path))
}

/// Fail with [`Failure::Cancelled`] after a call of `cancel`.
fn check(stop: &CancellationToken) -> Result<(), Failure> {
    if stop.is_cancelled() {
        Err(Failure::Cancelled)
    } else {
        Ok(())
    }
}

/// Why an operation failed.
#[derive(Debug)]
enum Failure {
    /// A call of `cancel` came before a check.
    Cancelled,
    /// The file system failed.
    Io(io::Error),
}

impl Failure {
    /// Throw the record that the promise rejects with. `context` names the operation and its path, as in Deno.
    fn throw(self, ctx: &Ctx<'_>, context: &str) -> rquickjs::Error {
        match self {
            Failure::Cancelled => cancelled(ctx),
            Failure::Io(error) => reject(ctx, OsError::with_context(&error, context)),
        }
    }
}

/// Start `work` on a blocking thread. The worker sees a call of `cancel` at its next check. `context` names the
/// operation and its path in a failure, as Deno does: `readfile 'a.txt'`.
fn operation<'js, T: IntoJs<'js> + Send + 'static>(
    ctx: &Ctx<'js>,
    context: String,
    work: impl FnOnce(&CancellationToken) -> Result<T, Failure> + Send + 'static,
) -> rquickjs::Result<Operation<'js>> {
    Operation::start(ctx, move |ctx, stop| async move {
        let done = tokio::task::spawn_blocking(move || work(&stop)).await;
        match done {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(failure)) => Err(failure.throw(&ctx, &context)),
            Err(error) => Err(throw(
                &ctx,
                ErrorClass::Error,
                &format!("the file operation failed: {error}"),
            )),
        }
    })
}

/// The bytes of the file at `path` from `position`, at most `length`, or to the end. A directory and a special file
/// fail.
fn read(path: &Path, position: u64, length: Option<u64>, stop: &CancellationToken) -> Result<Vec<u8>, Failure> {
    let fail = Failure::Io;
    let metadata = fs::metadata(path).map_err(fail)?;
    check_kind(metadata.file_type()).map_err(fail)?;
    let mut file = File::open(path).map_err(fail)?;
    file.seek(SeekFrom::Start(position)).map_err(fail)?;
    let mut reader = file.take(length.unwrap_or(u64::MAX));
    let size = metadata.len().saturating_sub(position).min(reader.limit());
    let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    loop {
        check(stop)?;
        let count = (&mut reader).take(CHUNK as u64).read_to_end(&mut bytes).map_err(fail)?;
        if count == 0 {
            return Ok(bytes);
        }
    }
}

/// Refuse a directory with `EISDIR` and a special file with `EINVAL`.
fn check_kind(kind: fs::FileType) -> io::Result<()> {
    if kind.is_dir() {
        Err(io::Error::from(Errno::ISDIR))
    } else if kind.is_file() {
        Ok(())
    } else {
        Err(io::Error::from(Errno::INVAL))
    }
}

/// The number of the next temporary file of this process.
static TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Write `bytes` to the file at `path` by `placement`, and create it by `creation`. Its folder must exist. `mode` sets
/// the permissions of the file, also of one that exists. An atomic write goes to a temporary file in the same folder
/// and renames it over `path`, with the permissions of the file that it replaces when `mode` is missing.
fn write(
    path: &Path,
    bytes: &[u8],
    placement: Placement,
    creation: Creation,
    mode: Option<u32>,
    stop: &CancellationToken,
) -> Result<(), Failure> {
    check(stop)?;
    let fail = Failure::Io;
    let existing = match fs::metadata(path) {
        Ok(_) if creation == Creation::New => None,
        Ok(metadata) => {
            check_kind(metadata.file_type()).map_err(fail)?;
            Some(metadata)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(fail(error)),
    };
    if placement != Placement::Atomic {
        let mut options = OpenOptions::new();
        match placement {
            Placement::Append => options.append(true),
            Placement::Replace | Placement::Atomic => options.write(true).truncate(true),
        };
        match creation {
            Creation::Create => options.create(true),
            Creation::Existing => options.create(false),
            Creation::New => options.create_new(true),
        };
        if let Some(mode) = mode {
            options.mode(mode);
        }
        let mut file = options.open(path).map_err(fail)?;
        if let Some(mode) = mode {
            file.set_permissions(fs::Permissions::from_mode(mode)).map_err(fail)?;
        }
        return write_chunks(&mut file, bytes, stop);
    }

    let name = path.file_name().ok_or_else(|| fail(io::Error::from(Errno::ISDIR)))?;
    let wanted = mode.or_else(|| existing.map(|metadata| metadata.permissions().mode() & 0o7777));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if let Some(mode) = wanted {
        options.mode(mode);
    }
    let (temporary, mut file) = loop {
        let number = TEMPORARY.fetch_add(1, Ordering::Relaxed);
        let temporary = path.with_file_name(format!(
            ".{}.{}-{number}.tmp",
            name.to_string_lossy(),
            std::process::id()
        ));
        match options.open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(fail(error)),
        }
    };
    let written = (|| {
        write_chunks(&mut file, bytes, stop)?;
        file.sync_all().map_err(Failure::Io)?;
        if let Some(mode) = wanted {
            fs::set_permissions(&temporary, fs::Permissions::from_mode(mode)).map_err(Failure::Io)?;
        }
        check(stop)?;
        fs::rename(&temporary, path).map_err(Failure::Io)
    })();
    if written.is_err() {
        _ = fs::remove_file(&temporary);
    }
    written
}

/// Write `bytes` to `file` in chunks, with a stop check before each chunk.
fn write_chunks(file: &mut File, bytes: &[u8], stop: &CancellationToken) -> Result<(), Failure> {
    for chunk in bytes.chunks(CHUNK) {
        check(stop)?;
        file.write_all(chunk).map_err(Failure::Io)?;
    }
    Ok(())
}

/// One entry of a directory. The three kind checks are exclusive: a link is only a link.
#[derive(Debug, IntoJs)]
#[qjs(rename_all = "camelCase")]
struct Entry {
    name: String,
    is_file: bool,
    is_directory: bool,
    is_symlink: bool,
}

/// The entries of the directory at `path`, in the order of the file system. A name that is not UTF-8 fails.
fn read_dir(path: &Path, stop: &CancellationToken) -> Result<Vec<Entry>, Failure> {
    check(stop)?;
    let fail = Failure::Io;
    let mut entries = Vec::new();
    for entry in fs::read_dir(path).map_err(fail)? {
        check(stop)?;
        let entry = entry.map_err(fail)?;
        let name = entry.file_name().into_string().map_err(|name| {
            let text = format!("the name {} is not valid UTF-8", name.to_string_lossy());
            Failure::Io(io::Error::new(io::ErrorKind::InvalidData, text))
        })?;
        let kind = entry.file_type().map_err(fail)?;
        entries.push(Entry {
            name,
            is_file: kind.is_file(),
            is_directory: kind.is_dir(),
            is_symlink: kind.is_symlink(),
        });
    }
    Ok(entries)
}

/// The facts of a path.
#[derive(Debug, IntoJs)]
#[qjs(rename_all = "camelCase")]
struct Info {
    /// The three kind checks are exclusive. A link that `stat` does not follow is only a link.
    is_file: bool,
    is_directory: bool,
    is_symlink: bool,
    size: f64,
    /// The time of the last change, in milliseconds since the epoch, when the file system gives one.
    mtime: Option<f64>,
}

/// The facts of the path at `path`. `follow` reads the target of a symbolic link, and otherwise the link.
fn stat(path: &Path, follow: bool, stop: &CancellationToken) -> Result<Info, Failure> {
    check(stop)?;
    let metadata = if follow {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    }
    .map_err(Failure::Io)?;
    let modified = metadata
        .modified()
        .ok()
        .map(|time| match time.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_secs_f64() * 1000.0,
            Err(before) => -before.duration().as_secs_f64() * 1000.0,
        });
    #[expect(clippy::cast_precision_loss, reason = "a file of 2^53 bytes does not exist")]
    let size = metadata.len() as f64;
    let kind = metadata.file_type();
    Ok(Info {
        is_file: kind.is_file(),
        is_directory: kind.is_dir(),
        is_symlink: kind.is_symlink(),
        size,
        mtime: modified,
    })
}

/// Remove the file, the link, or the directory at `path`. A directory with entries needs `recursive`. `force` ignores a
/// missing path.
fn remove(path: &Path, recursive: bool, force: bool, stop: &CancellationToken) -> Result<(), Failure> {
    check(stop)?;
    let fail = Failure::Io;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if force && error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(fail(error)),
    };
    let removed = match (metadata.is_dir(), recursive) {
        (true, true) => fs::remove_dir_all(path),
        (true, false) => fs::remove_dir(path),
        (false, _) => fs::remove_file(path),
    };
    match removed {
        Err(error) if force && error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed.map_err(fail),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tokio_util::sync::CancellationToken;

    use rquickjs::{Exception, FromJs, String as JsString};

    use super::{CHUNK, Creation, Failure, Placement, read, write};

    /// The name and the message of the exception that is pending.
    fn describe(ctx: &rquickjs::Ctx<'_>) -> String {
        let exception = Exception::from_value(ctx.catch()).unwrap();
        let name: String = exception.as_object().get("name").unwrap();
        format!("{name}: {}", exception.message().unwrap())
    }

    #[tokio::test(flavor = "local")]
    async fn an_unknown_placement_or_creation_throws_a_type_error_and_a_known_one_converts() {
        let runtime = kvik_core::testing::runtime("an_unknown_placement_or_creation_throws").await;
        let lines = runtime
            .with(async |ctx: rquickjs::Ctx<'_>| {
                let text = |name: &str| JsString::from_str(ctx.clone(), name).map(JsString::into_value);
                let mut lines = Vec::new();
                for name in ["atomic", "append", "replace", "sideways", ""] {
                    let placement = Placement::from_js(&ctx, text(name).unwrap());
                    lines.push(match placement {
                        Ok(_) => format!("placement {name:?} ok"),
                        Err(_) => describe(&ctx),
                    });
                }
                for name in ["create", "existing", "new", "sometimes"] {
                    let creation = Creation::from_js(&ctx, text(name).unwrap());
                    lines.push(match creation {
                        Ok(_) => format!("creation {name:?} ok"),
                        Err(_) => describe(&ctx),
                    });
                }
                Ok(lines)
            })
            .await
            .unwrap();

        assert_eq!(
            lines,
            [
                r#"placement "atomic" ok"#,
                r#"placement "append" ok"#,
                r#"placement "replace" ok"#,
                "TypeError: unknown placement of a write: sideways",
                "TypeError: unknown placement of a write: ",
                r#"creation "create" ok"#,
                r#"creation "existing" ok"#,
                r#"creation "new" ok"#,
                "TypeError: unknown creation of a write: sometimes",
            ]
        );
    }

    #[test]
    fn a_read_across_chunks_gives_its_range_and_a_stop_ends_it() {
        let folder = kvik_core::testing::folder("a_read_across_chunks_gives_its_range_and_a_stop_ends_it");
        let path = folder.join("big.bin");
        let content: Vec<u8> = (0..=250).cycle().take(2 * CHUNK + 3).collect();
        fs::write(&path, &content).unwrap();
        let open = CancellationToken::new();

        assert_eq!(read(&path, 0, None, &open).unwrap(), content);
        let range = read(&path, 5, Some(CHUNK as u64 + 7), &open).unwrap();
        assert_eq!(range, content[5..CHUNK + 12]);
        assert_eq!(read(&path, content.len() as u64 + 9, None, &open).unwrap(), b"");

        let stopped = CancellationToken::new();
        stopped.cancel();
        assert!(matches!(read(&path, 0, None, &stopped), Err(Failure::Cancelled)));
    }

    #[test]
    fn a_stop_during_an_atomic_write_leaves_the_old_file_and_no_temporary_file() {
        let folder =
            kvik_core::testing::folder("a_stop_during_an_atomic_write_leaves_the_old_file_and_no_temporary_file");
        let path = folder.join("big.bin");
        fs::write(&path, "old").unwrap();
        let bytes = vec![0; 64 * CHUNK];
        let stop = CancellationToken::new();

        let written = std::thread::scope(|scope| {
            let writing = scope.spawn(|| write(&path, &bytes, Placement::Atomic, Creation::Create, None, &stop));
            let temporary_file_exists = || fs::read_dir(&folder).unwrap().count() > 1;
            while !writing.is_finished() && !temporary_file_exists() {
                std::thread::yield_now();
            }
            stop.cancel();
            writing.join().unwrap()
        });

        assert!(matches!(written, Err(Failure::Cancelled)), "{written:?}");
        assert_eq!(fs::read(&path).unwrap(), b"old");
        let names: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["big.bin"]);
    }
}
