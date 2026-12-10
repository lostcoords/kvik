//! A compiled program: the modules of a program as QuickJS bytecode, which `kvik compile` appends to a copy of the
//! `kvik` binary. A start of the binary finds the program at its end and runs it from memory.
//!
//! The appended block is `padding | payload | stamp | stamp length (u32) | payload length (u64) | MAGIC`, little-endian.
//! The padding ends the block at an offset that is a multiple of 16, where the code signature of a Mach-O file starts.
//! On macOS the code signature comes after the block, inside `__LINKEDIT`.
//!
//! The payload is the entry, the modules (each one its path below the folder of the program, and its bytecode or its
//! JavaScript), the texts (JSON, typed imports, and package manifests), and aliases for absolute references and
//! linked packages. The name of a module is its
//! path below [`VIRTUAL_ROOT`], so a relative import in its bytecode resolves among the modules, and a stack names the
//! file in the program and not the folder of the compile. An alias finds the module of an absolute import.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::resolve::{Format, Kind, Resolved, Resolvers};

/// The last bytes of a compiled program.
const MAGIC: &[u8; 8] = b"KVIKPROG";

/// The folder of the names of the modules of a compiled program.
pub(crate) const VIRTUAL_ROOT: &str = "/kvik-program";

/// The layout of the payload. A change of the layout raises it, so a start refuses a payload of another layout.
const LAYOUT: &str = "3";

/// The text before the stamp in the data of a kvik binary.
const MARKER: &[u8] = b"KVIKSTAMP:";

/// The parts of [`MARKED`]: the marker, the stamp, and a NUL.
const MARKED_PARTS: [&[u8]; 6] = [
    MARKER,
    b"kvik engine ",
    kvik_engine::ENGINE.as_bytes(),
    b" layout ",
    LAYOUT.as_bytes(),
    b"\0",
];

const MARKED_LENGTH: usize = {
    let mut length = 0;
    let mut part = 0;
    while part < MARKED_PARTS.len() {
        length += MARKED_PARTS[part].len();
        part += 1;
    }
    length
};

/// The stamp in the data of each kvik binary, so `kvik compile` reads it from a binary of another platform.
#[used]
pub(crate) static MARKED: [u8; MARKED_LENGTH] = {
    let mut bytes = [0; MARKED_LENGTH];
    let (mut at, mut part) = (0, 0);
    while part < MARKED_PARTS.len() {
        let mut index = 0;
        while index < MARKED_PARTS[part].len() {
            bytes[at] = MARKED_PARTS[part][index];
            at += 1;
            index += 1;
        }
        part += 1;
    }
    bytes
};

/// The engine that wrote the bytecode, and the layout of the payload. QuickJS reads only bytecode of its own build, so
/// a start checks it, and `kvik compile` checks the binary that it copies.
fn stamp() -> &'static str {
    // External: the read through black_box keeps MARKED in the binary under LTO and section GC.
    let marked = std::hint::black_box(&MARKED);
    std::str::from_utf8(&marked[MARKER.len()..MARKED_LENGTH - 1]).unwrap_or_default()
}

/// Each stamp in the data of the binary `bytes`: the text after [`MARKER`] up to a NUL, when it has the form
/// `kvik engine <16 lowercase hex digits> layout <digits>`.
fn stamps_of(bytes: &[u8]) -> impl Iterator<Item = &str> {
    bytes.windows(MARKER.len()).enumerate().filter_map(|(at, window)| {
        if window != MARKER {
            return None;
        }
        let rest = &bytes[at + MARKER.len()..];
        let text = std::str::from_utf8(&rest[..rest.iter().take(64).position(|byte| *byte == 0)?]).ok()?;
        let (hash, layout) = text.strip_prefix("kvik engine ")?.split_once(" layout ")?;
        let hex = hash.len() == 16 && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        let digits = !layout.is_empty() && layout.bytes().all(|byte| byte.is_ascii_digit());
        (hex && digits).then_some(text)
    })
}

/// Refuse the binary `binary` with the data `bytes` when it has no stamp, or a stamp other than the one of this kvik.
fn check_stamps(binary: &Path, bytes: &[u8]) -> Result<(), CompileError> {
    let mut stamps = stamps_of(bytes).peekable();
    if stamps.peek().is_none() {
        return Err(CompileError(format!(
            "{} is no kvik binary: it has no engine stamp",
            binary.display()
        )));
    }
    match stamps.find(|other| *other != stamp()) {
        Some(other) => Err(CompileError(format!(
            "{} runs {other}, and this kvik writes bytecode for {}: give a kvik binary of the same engine",
            binary.display(),
            stamp()
        ))),
        None => Ok(()),
    }
}

/// The bytes after the stamp: its length, the length of the payload, and [`MAGIC`].
const TAIL: usize = 4 + 8 + MAGIC.len();

