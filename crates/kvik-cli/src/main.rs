//! The binary `kvik`. `kvik <file> [arguments...]` runs a JavaScript or TypeScript program with every module of
//! kvik, `kvik test` runs test files, and `kvik compile` writes one executable. A compiled executable runs its program
//! with each of its arguments. The spec is `docs/cli.md`.

use std::convert::Infallible;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use kvik::{Options, Program, Runtime};

mod target;

const USAGE: &str = "\
Usage: kvik [--jitless] [--jit-report] <file> [arguments...]
       kvik test [--jitless] [--test-name-pattern <pattern>] [--test-only] [patterns...]
       kvik compile [--output <path>] [--include <path>]... [--target <name> | --target-binary <path>] <file>

Run <file>, a .ts or .js file. Each argument after <file> goes to the program.
  --jitless     Run each function in the interpreter, as node --jitless does.
  --jit-report  At exit, print the functions that ran most in the interpreter, and why.

Commands:
  test [patterns...]         Run the node:test files of each glob or folder, or of the current folder, as node --test.
                             --test-name-pattern <pattern>  Run only the tests whose name matches. It can repeat.
                             --test-skip-pattern <pattern>  Skip the tests whose name matches. It can repeat.
                             --test-only                    Run only the tests with `only`.
                             --test-concurrency <n>         Run <n> files at once.
                             --test-timeout <ms>            Fail each test that runs longer.
                             --jitless                      Run the files with --jitless. It comes first.
  compile <file>             Write one executable that runs <file>.
                             -o, --output <path>     The executable. The default is inferred from the name of <file>.
                             --include <path>        Add a module that no static import reaches. It can repeat.
                             --target <name>         Build for linux-x64, linux-arm64, darwin-x64, or darwin-arm64:
                                                     download the kvik of this release for it, once.
                             --target-binary <path>  Build on this kvik binary, such as one for another platform.

Options:
  -h, --help     Print this help.
  -V, --version  Print the version.
";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Run {
        file: String,
        args: Vec<String>,
        /// The flags of the runtime, which `process.execArgv` gives: `--jitless` and `--jit-report`.
        flags: Vec<String>,
    },
    Test {
        args: Vec<String>,
        /// The flags of the runtime that each test file runs with: `--jitless`.
        flags: Vec<String>,
    },
    Compile {
        file: String,
        output: Option<PathBuf>,
        includes: Vec<PathBuf>,
        /// The kvik binary that the executable copies; the default is the running one.
        binary: Option<Binary>,
    },
    Help,
    Version,
}

/// The kvik binary that `kvik compile` copies, other than the running one.
#[derive(Debug, PartialEq, Eq)]
enum Binary {
    /// The release binary of a platform: `--target`.
    Target(String),
    /// A binary file: `--target-binary`.
    File(PathBuf),
}

/// Set `binary` to `chosen`, the first time that compile gets `--target` or `--target-binary`.
fn choose(binary: &mut Option<Binary>, chosen: Binary) -> Result<(), String> {
    match binary.replace(chosen) {
        Some(_) => Err("compile takes one --target or --target-binary".to_owned()),
        None => Ok(()),
    }
}

