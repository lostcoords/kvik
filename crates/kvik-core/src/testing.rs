//! The test helpers of kvik and of the crates that extend it: a test folder, a runtime with its own cache, and the
//! check of a native module against its declaration.

#![expect(clippy::panic, clippy::unwrap_used, reason = "a test helper fails by panicking")]

use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Options, Runtime};

/// A new empty folder for the test `name`, below the temporary folder. Each call gives its own folder, also for a
/// name that another call used, so tests that run at the same time never share one. The first call of a process also
/// calls [`remove_folders_of_ended_processes`].
///
/// # Panics
///
/// Panics when the folder cannot be removed, made, or canonicalized.
pub fn folder(name: &str) -> PathBuf {
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static SWEEP: Once = Once::new();
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    SWEEP.call_once(remove_folders_of_ended_processes);
    let folder = std::env::temp_dir()
        .join(format!("kvik-tests-{}", std::process::id()))
        .join(format!("{name}-{call}"));
    match std::fs::remove_dir_all(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        result => result.unwrap_or_else(|error| panic!("cannot remove test folder {}: {error}", folder.display())),
    }
    std::fs::create_dir_all(&folder)
        .unwrap_or_else(|error| panic!("cannot create test folder {}: {error}", folder.display()));
    // External: on macOS the temporary folder is a symbolic link, and a command reports the canonical path.
    folder
        .canonicalize()
        .unwrap_or_else(|error| panic!("cannot canonicalize test folder {}: {error}", folder.display()))
}

/// Remove each `kvik-tests-<pid>` folder of the temporary folder whose process has ended, and skip a folder that
/// cannot be removed.
pub fn remove_folders_of_ended_processes() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix("kvik-tests-"))
            .and_then(|pid| pid.parse::<i32>().ok())
            .filter(|pid| *pid > 0)
            .and_then(rustix::process::Pid::from_raw)
        else {
            continue;
        };
        if rustix::process::test_kill_process(pid) == Err(rustix::io::Errno::SRCH) {
            _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// The data of a stand-in binary that [`crate::Program::write_executable`] takes: no machine code, and the engine
/// stamp of this kvik.
pub fn binary() -> Vec<u8> {
    [b"not a binary ".as_slice(), &crate::program::MARKED].concat()
}

/// A runtime whose strip cache is in the test folder of `name`.
///
/// # Panics
///
/// Panics when the folder or the runtime cannot start.
pub fn runtime(name: &str) -> Runtime {
    Runtime::new(Options {
        cache: Some(folder(name)),
        ..Options::default()
    })
    .unwrap()
}

/// Check that the native module `module` of `runtime` exports the functions and the classes that its block in
/// `declarations` declares, and no others.
///
/// # Panics
///
/// Panics when the declaration has no names, or when the two lists differ.
pub async fn assert_native_declaration(runtime: &Runtime, module: &'static str, declarations: &str) {
    let exported = runtime
        .settle(
            |ctx| ctx.import(module),
            |ctx, namespace| {
                let namespace = namespace.as_object().ok_or(crate::Error::Stopped)?;
                let mut names = crate::error::caught(ctx, namespace.keys())?;
                names.sort_unstable();
                Ok(names)
            },
        )
        .await
        .unwrap();
    let declared = declared_names(declarations, module);
    assert_ne!(declared, Vec::<String>::new(), "{module} declares no names");
    assert_eq!(exported, declared, "{module}");
}

/// Run `source` as the module `main.ts` in the test folder of `name`, and give the text that it puts in
/// `globalThis.result`.
///
/// # Panics
///
/// Panics when the module fails, or when it puts no text in `globalThis.result`.
pub async fn run_module(runtime: &Runtime, name: &str, source: &str) -> String {
    let path = folder(&format!("{name}-module")).join("main.ts");
    std::fs::write(&path, source).unwrap();
    runtime.import(path.to_str().unwrap()).await.unwrap();
    global(runtime, "result")
}

/// The text of `globalThis[name]`.
///
/// # Panics
///
/// Panics when the global is no string.
pub fn global(runtime: &Runtime, name: &str) -> String {
    runtime
        .with(|ctx| {
            let value = crate::error::caught(ctx, ctx.globals().get::<kvik_engine::Value<'_>>(name))?;
            crate::error::caught(ctx, kvik_engine::FromJs::from_js(&value))
        })
        .unwrap()
}

/// The names of the functions and the classes that the block `declare module "<module>"` of `declarations` exports,
/// sorted, each once: an overload declares its name again. Without the block, no names.
fn declared_names(declarations: &str, module: &str) -> Vec<String> {
    let opening = format!("declare module \"{module}\" {{");
    let Some(start) = declarations.find(&opening) else {
        return Vec::new();
    };
    let block = declarations[start..].split("\n}\n").next().unwrap_or_default();
    let mut names: Vec<String> = block
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("export function ")
                .or_else(|| line.strip_prefix("export class "))
        })
        .map(|line| line.split(['(', '<', ' ']).next().unwrap_or_default().to_owned())
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}