/// The magic number of a 64-bit Mach-O file, and of a universal one in its two byte orders.
const MACH_O_64: u32 = 0xfeed_facf;
const MACH_O_FAT: [u32; 2] = [0xcafe_babe, 0xbeba_feca];
/// The load commands of a Mach-O file that `kvik compile` reads.
const LC_SEGMENT_64: u32 = 0x19;
const LC_CODE_SIGNATURE: u32 = 0x1d;
/// The page of a segment of an arm64 Mach-O file.
const MACH_O_PAGE: u64 = 0x4000;
/// The file type of a Mach-O executable.
const MH_EXECUTE: u32 = 2;
/// The CPU type of an arm64 Mach-O file, which macOS runs only with a code signature.
const CPU_ARM64: u32 = 0x0100_000c;
/// The magic number of the `SuperBlob` of an ad-hoc code signature, which holds one `CodeDirectory`.
const SUPER_BLOB: u32 = 0xfade_0cc0;
/// The magic number of a `CodeDirectory`.
const CODE_DIRECTORY: u32 = 0xfade_0c02;
/// The version of the `CodeDirectory` that the linker writes, with its execSeg fields.
const CODE_DIRECTORY_VERSION: u32 = 0x2_0400;
/// The flags adhoc and linker-signed.
const CODE_DIRECTORY_FLAGS: u32 = 0x2_0002;
/// The page that each hash of a `CodeDirectory` covers.
const CODE_PAGE: usize = 4096;
/// The size of a hash, its kind (SHA-256), the platform (none), and the page size as a power of 2.
const CODE_HASH_FIELDS: [u8; 4] = [32, 2, 0, 12];
/// The bytes of the unused fields of a `CodeDirectory`: two spares, the scatter, the team, and the 64-bit limit.
const CODE_DIRECTORY_UNUSED: usize = 24;
/// The bytes of the `SuperBlob` before its `CodeDirectory`.
const SUPER_BLOB_HEADER: u32 = 20;
/// The bytes of the fields of a `CodeDirectory` before its identifier.
const CODE_DIRECTORY_HEADER: u32 = 88;

/// One module of a compiled program.
#[derive(Debug, Clone)]
struct CompiledModule {
    /// The path below the folder of the program, with `/`.
    path: String,
    body: Body,
}

/// What a module of a compiled program holds.
#[derive(Debug, Clone)]
pub(crate) enum Body {
    /// The bytecode of a JavaScript module.
    Bytecode(Vec<u8>),
    /// The JavaScript of a module with an import with attributes, which compiles at the start: the bytecode of
    /// QuickJS-NG drops import attributes.
    JavaScript(String),
    /// A CommonJS script, evaluated by the shared CommonJS loader.
    CommonJs(String),
    /// A file referenced only for resolution, or a native addon that the runtime refuses to load.
    File,
}

impl Body {
    /// The tag of the body in the payload.
    fn tag(&self) -> u8 {
        match self {
            Self::Bytecode(_) => 0,
            Self::JavaScript(_) => 1,
            Self::CommonJs(_) => 2,
            Self::File => 3,
        }
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Bytecode(bytes) => bytes,
            Self::JavaScript(text) | Self::CommonJs(text) => text.as_bytes(),
            Self::File => &[],
        }
    }
}

/// The modules of a program as bytecode, and its entry. [`Program::compile`] makes one from files, and
/// [`Program::read`] from the end of an executable. A runtime with it in [`crate::Options::program`] loads each module
/// of the program from memory.
#[derive(Debug, Clone)]
pub struct Program {
    /// The path of the entry below the folder of the program.
    entry: String,
    modules: Vec<CompiledModule>,
    /// JSON modules, typed imports, and package manifests, by path below the program folder.
    texts: Vec<(String, String)>,
    /// Absolute references and symlinks, with their paths below the program folder.
    aliases: Vec<(String, String)>,
    /// The folder below which the modules are: the folder of the executable, or the common folder of the files.
    folder: PathBuf,
}

/// A failure of [`Program::compile`] or [`Program::write_executable`]: one line for the user.
#[derive(Debug)]
pub struct CompileError(String);

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for CompileError {}

impl Program {
    /// Compile the reachable ESM and CommonJS graph with the runtime's package resolver. Literal imports and
    /// requires are included; `includes` adds modules whose names are computed at runtime. JSON, text imports, and
    /// package manifests travel with the graph. Built-in modules remain in the binary.
    ///
    /// # Errors
    ///
    /// Returns a [`CompileError`] when a source cannot be read, resolved, or compiled.
    pub fn compile(entry: &Path, includes: &[PathBuf]) -> Result<Self, CompileError> {
        let Graph {
            entry,
            sources,
            texts,
            links,
            absolute,
        } = graph(entry, includes)?;
        let folder = common_folder(
            sources
                .keys()
                .chain(texts.keys())
                .chain(links.iter().map(|(path, _)| path)),
        );
        let below = |path: &Path| -> Result<String, CompileError> {
            Ok(text_of(path.strip_prefix(&folder).unwrap_or(path))?.replace('\\', "/"))
        };
        let esm: Vec<_> = sources
            .iter()
            .filter(|(_, input)| input.format == Format::Module)
            .collect();
        let named = esm
            .iter()
            .map(|(path, input)| Ok((virtual_name(&below(path)?), input.javascript.clone())))
            .collect::<Result<Vec<_>, CompileError>>()?;
        let compiled = kvik_build::compile(&named).map_err(|error| CompileError(error.to_string()))?;
        let mut modules = esm
            .into_iter()
            .zip(compiled)
            .map(|((path, input), bytecode)| {
                Ok(CompiledModule {
                    path: below(path)?,
                    body: if input.attributes {
                        Body::JavaScript(input.javascript.clone())
                    } else {
                        Body::Bytecode(bytecode)
                    },
                })
            })
            .collect::<Result<Vec<_>, CompileError>>()?;
        for (path, input) in &sources {
            match input.format {
                Format::CommonJs => modules.push(CompiledModule {
                    path: below(path)?,
                    body: Body::CommonJs(input.javascript.clone()),
                }),
                Format::Other => modules.push(CompiledModule {
                    path: below(path)?,
                    body: Body::File,
                }),
                _ => {}
            }
        }
        modules.sort_by(|left, right| left.path.cmp(&right.path));
        let mut aliases = BTreeMap::new();
        for (path, target) in absolute {
            aliases.insert(text_of(&path)?.to_owned(), below(&target)?);
        }
        for (path, target) in links {
            aliases.insert(text_of(&path)?.to_owned(), below(&target)?);
            if let Ok(relative) = path.strip_prefix(&folder) {
                aliases.insert(virtual_name(text_of(relative)?), below(&target)?);
            }
        }
        let texts = texts
            .into_iter()
            .map(|(path, text)| Ok((below(&path)?, text)))
            .collect::<Result<_, CompileError>>()?;
        Ok(Self {
            entry: below(&entry)?,
            modules,
            texts,
            aliases: aliases.into_iter().collect(),
            folder,
        })
    }

