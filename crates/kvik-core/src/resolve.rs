//! The resolution of the module names of Node: relative and absolute paths, and packages of `node_modules` with
//! their `exports`, `imports`, and `main`, for an `import` (the ESM algorithm: exact files) and for a `require` (the
//! CommonJS one: extensions and `index` files). A path is the real path of its file, as Node gives it, so a package
//! that pnpm links is one module. Each `package.json` and each real path is read once, as Node caches them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kvik_engine::{Ctx, Thrown};

use crate::json::{self, Json};
use crate::program::normal;

/// The modules of Node 26, which a bare name such as `fs` names before a package of `node_modules`.
const NODE_MODULES: &[&str] = &[
    "_http_agent",
    "_http_client",
    "_http_common",
    "_http_incoming",
    "_http_outgoing",
    "_http_server",
    "_tls_common",
    "_tls_wrap",
    "assert",
    "assert/strict",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "dns/promises",
    "domain",
    "events",
    "fs",
    "fs/promises",
    "http",
    "http2",
    "https",
    "inspector",
    "inspector/promises",
    "module",
    "net",
    "os",
    "path",
    "path/posix",
    "path/win32",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "readline/promises",
    "repl",
    "stream",
    "stream/consumers",
    "stream/promises",
    "stream/web",
    "string_decoder",
    "sys",
    "timers",
    "timers/promises",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "util/types",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// How a module file runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// An ES module: `.mjs`, `.ts`, or `.js` in a package of `"type": "module"`.
    Module,
    /// A CommonJS module: `.cjs`, or `.js` in a package of `"type": "commonjs"`.
    CommonJs,
    /// A `.js` file in a package with no `"type"`: an ES module when it has the syntax of one, else CommonJS.
    Detect,
    Json,
    /// A file that kvik does not run, such as a native addon.
    Other,
}

impl Format {
    /// The name that `moduleFormat` gives: `module`, `detect`, or `commonjs` for a file that `require` compiles.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Detect => "detect",
            _ => "commonjs",
        }
    }
}

/// Whether a name comes from an `import` or a `require`: they match other conditions of `exports`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Import,
    Require,
}

impl Kind {
    /// The conditions of `exports` and `imports` that match, besides `default`.
    fn conditions(self) -> [&'static str; 4] {
        match self {
            Self::Import => ["node", "import", "module-sync", "node-addons"],
            Self::Require => ["node", "require", "module-sync", "node-addons"],
        }
    }
}

/// A resolved name: a built-in module, such as `node:fs`, or a file.
#[derive(Debug)]
pub(crate) enum Resolved {
    Builtin(String),
    File(PathBuf, Format),
}

/// Why a name does not resolve.
#[derive(Debug)]
pub(crate) enum Failure {
    NotFound,
    /// An `import` of a folder.
    Folder(PathBuf),
    /// A package whose `exports` has no target for the subpath, `.` for its main.
    NotExported {
        subpath: String,
        package_json: PathBuf,
    },
    /// A name `#..` that the `imports` of the package, if any, does not define.
    ImportNotDefined(Option<PathBuf>),
    InvalidTarget {
        /// `exports` or `imports`.
        field: &'static str,
        target: String,
        package_json: PathBuf,
    },
    InvalidConfig(PathBuf),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("module not found"),
            Self::Folder(path) => write!(f, "directory imports are not supported: {}", path.display()),
            Self::NotExported { subpath, package_json } => write!(
                f,
                "package subpath '{subpath}' is not exported by {}",
                package_json.display()
            ),
            Self::ImportNotDefined(_) => f.write_str("package import is not defined"),
            Self::InvalidTarget {
                field,
                target,
                package_json,
            } => write!(f, "invalid {field} target '{target}' in {}", package_json.display()),
            Self::InvalidConfig(path) => write!(f, "invalid package config {}", path.display()),
        }
    }
}

/// The fields of a `package.json` that the resolution reads.
#[derive(Debug)]
struct Package {
    folder: PathBuf,
    name: Option<String>,
    main: Option<String>,
    module_type: Option<String>,
    exports: Option<Json>,
    imports: Option<Json>,
}

impl Package {
    fn json_path(&self) -> PathBuf {
        self.folder.join("package.json")
    }
}