/// The command of `arguments`, which have no program name: a command such as `test`, or else a program to run, as
/// `node <file>` runs one. A bad command line gives the text of its fault.
fn parse(arguments: impl Iterator<Item = String>) -> Result<Command, String> {
    let mut arguments = arguments.peekable();
    match arguments.peek().map(String::as_str) {
        Some("-h" | "--help") => Ok(Command::Help),
        Some("-V" | "--version") => Ok(Command::Version),
        Some("test") => {
            arguments.next();
            let mut flags = Vec::new();
            while let Some(flag) = arguments.next_if(|argument| argument == "--jitless") {
                flags.push(flag);
            }
            Ok(Command::Test {
                args: arguments.collect(),
                flags,
            })
        }
        Some("compile") => {
            arguments.next();
            let (mut file, mut output, mut includes, mut binary) = (None, None, Vec::new(), None);
            while let Some(argument) = arguments.next() {
                match argument.as_str() {
                    "-o" | "--output" => output = Some(PathBuf::from(arguments.next().ok_or("--output needs a path")?)),
                    flag if flag.starts_with("--output=") => output = Some(PathBuf::from(&flag["--output=".len()..])),
                    "--include" => includes.push(PathBuf::from(arguments.next().ok_or("--include needs a path")?)),
                    flag if flag.starts_with("--include=") => includes.push(PathBuf::from(&flag["--include=".len()..])),
                    "--target" => {
                        let name = arguments.next().ok_or("--target needs a name")?;
                        choose(&mut binary, Binary::Target(name))?;
                    }
                    flag if flag.starts_with("--target=") => {
                        choose(&mut binary, Binary::Target(flag["--target=".len()..].to_owned()))?;
                    }
                    "--target-binary" => {
                        let path = arguments.next().ok_or("--target-binary needs a path")?;
                        choose(&mut binary, Binary::File(PathBuf::from(path)))?;
                    }
                    flag if flag.starts_with("--target-binary=") => {
                        choose(
                            &mut binary,
                            Binary::File(PathBuf::from(&flag["--target-binary=".len()..])),
                        )?;
                    }
                    flag if flag.starts_with('-') => return Err(format!("compile has no option {flag}")),
                    path if file.is_none() => file = Some(path.to_owned()),
                    extra => return Err(format!("compile takes one file, and {extra} is a second one")),
                }
            }
            Ok(Command::Compile {
                file: file.ok_or("compile needs a file")?,
                output,
                includes,
                binary,
            })
        }
        _ => {
            let mut flags = Vec::new();
            let file = loop {
                match arguments.next() {
                    Some(flag) if flag == "--jitless" || flag == "--jit-report" => flags.push(flag),
                    Some(flag) if flag == "--" => break arguments.next(),
                    Some(flag) if flag.starts_with('-') => return Err(format!("kvik has no option {flag}")),
                    file => break file,
                }
            };
            Ok(Command::Run {
                file: file.ok_or("give a file to run, or a command")?,
                args: arguments.collect(),
                flags,
            })
        }
    }
}

/// Write `text` to stderr. A closed stderr has no reader, so a failed write is lost.
fn warn(text: &str) {
    _ = writeln!(io::stderr(), "{text}");
}

/// End the process with `code`. It ends with no unwind and runs no drop, so it restores the terminal of `kvik:tui` and
/// writes the buffered output first.
fn end(code: i32) -> ! {
    kvik::tui::restore();
    kvik::process::restore_terminals();
    _ = io::stdout().flush();
    _ = io::stderr().flush();
    std::process::exit(code);
}

/// Restore the terminal, write `text` to stderr, and end the process with `code`, or with 1 when `code` is 0: the
/// exit code that `process` gives a fault, as Node does.
fn fail(text: &str, code: i32) -> ! {
    kvik::tui::restore();
    warn(text);
    end(if code == 0 { 1 } else { code });
}