    /// The runtime resolver backed by this program rather than the host filesystem.
    pub(crate) fn resolvers(&self) -> Resolvers {
        let mut files = HashMap::new();
        let mut formats = HashMap::new();
        for module in &self.modules {
            let path = PathBuf::from(virtual_name(&module.path));
            let (format, source) = match &module.body {
                Body::CommonJs(source) => (Format::CommonJs, Some(source.clone())),
                Body::JavaScript(source) => (Format::Module, Some(source.clone())),
                Body::Bytecode(_) => (Format::Module, None),
                Body::File => (Format::Other, None),
            };
            formats.insert(path.clone(), format);
            files.insert(path, source);
        }
        for (path, text) in &self.texts {
            files
                .entry(PathBuf::from(virtual_name(path)))
                .or_insert_with(|| Some(text.clone()));
        }
        let aliases = self
            .aliases()
            .map(|(path, target)| (path, PathBuf::from(target)))
            .collect();
        Resolvers::embedded(self.folder.clone(), files, aliases, formats)
    }

    /// The program at the end of the executable `executable`, or `None` for a file with no program, such as `kvik`
    /// itself. The modules are below the folder of `executable`.
    ///
    /// # Errors
    ///
    /// Returns the error of a read, and an error of the kind [`io::ErrorKind::InvalidData`] for a program that another
    /// build of kvik compiled, or a broken one.
    pub fn read(executable: &Path) -> io::Result<Option<Self>> {
        let mut file = File::open(executable)?;
        let end = block_end(&mut file)?;
        let Some(tail_start) = end.checked_sub(TAIL as u64) else {
            return Ok(None);
        };
        let mut tail = [0; TAIL];
        file.seek(SeekFrom::Start(tail_start))?;
        file.read_exact(&mut tail)?;
        if &tail[12..] != MAGIC {
            return Ok(None);
        }
        let stamp_length = u64::from(u32::from_le_bytes(tail[..4].try_into().unwrap_or_default()));
        let payload_length = u64::from_le_bytes(tail[4..12].try_into().unwrap_or_default());
        let broken = || io::Error::new(io::ErrorKind::InvalidData, "the compiled program is broken");
        let stamp_start = tail_start.checked_sub(stamp_length).ok_or_else(broken)?;
        let payload_start = stamp_start.checked_sub(payload_length).ok_or_else(broken)?;

        let mut stamp = vec![0; usize::try_from(stamp_length).map_err(|_| broken())?];
        file.seek(SeekFrom::Start(stamp_start))?;
        file.read_exact(&mut stamp)?;
        let own = self::stamp();
        if stamp != own.as_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the program was compiled by {}, and this is {own}: compile it again",
                    String::from_utf8_lossy(&stamp)
                ),
            ));
        }

        let mut payload = vec![0; usize::try_from(payload_length).map_err(|_| broken())?];
        file.seek(SeekFrom::Start(payload_start))?;
        file.read_exact(&mut payload)?;
        let folder = executable.parent().map_or_default(Path::to_path_buf);
        decode(&payload, folder).ok_or_else(broken).map(Some)
    }

    /// The name of the entry module, for [`crate::Runtime::import_main`].
    pub fn entry(&self) -> String {
        virtual_name(&self.entry)
    }

    /// The path that `import.meta` shows for the entry module: the second item of `process.argv`.
    pub fn entry_path(&self) -> PathBuf {
        self.folder.join(&self.entry)
    }

    /// Each module: its name, the path that `import.meta` shows for it, and its body.
    pub(crate) fn into_modules(self) -> impl Iterator<Item = (String, PathBuf, Body)> {
        self.modules
            .into_iter()
            .map(move |module| (virtual_name(&module.path), self.folder.join(&module.path), module.body))
    }

    /// Each file that an import with attributes reads: its name, the path that names it, and its text.
    pub(crate) fn texts(&self) -> impl Iterator<Item = (String, PathBuf, &str)> {
        self.texts
            .iter()
            .map(|(path, text)| (virtual_name(path), self.folder.join(path), text.as_str()))
    }

    /// Each absolute path that a source imports, and the name of its module.
    pub(crate) fn aliases(&self) -> impl Iterator<Item = (PathBuf, String)> {
        self.aliases
            .iter()
            .map(|(path, module)| (PathBuf::from(path), virtual_name(module)))
    }

    /// Write to `output` a copy of the executable `binary` with this program at its end. In a Mach-O file the program
    /// goes inside `__LINKEDIT`, and a signed binary gives a copy with a new ad-hoc signature, made on any host. The copy
    /// replaces `output` by a rename, so a failure keeps an old `output`, and macOS meets a new file and not a changed
    /// one, whose old signature it may keep.
    ///
    /// # Errors
    ///
    /// Returns a [`CompileError`] when a file cannot be read or written, when `binary` is no kvik binary of this
    /// engine, a universal Mach-O file, or a Mach-O file that cannot take the program.
    pub fn write_executable(&self, binary: &Path, output: &Path) -> Result<(), CompileError> {
        let written = |error: io::Error| CompileError(format!("cannot write {}: {error}", output.display()));
        let mut bytes = std::fs::read(binary)
            .map_err(|error| CompileError(format!("cannot read {}: {error}", binary.display())))?;
        check_stamps(binary, &bytes)?;
        let magic = bytes
            .get(..4)
            .map(|magic| u32::from_le_bytes(magic.try_into().unwrap_or_default()));
        if magic.is_some_and(|magic| MACH_O_FAT.contains(&magic)) {
            return Err(CompileError(format!(
                "{} is a universal binary: compile with a binary of one architecture",
                binary.display()
            )));
        }
        let mach_o = magic == Some(MACH_O_64);
        let signature = if mach_o {
            commands_of(&bytes)
                .find(|(command, at)| {
                    *command == LC_CODE_SIGNATURE && u32_at(&bytes, at + 4).is_some_and(|size| size >= 16)
                })
                .map(|(_, at)| at)
        } else {
            None
        };
        if let Some(at) = signature {
            let commands_end = u32_at(&bytes, 20).map_or(usize::MAX, |size| 32 + size as usize);
            let start = u32_at(&bytes, at + 8).map_or(0, |start| start as usize);
            let size = u32_at(&bytes, at + 12).map_or(0, |size| size as usize);
            if start < commands_end || start + size != bytes.len() {
                return Err(CompileError(format!(
                    "{} has a code signature that does not end the file",
                    binary.display()
                )));
            }
            bytes.truncate(start);
        } else if mach_o && u32_at(&bytes, 4) == Some(CPU_ARM64) {
            return Err(CompileError(format!(
                "{} is an arm64 binary without a code signature, so its copy would not run: give a signed one",
                binary.display()
            )));
        }
        let block = self.encode(bytes.len());
        bytes.extend_from_slice(&block);
        match signature {
            Some(at) => {
                let identifier = output
                    .file_name()
                    .map_or_default(|name| name.to_string_lossy().into_owned());
                sign(&mut bytes, at, &identifier)?;
            }
            None if mach_o => grow_link_edit(&mut bytes)?,
            None => {}
        }
        let partial = output.with_file_name(format!(
            ".{}.kvik-partial",
            output.file_name().map_or_default(|name| name.to_string_lossy())
        ));
        let replaced = std::fs::write(&partial, &bytes)
            .and_then(|()| executable(&partial))
            .and_then(|()| std::fs::rename(&partial, output));
        if replaced.is_err() {
            _ = std::fs::remove_file(&partial);
        }
        replaced.map_err(written)
    }

    /// The block that goes at the end of an executable of `start` bytes.
    fn encode(&self, start: usize) -> Vec<u8> {
        let mut payload = Vec::new();
        put_text(&mut payload, &self.entry);
        put_count(&mut payload, self.modules.len());
        for module in &self.modules {
            put_text(&mut payload, &module.path);
            let bytes = module.body.bytes();
            payload.push(module.body.tag());
            payload.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            payload.extend_from_slice(bytes);
        }
        put_count(&mut payload, self.texts.len());
        for (path, text) in &self.texts {
            put_text(&mut payload, path);
            put_text(&mut payload, text);
        }
        put_count(&mut payload, self.aliases.len());
        for (path, module) in &self.aliases {
            put_text(&mut payload, path);
            put_text(&mut payload, module);
        }
        let stamp = stamp();
        let end = start + payload.len() + stamp.len() + TAIL;
        let mut block = vec![0; end.next_multiple_of(16) - end];
        block.extend_from_slice(&payload);
        block.extend_from_slice(stamp.as_bytes());
        put_count(&mut block, stamp.len());
        block.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        block.extend_from_slice(MAGIC);
        block
    }
}