/// The resolution of `import` and `require`, with the packages and the real paths of the folders and the files that it
/// read, and the format of
/// each file that it resolved.
#[derive(Debug, Default)]
pub(crate) struct Resolvers {
    embedded: Option<Embedded>,
    /// The `package.json` of each folder, or `None` for a folder with none.
    packages: RefCell<HashMap<PathBuf, Option<Rc<Package>>>>,
    real_paths: RefCell<HashMap<PathBuf, PathBuf>>,
    formats: RefCell<HashMap<PathBuf, Format>>,
}

/// The files of an executable, with its relocated root and its path aliases.
#[derive(Debug)]
struct Embedded {
    folder: PathBuf,
    files: HashMap<PathBuf, Option<String>>,
    directories: HashSet<PathBuf>,
    aliases: HashMap<PathBuf, PathBuf>,
}

/// What a path is, after its links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    File,
    Folder,
    Missing,
}

impl Resolvers {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Resolve and read modules only from the executable's files.
    pub(crate) fn embedded(
        folder: PathBuf,
        files: HashMap<PathBuf, Option<String>>,
        aliases: HashMap<PathBuf, PathBuf>,
        formats: HashMap<PathBuf, Format>,
    ) -> Self {
        let directories = files
            .keys()
            .flat_map(|path| path.ancestors().skip(1).map(Path::to_path_buf))
            .collect();
        Self {
            embedded: Some(Embedded {
                folder,
                files,
                directories,
                aliases,
            }),
            formats: RefCell::new(formats),
            ..Self::default()
        }
    }