fn main() -> ExitCode {
    let arguments = match std::env::args_os()
        .skip(1)
        .map(std::ffi::OsString::into_string)
        .collect()
    {
        Ok(arguments) => arguments,
        Err(argument) => {
            warn(&format!("kvik: the argument {} is not valid UTF-8", argument.display()));
            return ExitCode::from(2);
        }
    };
    let program = match std::env::current_exe().and_then(|executable| Program::read(&executable)) {
        Ok(program) => program,
        Err(error) => {
            warn(&format!("kvik: {error}"));
            return ExitCode::FAILURE;
        }
    };
    if let Some(program) = program {
        return on_engine_thread(async move || run_program(program, arguments).await);
    }
    let command = match parse(Vec::<String>::into_iter(arguments)) {
        Ok(Command::Help) => {
            _ = io::stdout().write_all(USAGE.as_bytes());
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            _ = writeln!(io::stdout(), "kvik {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(fault) => {
            warn(&format!("kvik: {fault}\n\n{USAGE}"));
            return ExitCode::from(2);
        }
        Ok(command) => command,
    };
    if let Command::Run { flags, .. } | Command::Test { flags, .. } = &command {
        kvik::engine::configure_jit(
            !flags.iter().any(|flag| flag == "--jitless"),
            flags.iter().any(|flag| flag == "--jit-report"),
        );
    }
    on_engine_thread(async move || match command {
        Command::Run { file, args, flags } => run(&file, args, flags).await,
        Command::Test { args, flags } => test(args, flags).await,
        Command::Compile {
            file,
            output,
            includes,
            binary,
        } => compile(&file, output, &includes, binary).await,
        Command::Help | Command::Version => 0,
    })
}

/// Run `work` on a thread with the stack of the engine and a local event loop, and end the process with its exit code.
fn on_engine_thread(work: impl AsyncFnOnce() -> i32 + Send + 'static) -> ExitCode {
    let thread = std::thread::Builder::new()
        .name("kvik".to_owned())
        .stack_size(kvik::THREAD_STACK)
        .spawn(move || -> Infallible {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build_local(tokio::runtime::LocalOptions::default());
            end(match runtime {
                Ok(runtime) => runtime.block_on(work()),
                Err(error) => {
                    warn(&format!("kvik: the event loop did not start: {error}"));
                    1
                }
            })
        });
    match thread.map(std::thread::JoinHandle::join) {
        Ok(Ok(never)) => match never {},
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(error) => {
            warn(&format!("kvik: the thread of the engine did not start: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Run the program `file` with `args` and the runtime `flags`, and give its exit code.
async fn run(file: &str, args: Vec<String>, flags: Vec<String>) -> i32 {
    let path = match std::fs::canonicalize(file) {
        Ok(path) => path,
        Err(error) => {
            warn(&format!("kvik: cannot read {file}: {error}"));
            return 1;
        }
    };
    let Some(path) = path.to_str() else {
        warn(&format!("kvik: the path {} is not valid UTF-8", path.display()));
        return 1;
    };
    run_main(path, file, path, args, flags, Options::default()).await
}

/// Run the compiled `program` with `args`, and give its exit code.
async fn run_program(program: Program, args: Vec<String>) -> i32 {
    let entry = program.entry();
    let shown = program.entry_path().to_string_lossy().into_owned();
    let options = Options {
        program: Some(program),
        ..Options::default()
    };
    run_main(&entry, &entry, &shown, args, Vec::new(), options).await
}

/// Run the main module `path`, which the user knows as `file` and `process.argv` shows as `main`, with `args` and the
/// runtime `flags` in a runtime of `options`, and give the exit code.
async fn run_main(path: &str, file: &str, main: &str, args: Vec<String>, flags: Vec<String>, options: Options) -> i32 {
    let runtime = match start(Some(main), args, flags, options).await {
        Ok(runtime) => runtime,
        Err(error) => {
            warn(&format!("kvik: the runtime did not start: {error}"));
            return 1;
        }
    };
    let exit_code = kvik::process::exit_code(&runtime);
    let code = exit_code.clone();
    runtime.set_fault_function(move |error| fail(&error.to_string(), code()));
    kvik::process::set_exit_function(&runtime, |code| end(code));

    let mut main: Option<Main> = match runtime.start_main(path) {
        Ok(main) => Some(Box::pin(main)),
        Err(error) => fail(&error.to_string(), exit_code()),
    };
    loop {
        if let Err(error) = idle(&runtime, &mut main).await {
            fail(&error.to_string(), exit_code());
        }
        match kvik::process::emit_before_exit(&runtime) {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => fail(&error.to_string(), exit_code()),
        }
    }
    if let Err(error) = idle(&runtime, &mut main).await {
        fail(&error.to_string(), exit_code());
    }
    if main.is_some() && exit_code() == 0 {
        warn(&format!("kvik: the top-level await of {file} never settled"));
    }
    let unsettled = main.is_some().then_some(UNSETTLED);
    if let Err(error) = kvik::process::emit_exit(&runtime, unsettled) {
        fail(&error.to_string(), exit_code());
    }
    exit_code()
}

/// The end of the main module, which `kvik <file>` waits for beside the event loop.
type Main = std::pin::Pin<Box<dyn Future<Output = Result<(), kvik::Error>>>>;

/// Wait until the event loop of `runtime` is idle. The main module that ends meanwhile becomes `None`; one whose promise
/// the engine freed counts as waiting. Its failure went to the fault function already, which ended the program.
async fn idle(runtime: &Runtime, main: &mut Option<Main>) -> Result<(), kvik::Error> {
    let ended = match main.as_mut() {
        Some(module) => tokio::select! {
            biased;
            result = module.as_mut() => Some(result),
            () = runtime.wait_for_idle() => None,
        },
        None => None,
    };
    match ended {
        None => {}
        Some(Err(kvik::Error::Unsettled)) => *main = Some(Box::pin(std::future::pending())),
        Some(result) => {
            *main = None;
            result?;
        }
    }
    runtime.wait_for_idle().await;
    Ok(())
}

/// The exit code of Node for a top-level `await` that never settles.
const UNSETTLED: i32 = 13;

/// Run the test files of `args`, as `node --test` does with its patterns and flags, and give the exit code: the runner of
/// `kvik_test` runs each file in its own `kvik <file>`.
async fn test(args: Vec<String>, flags: Vec<String>) -> i32 {
    let options = Options {
        internal_imports: true,
        ..Options::default()
    };
    run_main(
        kvik::test::RUNNER,
        "kvik test",
        kvik::test::RUNNER,
        args,
        flags,
        options,
    )
    .await
}

/// Write the executable of the program `file`, with the modules of `includes`, to `output` or its inferred name, on a
/// copy of `binary` or of the running kvik, and give the exit code.
async fn compile(file: &str, output: Option<PathBuf>, includes: &[PathBuf], binary: Option<Binary>) -> i32 {
    let output = match output {
        Some(output) if output.as_os_str().to_string_lossy().ends_with('/') => output.join(inferred_name(file)),
        Some(output) => output,
        None => PathBuf::from(inferred_name(file)),
    };
    if let Err(error) = prepare_output(&output) {
        warn(&format!("kvik: {error}"));
        return 1;
    }
    let written = match Program::compile(Path::new(file), includes) {
        Ok(program) => match binary {
            Some(Binary::Target(name)) => target::binary(&name).await,
            Some(Binary::File(path)) => Ok(path),
            None => std::env::current_exe().map_err(|error| format!("cannot find the kvik binary: {error}")),
        }
        .and_then(|binary| {
            program
                .write_executable(&binary, &output)
                .map_err(|error| error.to_string())
        }),
        Err(error) => Err(error.to_string()),
    };
    match written {
        Ok(()) => {
            warn(&format!("Compile {file} to {}", output.display()));
            0
        }
        Err(error) => {
            warn(&format!("kvik: {error}"));
            1
        }
    }
}

/// Make room for the executable `output`: a folder and a file that is no compiled program stop the compile, an old
/// compiled program stays until the new one replaces it, and a missing parent folder comes.
fn prepare_output(output: &Path) -> Result<(), String> {
    if output.is_dir() {
        return Err(format!(
            "cannot compile to {} because a folder of that name exists: give --output another name",
            output.display()
        ));
    }
    if output.exists() {
        if !matches!(Program::read(output), Ok(Some(_))) {
            return Err(format!(
                "cannot compile to {} because the file exists and is no compiled program: remove it, or give --output \
                 another name",
                output.display()
            ));
        }
        return Ok(());
    }
    match output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        Some(parent) if parent.is_file() => Err(format!(
            "cannot compile to {} because its parent {} is a file: give --output another name",
            output.display(),
            parent.display()
        )),
        Some(parent) => {
            std::fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))
        }
        None => Ok(()),
    }
}

/// The name of the executable of `file`: the file name without its extension, else the name of its folder for `main`,
/// `mod`, `index`, and `cli`, and without a version after an `@` that does not start it.
fn inferred_name(file: &str) -> String {
    let path = Path::new(file);
    let stem = path
        .file_stem()
        .map_or_default(|stem| stem.to_string_lossy().into_owned());
    let mut name = if matches!(stem.as_str(), "main" | "mod" | "index" | "cli") {
        std::path::absolute(path)
            .ok()
            .and_then(|path| {
                path.parent()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or(stem)
    } else {
        stem
    };
    if let Some(at) = name.find('@').filter(|at| *at > 0) {
        name.truncate(at);
    }
    name
}

/// A runtime of `options` with every module of kvik, the path of the main module, the arguments of the program, and
/// the runtime `flags`.
async fn start(
    main: Option<&str>,
    args: Vec<String>,
    flags: Vec<String>,
    options: Options,
) -> Result<Runtime, kvik::Error> {
    let runtime = Runtime::new(options)?;
    if let Some(main) = main {
        kvik::process::set_main(&runtime, main);
    }
    kvik::process::set_args(&runtime, args);
    kvik::process::set_exec_args(&runtime, flags);
    kvik::install(&runtime).await?;
    kvik::tui::install(&runtime, kvik::tui::Terminal::Auto).await?;
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::{Binary, Command, inferred_name, parse};

    fn parsed(line: &[&str]) -> Result<Command, String> {
        parse(line.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn each_argument_after_the_file_goes_to_the_program() {
        assert_eq!(
            parsed(&["main.ts", "--help", "-V", "x"]),
            Ok(Command::Run {
                file: "main.ts".to_owned(),
                args: vec!["--help".to_owned(), "-V".to_owned(), "x".to_owned()],
                flags: Vec::new(),
            })
        );
    }

    #[test]
    fn the_name_of_an_executable_is_inferred_from_the_file() {
        let names: Vec<String> = [
            "server.ts",
            "tools/abc/main.ts",
            "abc/mod.js",
            "abc/index.ts",
            "abc/cli.ts",
            "abc@0.1.0.ts",
            "@abc.ts",
        ]
        .into_iter()
        .map(inferred_name)
        .collect();

        assert_eq!(names, ["server", "abc", "abc", "abc", "abc", "abc", "@abc"]);
    }

    #[test]
    fn compile_takes_its_options_in_any_order() {
        assert_eq!(
            parsed(&[
                "compile",
                "--include",
                "a.ts",
                "main.ts",
                "-o",
                "out",
                "--include=b.ts",
                "--target-binary",
                "k"
            ]),
            Ok(Command::Compile {
                file: "main.ts".to_owned(),
                output: Some("out".into()),
                includes: vec!["a.ts".into(), "b.ts".into()],
                binary: Some(Binary::File("k".into())),
            })
        );
        assert_eq!(
            parsed(&["compile", "--target-binary=k", "main.ts"]),
            Ok(Command::Compile {
                file: "main.ts".to_owned(),
                output: None,
                includes: Vec::new(),
                binary: Some(Binary::File("k".into())),
            })
        );
        assert_eq!(
            parsed(&["compile", "--target", "linux-x64", "main.ts"]),
            Ok(Command::Compile {
                file: "main.ts".to_owned(),
                output: None,
                includes: Vec::new(),
                binary: Some(Binary::Target("linux-x64".to_owned())),
            })
        );
        assert_eq!(
            parsed(&["compile", "--target=linux-x64", "--target-binary", "k", "main.ts"]),
            Err("compile takes one --target or --target-binary".to_owned())
        );
        assert_eq!(
            parsed(&["compile", "main.ts", "other.ts"]),
            Err("compile takes one file, and other.ts is a second one".to_owned())
        );
    }

    #[test]
    fn the_flags_of_the_runtime_come_before_the_file_and_the_others_go_to_the_program() {
        assert_eq!(
            parsed(&["--jitless", "--jit-report", "main.ts", "--jitless"]),
            Ok(Command::Run {
                file: "main.ts".to_owned(),
                args: vec!["--jitless".to_owned()],
                flags: vec!["--jitless".to_owned(), "--jit-report".to_owned()],
            })
        );
        assert_eq!(
            parsed(&["test", "--jitless", "--test-name-pattern", "--jitless"]),
            Ok(Command::Test {
                args: vec!["--test-name-pattern".to_owned(), "--jitless".to_owned()],
                flags: vec!["--jitless".to_owned()],
            })
        );
        assert_eq!(
            parsed(&["--jitless", "--", "test", "x"]),
            Ok(Command::Run {
                file: "test".to_owned(),
                args: vec!["x".to_owned()],
                flags: vec!["--jitless".to_owned()],
            })
        );
    }

    #[test]
    fn a_flag_before_the_file_is_a_fault_of_the_command_line() {
        assert_eq!(
            parsed(&["--watch", "main.ts"]),
            Err("kvik has no option --watch".to_owned())
        );
    }
}