/// One input source and its resolved module format.
struct Input {
    javascript: String,
    format: Format,
    attributes: bool,
}

/// The sources and manifests reachable through imports and literal requires.
struct Graph {
    entry: PathBuf,
    sources: BTreeMap<PathBuf, Input>,
    texts: BTreeMap<PathBuf, String>,
    links: Vec<(PathBuf, PathBuf)>,
    absolute: BTreeMap<PathBuf, PathBuf>,
}

/// Read a graph with the same package resolution as a running program.
fn graph(entry: &Path, includes: &[PathBuf]) -> Result<Graph, CompileError> {
    let canonical = |path: &Path| {
        std::fs::canonicalize(path).map_err(|error| CompileError(format!("cannot read {}: {error}", path.display())))
    };
    let entry = canonical(entry)?;
    let mut queue = vec![(entry.clone(), Kind::Import)];
    for include in includes {
        queue.push((canonical(include)?, Kind::Require));
    }
    let resolvers = Resolvers::new();
    let mut sources: BTreeMap<PathBuf, Input> = BTreeMap::new();
    let mut texts = BTreeMap::new();
    let mut absolute = BTreeMap::new();
    while let Some((path, kind)) = queue.pop() {
        if sources.get(&path).is_some_and(|input| input.format != Format::Other) {
            continue;
        }
        let format = resolvers.file_format(&path);
        if format == Format::Json {
            texts.insert(path.clone(), read(&path)?);
            continue;
        }
        if format == Format::Other && path.extension().is_some_and(|extension| extension == "node") {
            sources.insert(
                path,
                Input {
                    javascript: String::new(),
                    format,
                    attributes: false,
                },
            );
            continue;
        }
        if format == Format::Other && kind == Kind::Import {
            return Err(CompileError(format!(
                "cannot compile {}: unsupported module format",
                path.display()
            )));
        }
        let javascript = javascript_of(&path)?;
        let commonjs = matches!(format, Format::CommonJs | Format::Other)
            || (format == Format::Detect && kvik_build::commonjs(&javascript).is_some());
        let format = if commonjs { Format::CommonJs } else { Format::Module };
        resolvers.set_format(&path, format);
        let imports = kvik_build::imports(&javascript, commonjs)
            .map_err(|error| CompileError(format!("{}: {error}", path.display())))?;
        let attributes = imports.iter().any(|import| !import.attributes.is_empty());
        for import in imports {
            if import.name.starts_with("kvik:") {
                continue;
            }
            let require = matches!(
                import.kind,
                kvik_build::ImportKind::Require | kvik_build::ImportKind::Resolve
            );
            let kind = if require { Kind::Require } else { Kind::Import };
            let Some((imported, format)) = dependency(&resolvers, kind, &path, &import)? else {
                continue;
            };
            if Path::new(&import.name).is_absolute() {
                absolute.insert(normal(Path::new(&import.name)), imported.clone());
            } else if let Ok(url) = url::Url::parse(&import.name)
                && let Ok(path) = url.to_file_path()
            {
                absolute.insert(normal(&path), imported.clone());
            }
            if !import.attributes.is_empty() || format == Format::Json {
                texts.insert(imported.clone(), read(&imported)?);
            } else if import.kind == kvik_build::ImportKind::Resolve {
                sources.entry(imported).or_insert_with(|| Input {
                    javascript: String::new(),
                    format: Format::Other,
                    attributes: false,
                });
            } else {
                queue.push((imported, kind));
            }
        }
        sources.insert(
            path,
            Input {
                javascript,
                format,
                attributes,
            },
        );
    }
    for path in resolvers.package_paths() {
        texts.insert(path.clone(), read(&path)?);
    }
    Ok(Graph {
        entry,
        sources,
        texts,
        links: resolvers.aliases(),
        absolute,
    })
}