    /// Read a module or package manifest from the same filesystem used for resolution.
    pub(crate) fn read(&self, path: &Path) -> std::io::Result<String> {
        match &self.embedded {
            Some(embedded) => embedded.files.get(&self.path(path)).cloned().flatten().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "file is not in the compiled program")
            }),
            None => std::fs::read_to_string(path),
        }
    }

    /// The filename shown to JavaScript for an embedded module.
    pub(crate) fn display_path(&self, path: &Path) -> PathBuf {
        match &self.embedded {
            Some(embedded) => embedded.folder.join(
                self.path(path)
                    .strip_prefix(crate::program::VIRTUAL_ROOT)
                    .unwrap_or(path),
            ),
            None => path.to_path_buf(),
        }
    }

    /// The package manifests read while resolving the graph.
    pub(crate) fn package_paths(&self) -> Vec<PathBuf> {
        self.packages
            .borrow()
            .values()
            .filter_map(|package| package.as_ref().map(|package| self.real_path(&package.json_path())))
            .collect()
    }

    /// The symlinked paths read while resolving the graph, with their final targets.
    pub(crate) fn aliases(&self) -> Vec<(PathBuf, PathBuf)> {
        let paths = self.real_paths.borrow();
        paths
            .iter()
            .filter(|(path, target)| {
                path != target
                    && path
                        .parent()
                        .and_then(|parent| paths.get(parent))
                        .zip(path.file_name())
                        .is_none_or(|(parent, name)| parent.join(name) != **target)
            })
            .map(|(path, target)| (path.clone(), target.clone()))
            .collect()
    }

    /// A relocated or aliased path in an embedded graph.
    fn path(&self, path: &Path) -> PathBuf {
        let Some(embedded) = &self.embedded else {
            return path.to_path_buf();
        };
        let path = normal(path);
        let relocated = if path.starts_with(crate::program::VIRTUAL_ROOT) {
            path.clone()
        } else if let Ok(below) = path.strip_prefix(&embedded.folder) {
            Path::new(crate::program::VIRTUAL_ROOT).join(below)
        } else {
            path.clone()
        };
        for candidate in [&path, &relocated] {
            for parent in candidate.ancestors() {
                if let Some(target) = embedded.aliases.get(parent) {
                    return normal(&target.join(candidate.strip_prefix(parent).unwrap_or(Path::new(""))));
                }
            }
        }
        relocated
    }

    /// The module that `base`, a file, names `name` for `kind`.
    pub(crate) fn resolve(&self, kind: Kind, base: &Path, name: &str) -> Result<Resolved, Failure> {
        if name.starts_with("node:") {
            return Ok(Resolved::Builtin(name.to_owned()));
        }
        if NODE_MODULES.contains(&name) {
            return Ok(Resolved::Builtin(format!("node:{name}")));
        }
        let base = self.path(base);
        let folder = base.parent().unwrap_or(Path::new("/"));
        let path = match kind {
            Kind::Import => self.import(folder, name)?,
            Kind::Require => self.require(folder, name)?,
        };
        if !path.is_absolute() {
            let builtin = path.to_string_lossy();
            let builtin = if builtin.starts_with("node:") {
                builtin.into_owned()
            } else {
                format!("node:{builtin}")
            };
            return Ok(Resolved::Builtin(builtin));
        }
        let path = self.real_path(&path);
        let known = self.format(&path);
        let format = known.unwrap_or_else(|| {
            let format = self.file_format(&path);
            self.set_format(&path, format);
            format
        });
        Ok(Resolved::File(path, format))
    }

    /// The format of the file `path`, which they resolved.
    pub(crate) fn format(&self, path: &Path) -> Option<Format> {
        self.formats.borrow().get(&self.path(path)).copied()
    }

    /// Give the file `path` the format that the load of its source found.
    pub(crate) fn set_format(&self, path: &Path, format: Format) {
        self.formats.borrow_mut().insert(self.path(path), format);
    }

    /// The file of an `import` of `name` in `folder`, as `ESM_RESOLVE` of Node finds it.
    fn import(&self, folder: &Path, name: &str) -> Result<PathBuf, Failure> {
        if let Some(path) = file_url(name) {
            return self.exact_file(&path);
        }
        if is_path(name) {
            return self.exact_file(&normal(&folder.join(name)));
        }
        if name.starts_with('#') {
            return self.package_imports(Kind::Import, folder, name);
        }
        self.package(Kind::Import, folder, name)
    }

    /// The file of a `require` of `name` in `folder`, as `require.resolve` of Node finds it.
    fn require(&self, folder: &Path, name: &str) -> Result<PathBuf, Failure> {
        if is_path(name) {
            let path = normal(&folder.join(name));
            return self.file_or_folder(&path);
        }
        if name.starts_with('#') {
            return self.package_imports(Kind::Require, folder, name);
        }
        self.package(Kind::Require, folder, name)
    }

    /// The file of the package name `name`, with a subpath or not, from `folder`: the package itself by its name, or
    /// one of `node_modules`.
    fn package(&self, kind: Kind, folder: &Path, name: &str) -> Result<PathBuf, Failure> {
        let package_name = package_name(name);
        let subpath = format!(".{}", &name[package_name.len()..]);

        if let Some(scope) = self.scope(folder)?
            && scope.name.as_deref() == Some(package_name)
            && let Some(exports) = &scope.exports
        {
            return self.package_exports(kind, &scope, &subpath, exports);
        }

        for parent in folder.ancestors() {
            if parent.file_name().is_some_and(|name| name == "node_modules") {
                continue;
            }
            let root = parent.join("node_modules").join(package_name);
            if self.entry(&root) != Entry::Folder {
                continue;
            }
            let package = self.package_json(&root)?;
            if let Some(package) = &package
                && let Some(exports) = &package.exports
            {
                return self.package_exports(kind, package, &subpath, exports);
            }
            let path = root.join(subpath.strip_prefix("./").unwrap_or_default());
            return match (kind, subpath.as_str()) {
                (Kind::Import, ".") => self.legacy_main(&root, package.as_deref()),
                (Kind::Import, _) => self.exact_file(&path),
                (Kind::Require, _) => self.file_or_folder(&path),
            };
        }
        Err(Failure::NotFound)
    }

    /// The file of the subpath `subpath` of `package`, by its `exports`.
    fn package_exports(
        &self,
        kind: Kind,
        package: &Package,
        subpath: &str,
        exports: &Json,
    ) -> Result<PathBuf, Failure> {
        let dotted = |key: &str| key.starts_with('.');
        let main_only = match exports {
            Json::Object(entries) => {
                let dots = entries.iter().filter(|(key, _)| dotted(key)).count();
                if dots != 0 && dots != entries.len() {
                    return Err(Failure::InvalidConfig(package.json_path()));
                }
                dots == 0
            }
            _ => true,
        };
        let target = if main_only {
            if subpath == "." {
                self.target(kind, package, exports, None, false)?
            } else {
                None
            }
        } else {
            self.match_key(kind, package, subpath, exports, false)?
        };
        let not_exported = || Failure::NotExported {
            subpath: subpath.to_owned(),
            package_json: package.json_path(),
        };
        let path = target.ok_or_else(not_exported)?;
        if self.is_file(&path) {
            Ok(path)
        } else {
            Err(Failure::NotFound)
        }
    }

    /// The file of the name `#..` `name` by the `imports` of the package of `folder`.
    fn package_imports(&self, kind: Kind, folder: &Path, name: &str) -> Result<PathBuf, Failure> {
        let scope = self.scope(folder)?;
        let not_defined = || Failure::ImportNotDefined(scope.as_ref().map(|scope| scope.json_path()));
        let Some(package) = &scope else {
            return Err(not_defined());
        };
        let Some(imports) = &package.imports else {
            return Err(not_defined());
        };
        let path = self
            .match_key(kind, package, name, imports, true)?
            .ok_or_else(not_defined)?;
        if !path.is_absolute() || self.is_file(&path) {
            Ok(path)
        } else {
            Err(Failure::NotFound)
        }
    }

    /// The target of `key` in the map `map` of `exports` or `imports`: its own entry, or the best pattern with `*`.
    fn match_key(
        &self,
        kind: Kind,
        package: &Package,
        key: &str,
        map: &Json,
        imports: bool,
    ) -> Result<Option<PathBuf>, Failure> {
        let Json::Object(entries) = map else {
            return Ok(None);
        };
        if key.ends_with('/') {
            return Ok(None);
        }
        if !key.contains('*')
            && let Some(target) = map.get(key)
        {
            return self.target(kind, package, target, None, imports);
        }
        let mut best: Option<(&str, &Json, &str)> = None;
        for (pattern, target) in entries {
            let Some((prefix, suffix)) = pattern.split_once('*') else {
                continue;
            };
            if suffix.contains('*')
                || !key.starts_with(prefix)
                || key == prefix
                || key.len() < pattern.len()
                || !key.ends_with(suffix)
            {
                continue;
            }
            let better = best.is_none_or(|(known, ..)| {
                let known_prefix = known.find('*').unwrap_or(known.len());
                prefix.len() > known_prefix || (prefix.len() == known_prefix && pattern.len() > known.len())
            });
            if better {
                best = Some((pattern, target, &key[prefix.len()..key.len() - suffix.len()]));
            }
        }
        match best {
            Some((_, target, matched)) => self.target(kind, package, target, Some(matched), imports),
            None => Ok(None),
        }
    }

    /// The file of the target `target` of `package`, as `PACKAGE_TARGET_RESOLVE` of Node gives it: `None` when no
    /// condition matches, or for `null`.
    fn target(
        &self,
        kind: Kind,
        package: &Package,
        target: &Json,
        matched: Option<&str>,
        imports: bool,
    ) -> Result<Option<PathBuf>, Failure> {
        let invalid = |text: &str| Failure::InvalidTarget {
            field: if imports { "imports" } else { "exports" },
            target: text.to_owned(),
            package_json: package.json_path(),
        };
        match target {
            Json::String(text) => {
                let text = match matched {
                    Some(matched) => text.replace('*', matched),
                    None => text.clone(),
                };
                let Some(rest) = text.strip_prefix("./") else {
                    if imports && (text.starts_with("node:") || NODE_MODULES.contains(&text.as_str())) {
                        return Ok(Some(PathBuf::from(text)));
                    }
                    if imports && !text.starts_with("../") && !text.starts_with('/') && !text.contains(':') {
                        return self.package(kind, &package.folder, &text).map(Some);
                    }
                    return Err(invalid(&text));
                };
                let bad = rest
                    .split(['/', '\\'])
                    .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case("node_modules"));
                if bad {
                    return Err(invalid(&text));
                }
                Ok(Some(package.folder.join(rest)))
            }
            Json::Array(targets) => {
                let mut last = Ok(None);
                for target in targets {
                    match self.target(kind, package, target, matched, imports) {
                        Ok(None) => last = Ok(None),
                        Err(error @ Failure::InvalidTarget { .. }) => last = Err(error),
                        found => return found,
                    }
                }
                last
            }
            Json::Object(entries) => {
                for (condition, target) in entries {
                    if (condition == "default" || kind.conditions().contains(&condition.as_str()))
                        && let Some(path) = self.target(kind, package, target, matched, imports)?
                    {
                        return Ok(Some(path));
                    }
                }
                Ok(None)
            }
            Json::Null => Ok(None),
            Json::Other => Err(invalid("")),
        }
    }

    /// `path` as a file, a file with the extension `.js`, `.json`, or `.node`, or a folder with its `main` or its
    /// `index` file, as `require` finds it.
    fn file_or_folder(&self, path: &Path) -> Result<PathBuf, Failure> {
        let as_file = |base: &Path| {
            ["", ".js", ".json", ".node"].into_iter().find_map(|suffix| {
                let mut file = base.as_os_str().to_owned();
                file.push(suffix);
                Some(PathBuf::from(file)).filter(|file| self.is_file(file))
            })
        };
        let index = |folder: &Path| {
            ["index.js", "index.json", "index.node"]
                .into_iter()
                .map(|index| folder.join(index))
                .find(|file| self.is_file(file))
        };
        if let Some(file) = as_file(path) {
            return Ok(file);
        }
        if self.entry(path) != Entry::Folder {
            return Err(Failure::NotFound);
        }
        if let Some(main) = self.package_json(path)?.and_then(|package| package.main.clone()) {
            let main = normal(&path.join(main));
            if let Some(file) = as_file(&main).or_else(|| index(&main)) {
                return Ok(file);
            }
        }
        index(path).ok_or(Failure::NotFound)
    }

    /// The package of the scope of `folder`: the nearest `package.json` up to a folder `node_modules`.
    fn scope(&self, folder: &Path) -> Result<Option<Rc<Package>>, Failure> {
        for parent in folder.ancestors() {
            if let Some(package) = self.package_json(parent)? {
                return Ok(Some(package));
            }
            if parent.file_name().is_some_and(|name| name == "node_modules") {
                break;
            }
        }
        Ok(None)
    }

    /// The `package.json` of `folder`, read once.
    fn package_json(&self, folder: &Path) -> Result<Option<Rc<Package>>, Failure> {
        if let Some(known) = self.packages.borrow().get(folder) {
            return Ok(known.clone());
        }
        let file = folder.join("package.json");
        let package = match self.read(&file) {
            Ok(text) => {
                let json = json::parse(&text).ok_or_else(|| Failure::InvalidConfig(file.clone()))?;
                let text_of = |key: &str| json.get(key).and_then(Json::as_str).map(str::to_owned);
                Some(Rc::new(Package {
                    folder: folder.to_path_buf(),
                    name: text_of("name"),
                    main: text_of("main"),
                    module_type: text_of("type"),
                    exports: json.get("exports").filter(|exports| **exports != Json::Null).cloned(),
                    imports: json.get("imports").filter(|imports| **imports != Json::Null).cloned(),
                }))
            }
            Err(_) => None,
        };
        self.packages.borrow_mut().insert(folder.to_path_buf(), package.clone());
        Ok(package)
    }

    /// The real path of `path`, without links: the real path of its folder, which is read once, and its name, or the
    /// target of its link.
    fn real_path(&self, path: &Path) -> PathBuf {
        if self.embedded.is_some() {
            return self.path(path);
        }
        if let Some(real) = self.real_paths.borrow().get(path) {
            return real.clone();
        }
        let real = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => {
                let joined = self.real_path(parent).join(name);
                if std::fs::symlink_metadata(&joined).is_ok_and(|metadata| metadata.is_symlink()) {
                    std::fs::canonicalize(&joined).unwrap_or(joined)
                } else {
                    joined
                }
            }
            _ => path.to_path_buf(),
        };
        self.real_paths.borrow_mut().insert(path.to_path_buf(), real.clone());
        real
    }

    /// The format of the file `path`, by its extension and the `type` of its package.
    pub(crate) fn file_format(&self, path: &Path) -> Format {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("mjs" | "ts" | "mts") => Format::Module,
            Some("cjs") => Format::CommonJs,
            Some("json") => Format::Json,
            Some("js") | None => {
                let folder = path.parent().unwrap_or(Path::new("/"));
                let scope = self.scope(folder).ok().flatten();
                match scope.as_ref().and_then(|scope| scope.module_type.as_deref()) {
                    Some("module") => Format::Module,
                    Some("commonjs") => Format::CommonJs,
                    _ => Format::Detect,
                }
            }
            Some(_) => Format::Other,
        }
    }

    /// What `path` is, after its links.
    fn entry(&self, path: &Path) -> Entry {
        if let Some(embedded) = &self.embedded {
            let path = self.path(path);
            return if embedded.files.contains_key(&path) {
                Entry::File
            } else if embedded.directories.contains(&path) {
                Entry::Folder
            } else {
                Entry::Missing
            };
        }
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => Entry::Folder,
            Ok(_) => Entry::File,
            Err(_) => Entry::Missing,
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        self.entry(path) == Entry::File
    }

    /// `path` when it is a file; a folder is an error of its own, as an `import` names files only.
    fn exact_file(&self, path: &Path) -> Result<PathBuf, Failure> {
        match self.entry(path) {
            Entry::File => Ok(path.to_path_buf()),
            Entry::Folder => Err(Failure::Folder(path.to_path_buf())),
            Entry::Missing => Err(Failure::NotFound),
        }
    }

    /// The main file of the package of `root` with no `exports`, as `legacyMainResolve` of Node finds it.
    fn legacy_main(&self, root: &Path, package: Option<&Package>) -> Result<PathBuf, Failure> {
        if let Some(main) = package.and_then(|package| package.main.as_deref()) {
            let main = normal(&root.join(main));
            for suffix in ["", ".js", ".json", ".node", "/index.js", "/index.json", "/index.node"] {
                let mut path = main.clone().into_os_string();
                path.push(suffix);
                if self.is_file(Path::new(&path)) {
                    return Ok(path.into());
                }
            }
        }
        ["index.js", "index.json", "index.node"]
            .into_iter()
            .map(|index| root.join(index))
            .find(|path| self.is_file(path))
            .ok_or(Failure::NotFound)
    }
}

/// The path of a `file:` URL.
fn file_url(name: &str) -> Option<PathBuf> {
    if !name.starts_with("file:") {
        return None;
    }
    url::Url::parse(name).ok()?.to_file_path().ok()
}

/// Whether `name` is a path: absolute, or relative with `./` or `../`.
fn is_path(name: &str) -> bool {
    name.starts_with('/') || name.starts_with("./") || name.starts_with("../") || name == "." || name == ".."
}

/// Throw the error of Node for `error`, the failure to resolve `name` from `base`, as `kind` reports it. A file that
/// is not found gives `None` for a `require`, whose message has the stack of the requires. An empty `base` is a name
/// of the host, from the working folder.
pub(crate) fn throw(ctx: Ctx<'_>, kind: Kind, failure: &Failure, name: &str, base: &str) -> Option<Thrown> {
    let working = std::env::current_dir().unwrap_or_default().join("[eval]");
    let base_path = if base.is_empty() {
        working.as_path()
    } else {
        Path::new(base)
    };
    let from = match kind {
        Kind::Import if !base.is_empty() => format!(" imported from {base}"),
        _ => String::new(),
    };
    let (code, message) = match failure {
        Failure::NotFound if kind == Kind::Require => return None,
        Failure::NotFound if !is_path(name) && file_url(name).is_none() => {
            let package = package_name(name);
            let folder = ancestors(base_path)
                .map(|folder| folder.join("node_modules").join(package))
                .find(|folder| folder.is_dir());
            match folder {
                Some(folder) if name.len() > package.len() => (
                    "ERR_MODULE_NOT_FOUND",
                    format!(
                        "Cannot find module '{}{}'{from}",
                        folder.display(),
                        &name[package.len()..]
                    ),
                ),
                _ => ("ERR_MODULE_NOT_FOUND", format!("Cannot find package '{package}'{from}")),
            }
        }
        Failure::NotFound => {
            let path =
                file_url(name).unwrap_or_else(|| normal(&base_path.parent().unwrap_or(Path::new("/")).join(name)));
            (
                "ERR_MODULE_NOT_FOUND",
                format!("Cannot find module '{}'{from}", path.display()),
            )
        }
        Failure::Folder(path) => (
            "ERR_UNSUPPORTED_DIR_IMPORT",
            format!(
                "Directory import '{}' is not supported resolving ES modules{from}",
                path.display()
            ),
        ),
        Failure::NotExported { subpath, package_json } => {
            let subpath = if subpath == "." {
                "No \"exports\" main defined".to_owned()
            } else {
                format!("Package subpath '{subpath}' is not defined by \"exports\"")
            };
            (
                "ERR_PACKAGE_PATH_NOT_EXPORTED",
                format!("{subpath} in {}{from}", package_json.display()),
            )
        }
        Failure::ImportNotDefined(package_json) => {
            let package = package_json
                .as_ref()
                .map_or_default(|file| format!(" in package {}", file.display()));
            (
                "ERR_PACKAGE_IMPORT_NOT_DEFINED",
                format!("Package import specifier \"{name}\" is not defined{package}{from}"),
            )
        }
        Failure::InvalidTarget {
            field,
            target,
            package_json,
        } => (
            "ERR_INVALID_PACKAGE_TARGET",
            format!(
                "Invalid \"{field}\" target \"{target}\" defined in the package config {}{from}",
                package_json.display()
            ),
        ),
        Failure::InvalidConfig(package_json) => (
            "ERR_INVALID_PACKAGE_CONFIG",
            format!("Invalid package config {}{from}.", package_json.display()),
        ),
    };
    Some(crate::loader::throw_coded(ctx, code, &message))
}