/// Resolve a dependency while retaining optional runtime failures and validating JSON attributes.
fn dependency(
    resolvers: &Resolvers,
    kind: Kind,
    path: &Path,
    import: &kvik_build::Import,
) -> Result<Option<(PathBuf, Format)>, CompileError> {
    let (imported, format) = match resolvers.resolve(kind, path, &import.name) {
        Ok(Resolved::Builtin(_)) => return Ok(None),
        Ok(Resolved::File(imported, format)) => (imported, format),
        Err(_) if import.kind != kvik_build::ImportKind::Import => return Ok(None),
        Err(error) => {
            return Err(CompileError(format!(
                "{} imports {}: {error}",
                path.display(),
                import.name
            )));
        }
    };
    if import.kind == kvik_build::ImportKind::Import && format == Format::Json && import.attributes.is_empty() {
        return Err(CompileError(format!(
            "cannot compile {}: a .json module needs the import attribute type: \"json\"",
            imported.display()
        )));
    }
    Ok(Some((imported, format)))
}

/// The name of the module of the path `below` the folder of a program.
fn virtual_name(below: &str) -> String {
    format!("{VIRTUAL_ROOT}/{below}")
}

/// The text of the file `path`.
fn read(path: &Path) -> Result<String, CompileError> {
    std::fs::read_to_string(path).map_err(|error| CompileError(format!("cannot read {}: {error}", path.display())))
}

/// The JavaScript of a supported source file.
fn javascript_of(path: &Path) -> Result<String, CompileError> {
    let source = read(path)?;
    if path
        .extension()
        .is_some_and(|extension| extension == "ts" || extension == "mts")
    {
        kvik_build::strip(path, &source).map_err(CompileError)
    } else {
        Ok(source)
    }
}

/// The path without `.` and `..` parts, as the resolver of a runtime gives it.
pub(crate) fn normal(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// The deepest folder that holds each of `paths`.
fn common_folder<'p>(mut paths: impl Iterator<Item = &'p PathBuf>) -> PathBuf {
    let Some(first) = paths.next() else {
        return PathBuf::new();
    };
    let mut folder = first.parent().map_or_default(Path::to_path_buf);
    for path in paths {
        while !path.starts_with(&folder) {
            if !folder.pop() {
                break;
            }
        }
    }
    folder
}

/// The text of `path`. A module name is UTF-8.
fn text_of(path: &Path) -> Result<&str, CompileError> {
    path.to_str()
        .ok_or_else(|| CompileError(format!("the path {} is not valid UTF-8", path.display())))
}

/// Put `count` as a little-endian `u32`. A count past `u32::MAX` cannot come from one program.
fn put_count(bytes: &mut Vec<u8>, count: usize) {
    bytes.extend_from_slice(&u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
}

fn put_text(bytes: &mut Vec<u8>, text: &str) {
    put_count(bytes, text.len());
    bytes.extend_from_slice(text.as_bytes());
}

/// The program of `payload`, below `folder`, or `None` for a broken payload.
fn decode(payload: &[u8], folder: PathBuf) -> Option<Program> {
    let mut reader = Reader(payload);
    let entry = reader.text()?;
    let count = reader.count()?;
    let mut modules = Vec::with_capacity(count.min(payload.len()));
    for _ in 0..count {
        let path = reader.text()?;
        let tag = reader.take(1)?[0];
        let length = usize::try_from(u64::from_le_bytes(reader.take(8)?.try_into().ok()?)).ok()?;
        let bytes = reader.take(length)?.to_vec();
        let body = match tag {
            0 => Body::Bytecode(bytes),
            1 => Body::JavaScript(String::from_utf8(bytes).ok()?),
            2 => Body::CommonJs(String::from_utf8(bytes).ok()?),
            3 => Body::File,
            _ => return None,
        };
        modules.push(CompiledModule { path, body });
    }
    let count = reader.count()?;
    let mut texts = Vec::with_capacity(count.min(payload.len()));
    for _ in 0..count {
        texts.push((reader.text()?, reader.text()?));
    }
    let count = reader.count()?;
    let mut aliases = Vec::with_capacity(count.min(payload.len()));
    for _ in 0..count {
        aliases.push((reader.text()?, reader.text()?));
    }
    Some(Program {
        entry,
        modules,
        texts,
        aliases,
        folder,
    })
}

/// Reads the parts of a payload from its start.
struct Reader<'b>(&'b [u8]);

impl<'b> Reader<'b> {
    fn take(&mut self, length: usize) -> Option<&'b [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(u32::from_le_bytes(self.take(4)?.try_into().ok()?)).ok()
    }

    fn text(&mut self) -> Option<String> {
        let length = self.count()?;
        String::from_utf8(self.take(length)?.to_vec()).ok()
    }
}

/// The offset where the block of a program ends in `file`: the start of the code signature of a Mach-O file, else the
/// end of the file.
fn block_end(file: &mut File) -> io::Result<u64> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut header = [0; 32];
    file.seek(SeekFrom::Start(0))?;
    if file.read_exact(&mut header).is_err() || u32_at(&header, 0) != Some(MACH_O_64) {
        return Ok(length);
    }
    let (count, size) = (u32_at(&header, 16).unwrap_or(0), u32_at(&header, 20).unwrap_or(0));
    let mut commands = vec![0; usize::try_from(size).unwrap_or(0)];
    file.read_exact(&mut commands)?;
    let signature = load_commands(&commands, count)
        .find(|(command, _)| *command == LC_CODE_SIGNATURE)
        .and_then(|(_, at)| u32_at(&commands, at + 8));
    Ok(signature.map_or(length, u64::from))
}

/// Grow the segment `__LINKEDIT` of the Mach-O file `bytes` to its end, so it holds the block of the program and the
/// code signature.
fn grow_link_edit(bytes: &mut [u8]) -> Result<(), CompileError> {
    let refused = || CompileError("the binary has no __LINKEDIT segment at its end".to_owned());
    let at = segment(bytes, b"__LINKEDIT\0").ok_or_else(refused)?;
    let file_offset = u64_at(bytes, at + 40).ok_or_else(refused)?;
    let file_size = (bytes.len() as u64).checked_sub(file_offset).ok_or_else(refused)?;
    let vm_size = file_size.next_multiple_of(MACH_O_PAGE);
    bytes[at + 32..at + 40].copy_from_slice(&vm_size.to_le_bytes());
    bytes[at + 48..at + 56].copy_from_slice(&file_size.to_le_bytes());
    Ok(())
}

/// Sign the Mach-O file `bytes` ad hoc with `identifier`, as the linker does: the signature goes at its end, where its
/// load command `LC_CODE_SIGNATURE` at `command` points, and `__LINKEDIT` grows to hold it. The load commands are final
/// before the hashes, because the first page holds them.
fn sign(bytes: &mut Vec<u8>, command: usize, identifier: &str) -> Result<(), CompileError> {
    let too_large = || CompileError("the program is too large for a Mach-O code signature".to_owned());
    let word = |value: usize| u32::try_from(value).map_err(|_| too_large());
    let limit = bytes.len();
    let pages = limit.div_ceil(CODE_PAGE);
    let hashes_at = CODE_DIRECTORY_HEADER as usize + identifier.len() + 1;
    let directory_length = hashes_at + pages * 32;
    let blob_length = SUPER_BLOB_HEADER as usize + directory_length;
    let size = blob_length.next_multiple_of(16);
    bytes[command + 8..command + 12].copy_from_slice(&word(limit)?.to_le_bytes());
    bytes[command + 12..command + 16].copy_from_slice(&word(size)?.to_le_bytes());
    bytes.resize(limit + size, 0);
    grow_link_edit(bytes)?;
    let no_text = || CompileError("the binary has no __TEXT segment".to_owned());
    let text = segment(bytes, b"__TEXT\0").ok_or_else(no_text)?;
    let text_offset = u64_at(bytes, text + 40).ok_or_else(no_text)?;
    let text_size = u64_at(bytes, text + 48).ok_or_else(no_text)?;
    let main = u64::from(u32_at(bytes, 12) == Some(MH_EXECUTE));

    let mut blob = Vec::with_capacity(blob_length);
    for field in [SUPER_BLOB, word(blob_length)?, 1, 0, SUPER_BLOB_HEADER] {
        blob.extend_from_slice(&field.to_be_bytes());
    }
    let directory = [
        CODE_DIRECTORY,
        word(directory_length)?,
        CODE_DIRECTORY_VERSION,
        CODE_DIRECTORY_FLAGS,
        word(hashes_at)?,
        CODE_DIRECTORY_HEADER,
        0,
        word(pages)?,
        word(limit)?,
    ];
    for field in directory {
        blob.extend_from_slice(&field.to_be_bytes());
    }
    blob.extend_from_slice(&CODE_HASH_FIELDS);
    blob.extend_from_slice(&[0; CODE_DIRECTORY_UNUSED]);
    for field in [text_offset, text_size, main] {
        blob.extend_from_slice(&field.to_be_bytes());
    }
    blob.extend_from_slice(identifier.as_bytes());
    blob.push(0);
    for page in bytes[..limit].chunks(CODE_PAGE) {
        blob.extend_from_slice(&Sha256::digest(page));
    }
    bytes[limit..limit + blob.len()].copy_from_slice(&blob);
    Ok(())
}