/// The folders that hold the file `base`, from the nearest.
fn ancestors(base: &Path) -> impl Iterator<Item = &Path> {
    base.ancestors().skip(1)
}

/// The name of the package that a bare module name asks for: its first segment, or two with a scope as in `@a/b/c`.
fn package_name(name: &str) -> &str {
    let mut end = name.len();
    let mut segments = name.match_indices('/').map(|(index, _)| index);
    if name.starts_with('@') {
        segments.next();
    }
    if let Some(index) = segments.next() {
        end = index;
    }
    &name[..end]
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Failure, Format, Kind, Resolved, Resolvers};

    fn write(folder: &Path, file: &str, text: &str) {
        let path = folder.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn file(resolved: Result<Resolved, Failure>) -> String {
        match resolved {
            Ok(Resolved::File(path, _)) => path.file_name().unwrap().to_string_lossy().into_owned(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_longest_pattern_of_exports_wins_and_the_first_matching_condition_gives_the_target() {
        let folder = crate::testing::folder("resolve-exports-patterns");
        write(
            &folder,
            "node_modules/pkg/package.json",
            r#"{ "exports": {
                "./*": "./any/*.js",
                "./lib/*": { "require": "./cjs/*.cjs", "import": "./esm/*.mjs" },
                "./lib/private/*": null
            } }"#,
        );
        for (path, text) in [
            ("any/a.js", ""),
            ("cjs/b.cjs", ""),
            ("esm/b.mjs", ""),
            ("any/lib/private/c.js", ""),
        ] {
            write(&folder, &format!("node_modules/pkg/{path}"), text);
        }
        let resolvers = Resolvers::new();
        let base = folder.join("main.js");

        assert_eq!(file(resolvers.resolve(Kind::Import, &base, "pkg/a")), "a.js");
        assert_eq!(file(resolvers.resolve(Kind::Import, &base, "pkg/lib/b")), "b.mjs");
        assert_eq!(file(resolvers.resolve(Kind::Require, &base, "pkg/lib/b")), "b.cjs");
        assert!(matches!(
            resolvers.resolve(Kind::Import, &base, "pkg/lib/private/c"),
            Err(Failure::NotExported { .. })
        ));
    }

    #[test]
    fn a_file_written_after_a_failed_resolution_resolves_at_once() {
        let folder = crate::testing::folder("resolve-later-file");
        let resolvers = Resolvers::new();
        let base = folder.join("main.js");
        assert!(matches!(
            resolvers.resolve(Kind::Require, &base, "./late"),
            Err(Failure::NotFound)
        ));

        write(&folder, "late.js", "");

        assert_eq!(file(resolvers.resolve(Kind::Require, &base, "./late")), "late.js");
        assert_eq!(
            resolvers.format(&std::fs::canonicalize(folder.join("late.js")).unwrap()),
            Some(Format::Detect)
        );
    }
}