/// The offset of the load command of the segment `name`, with its NUL, in the Mach-O file `bytes`.
fn segment(bytes: &[u8], name: &[u8]) -> Option<usize> {
    commands_of(bytes)
        .find(|(command, at)| {
            *command == LC_SEGMENT_64
                && u32_at(bytes, at + 4).is_some_and(|size| size >= 72)
                && bytes.get(at + 8..at + 24).is_some_and(|field| field.starts_with(name))
        })
        .map(|(_, at)| at)
}

/// Each load command of the Mach-O file `bytes`: its kind and its offset in the file.
fn commands_of(bytes: &[u8]) -> impl Iterator<Item = (u32, usize)> {
    let count = u32_at(bytes, 16).unwrap_or(0);
    let size = u32_at(bytes, 20)
        .and_then(|size| usize::try_from(size).ok())
        .unwrap_or(0);
    let commands = bytes.get(32..32 + size).unwrap_or_default();
    load_commands(commands, count).map(|(command, at)| (command, 32 + at))
}

/// Each load command of `commands`: its kind and its offset.
fn load_commands(commands: &[u8], count: u32) -> impl Iterator<Item = (u32, usize)> {
    let mut at = 0;
    (0..count).map_while(move |_| {
        let command = u32_at(commands, at)?;
        let size = usize::try_from(u32_at(commands, at + 4)?)
            .ok()
            .filter(|size| *size >= 8 && at + *size <= commands.len())?;
        let found = (command, at);
        at += size;
        Some(found)
    })
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// Let each user run `file`.
fn executable(file: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use sha2::{Digest, Sha256};

    use super::{
        CODE_PAGE, CPU_ARM64, LC_CODE_SIGNATURE, LC_SEGMENT_64, MACH_O_64, MACH_O_PAGE, MARKED, MARKER, MH_EXECUTE,
        Program, commands_of, common_folder, segment, stamp, u32_at, u64_at,
    };

    #[test]
    fn the_common_folder_holds_each_path() {
        let paths = [
            PathBuf::from("/a/b/main.ts"),
            PathBuf::from("/a/b/lib/x.ts"),
            PathBuf::from("/a/c/y.ts"),
        ];

        assert_eq!(common_folder(paths.iter()), Path::new("/a"));
    }

    #[test]
    fn a_program_comes_back_from_the_end_of_a_file() {
        let folder = crate::testing::folder("a_program_comes_back_from_the_end_of_a_file");
        std::fs::write(
            folder.join("main.ts"),
            "import { x } from './lib/x.ts';\nconsole.log(x);\n",
        )
        .unwrap();
        std::fs::create_dir(folder.join("lib")).unwrap();
        std::fs::write(folder.join("lib/x.ts"), "export const x: number = 1;\n").unwrap();
        let program = Program::compile(&folder.join("main.ts"), &[]).unwrap();
        let file = folder.join("bin/program");
        std::fs::create_dir(folder.join("bin")).unwrap();
        let mut bytes = b"not a binary".to_vec();
        bytes.extend_from_slice(&program.encode(bytes.len()));
        std::fs::write(&file, bytes).unwrap();

        let read = Program::read(&file).unwrap().unwrap();

        assert_eq!(read.entry(), program.entry());
        let paths: Vec<PathBuf> = read.into_modules().map(|(_, path, _)| path).collect();
        assert_eq!(paths, [folder.join("bin/lib/x.ts"), folder.join("bin/main.ts")]);
        assert!(Program::read(&folder.join("main.ts")).unwrap().is_none());
    }

    /// The error of a compile of a small program onto a binary with the data `binary`, and whether the output exists.
    fn write_onto(name: &str, binary: &[u8]) -> (String, bool) {
        let folder = crate::testing::folder(name);
        std::fs::write(folder.join("main.js"), "console.log(1);\n").unwrap();
        std::fs::write(folder.join("binary"), binary).unwrap();
        let program = Program::compile(&folder.join("main.js"), &[]).unwrap();

        let error = program
            .write_executable(&folder.join("binary"), &folder.join("app"))
            .unwrap_err();

        (error.to_string(), folder.join("app").exists())
    }

    /// The load command of a 64-bit segment `name` that maps `size` bytes from `offset`.
    fn segment_command(name: &[u8], offset: u64, size: u64) -> Vec<u8> {
        let mut command = [LC_SEGMENT_64.to_le_bytes(), 72_u32.to_le_bytes()].concat();
        let mut field = [0; 16];
        field[..name.len()].copy_from_slice(name);
        command.extend_from_slice(&field);
        for value in [offset, size, offset, size] {
            command.extend_from_slice(&value.to_le_bytes());
        }
        command.extend_from_slice(&[0; 16]);
        command
    }

    /// An arm64 Mach-O executable with the stamp of this kvik in `__TEXT`, data that is not zero in `__LINKEDIT`, and
    /// at its end an old code signature of `signature` bytes, or none.
    fn mach_o(signature: Option<u32>) -> Vec<u8> {
        let (text, link_edit) = (0x4000_u64, 5008_u64);
        let old = signature.unwrap_or(0);
        let mut commands = segment_command(b"__TEXT", 0, text);
        commands.extend(segment_command(b"__LINKEDIT", text, link_edit + u64::from(old)));
        if let Some(size) = signature {
            for field in [LC_CODE_SIGNATURE, 16, u32::try_from(text + link_edit).unwrap(), size] {
                commands.extend_from_slice(&field.to_le_bytes());
            }
        }
        let count = 2 + u32::from(signature.is_some());
        let mut bytes = Vec::new();
        let header = [
            MACH_O_64,
            CPU_ARM64,
            0,
            MH_EXECUTE,
            count,
            u32::try_from(commands.len()).unwrap(),
            0,
            0,
        ];
        for field in header {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        bytes.extend(commands);
        bytes.extend(crate::testing::binary());
        bytes.resize(usize::try_from(text).unwrap(), 0xab);
        bytes.resize(usize::try_from(text + link_edit).unwrap(), 0xcd);
        bytes.resize(bytes.len() + old as usize, 0xef);
        bytes
    }

    fn be32(bytes: &[u8], at: usize) -> usize {
        u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn a_mach_o_copy_gets_a_signature_that_covers_each_byte_before_it_and_ends_the_file() {
        let folder = crate::testing::folder("a_mach_o_copy_gets_a_signature");
        std::fs::write(folder.join("main.js"), "console.log(1);\n").unwrap();
        std::fs::write(folder.join("binary"), mach_o(Some(300))).unwrap();
        let program = Program::compile(&folder.join("main.js"), &[]).unwrap();

        program
            .write_executable(&folder.join("binary"), &folder.join("app"))
            .unwrap();

        let bytes = std::fs::read(folder.join("app")).unwrap();
        let (_, command) = commands_of(&bytes)
            .find(|(command, _)| *command == LC_CODE_SIGNATURE)
            .unwrap();
        let start = u32_at(&bytes, command + 8).unwrap() as usize;
        let size = u32_at(&bytes, command + 12).unwrap() as usize;
        assert_eq!((start + size, start % 16), (bytes.len(), 0));
        assert_ne!(start % CODE_PAGE, 0, "the last hashed page is partial");
        let directory = &bytes[start + be32(&bytes, start + 16)..];
        assert_eq!(
            (be32(directory, 32), be32(directory, 28)),
            (start, start.div_ceil(CODE_PAGE))
        );
        for (page, hash) in bytes[..start].chunks(CODE_PAGE).enumerate() {
            let at = be32(directory, 16) + page * 32;
            assert_eq!(&directory[at..at + 32], Sha256::digest(hash).as_slice(), "page {page}");
        }
        let link_edit = segment(&bytes, b"__LINKEDIT\0").unwrap();
        let (vm_size, offset, file_size) = (
            u64_at(&bytes, link_edit + 32).unwrap(),
            u64_at(&bytes, link_edit + 40).unwrap(),
            u64_at(&bytes, link_edit + 48).unwrap(),
        );
        assert_eq!(offset + file_size, bytes.len() as u64);
        assert!(vm_size % MACH_O_PAGE == 0 && vm_size >= file_size);
        assert_eq!(
            Program::read(&folder.join("app")).unwrap().unwrap().entry(),
            program.entry()
        );
    }

    #[test]
    fn an_arm64_binary_without_a_signature_is_refused() {
        let (error, written) = write_onto("an_arm64_binary_without_a_signature_is_refused", &mach_o(None));

        assert!(
            error.ends_with(
                "binary is an arm64 binary without a code signature, so its copy would not run: give a signed one"
            ),
            "{error}"
        );
        assert!(!written);
    }

    #[test]
    fn a_signature_that_does_not_end_the_file_is_refused() {
        let mut binary = mach_o(Some(300));
        binary.extend_from_slice(b"more");

        let (error, written) = write_onto("a_signature_that_does_not_end_the_file_is_refused", &binary);

        assert!(
            error.ends_with("binary has a code signature that does not end the file"),
            "{error}"
        );
        assert!(!written);
    }

    #[test]
    fn a_binary_without_a_stamp_is_refused() {
        let decoys: [&[u8]; 6] = [
            b"kvik engine 0123456789abcdef layout 3",
            b"kvik engin 0123456789abcdef layout 3\0",
            b"kvik engine 0123456789ABCDEF layout 3\0",
            b"kvik engine 0123456789abcde layout 3\0",
            b"kvik engine 0123456789abcdef layout \0",
            b"kvik engine 0123456789abcdef layout 3333333333333333333333333333333333333333333333\0",
        ];
        let decoy: Vec<u8> = decoys.iter().flat_map(|decoy| [MARKER, decoy].concat()).collect();

        let (error, written) = write_onto("a_binary_without_a_stamp_is_refused", &decoy);

        assert!(
            error.ends_with("binary is no kvik binary: it has no engine stamp"),
            "{error}"
        );
        assert!(!written);
    }

    #[test]
    fn a_binary_of_another_engine_is_refused() {
        let other = [MARKED.as_slice(), MARKER, b"kvik engine 0123456789abcdef layout 3\0"].concat();

        let (error, written) = write_onto("a_binary_of_another_engine_is_refused", &other);

        assert!(
            error.ends_with(&format!(
                "binary runs kvik engine 0123456789abcdef layout 3, and this kvik writes bytecode for {}: give a kvik \
                 binary of the same engine",
                stamp()
            )),
            "{error}"
        );
        assert!(!written);
    }
}
