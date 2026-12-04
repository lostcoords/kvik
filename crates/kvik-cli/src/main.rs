//! The binary `kvik`. `kvik run <file> [arguments...]` runs a JavaScript or TypeScript program with every module of
//! kvik, as `deno run` does, and `kvik test` runs test files, as `deno test` does. The spec is `docs/cli.md`.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use kvik::Runtime;

const USAGE: &str = "\
Usage: kvik run <file> [arguments...]
       kvik test [--filter <text>] [--fail-fast] [paths...]

Run a JavaScript or TypeScript program with every module of kvik.

Commands:
  run <file> [arguments...]  Run <file>, a .ts or .js file. Each argument after <file> goes to the program.
  test [paths...]            Run the test files of each path, or of the current folder, as deno test.
                             --filter <text>  Run only the tests whose name has <text>, or matches /<pattern>/.
                             --fail-fast      Stop after the first failure.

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
    },
    Test {
        paths: Vec<PathBuf>,
        filter: Option<String>,
        fail_fast: bool,
    },
    Help,
    Version,
}

/// The command of `arguments`, which have no program name. A bad command line gives the text of its fault.
fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Command, String> {
    match arguments.next().as_deref() {
        Some("-h" | "--help") => Ok(Command::Help),
        Some("-V" | "--version") => Ok(Command::Version),
        Some("run") => match arguments.next() {
            Some(flag) if flag.starts_with('-') => Err(format!("run has no option {flag}")),
            Some(file) => Ok(Command::Run {
                file,
                args: arguments.collect(),
            }),
            None => Err("run needs a file".to_owned()),
        },
        Some("test") => {
            let (mut paths, mut filter, mut fail_fast) = (Vec::new(), None, false);
            while let Some(argument) = arguments.next() {
                match argument.as_str() {
                    "--fail-fast" => fail_fast = true,
                    "--filter" => filter = Some(arguments.next().ok_or("--filter needs a text")?),
                    flag if flag.starts_with("--filter=") => filter = Some(flag["--filter=".len()..].to_owned()),
                    flag if flag.starts_with('-') => return Err(format!("test has no option {flag}")),
                    path => paths.push(PathBuf::from(path)),
                }
            }
            Ok(Command::Test {
                paths,
                filter,
                fail_fast,
            })
        }
        Some(command) => Err(format!("no command has the name {command}")),
        None => Err("give a command".to_owned()),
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
    _ = io::stdout().flush();
    _ = io::stderr().flush();
    std::process::exit(code);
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
    // The JavaScript engine runs on the runtime of this thread, so the thread needs the stack of the engine.
    let thread = std::thread::Builder::new()
        .name("kvik".to_owned())
        .stack_size(kvik::THREAD_STACK)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build_local(tokio::runtime::LocalOptions::default());
            let code = match runtime {
                Ok(runtime) => runtime.block_on(async {
                    match command {
                        Command::Run { file, args } => run(&file, args).await,
                        Command::Test {
                            paths,
                            filter,
                            fail_fast,
                        } => test(paths, kvik_test::Options { filter, fail_fast }).await,
                        Command::Help | Command::Version => 0,
                    }
                }),
                Err(error) => {
                    warn(&format!("kvik: the event loop did not start: {error}"));
                    1
                }
            };
            end(code)
        });
    match thread.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
        Err(error) => {
            warn(&format!("kvik: the thread of the engine did not start: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// Run the program `file` with `args`, and give its exit code.
async fn run(file: &str, args: Vec<String>) -> i32 {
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
    let runtime = match start(args).await {
        Ok(runtime) => runtime,
        Err(error) => {
            warn(&format!("kvik: the runtime did not start: {error}"));
            return 1;
        }
    };
    // As in Deno, the first uncaught throw or unhandled rejection ends the program.
    runtime.set_fault_function(|fault| {
        kvik::tui::restore();
        warn(&fault.to_string());
        end(1);
    });
    kvik::process::set_exit_function(&runtime, |code| end(code));

    // An idle engine before the end of the import means a top-level `await` that never settles.
    let imported = tokio::select! {
        biased;
        imported = runtime.import_main(path) => imported,
        idle = runtime.wait_for_idle() => match idle {
            Ok(()) => {
                warn(&format!("kvik: the top-level await of {file} never settled"));
                return 1;
            }
            Err(error) => Err(error),
        },
    };
    if let Err(error) = imported.and(runtime.wait_for_idle().await) {
        kvik::tui::restore();
        warn(&error.to_string());
        return 1;
    }
    kvik::process::exit_code(&runtime)
}

/// Run the test files of `paths`, or of the current folder, with `options`, and give the exit code, as `deno test`.
async fn test(paths: Vec<PathBuf>, options: kvik_test::Options) -> i32 {
    let paths = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths
    };
    let files = match kvik_test::find_files(&paths) {
        Ok(files) => files,
        Err(error) => {
            warn(&format!("kvik: cannot read the test files: {error}"));
            return 1;
        }
    };
    if files.is_empty() {
        warn("error: No test modules found");
        return 1;
    }
    let summary = match kvik_test::run(&files, &options, async || start(Vec::new()).await, &mut io::stdout()).await {
        Ok(summary) => summary,
        Err(error) => {
            warn(&format!("kvik: cannot write the report: {error}"));
            return 1;
        }
    };
    if summary.failed > 0 {
        warn("error: Test failed");
        1
    } else if summary.used_only {
        warn("error: Test failed because the \"only\" option was used");
        1
    } else {
        0
    }
}

/// A runtime with every module of kvik, and the arguments of the program.
async fn start(args: Vec<String>) -> Result<Runtime, kvik::Error> {
    let runtime = Runtime::new().await?;
    kvik::install(&runtime).await?;
    kvik::tui::install(&runtime, kvik::tui::Terminal::Auto).await?;
    kvik::process::set_args(&runtime, args);
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::{Command, parse};

    fn parsed(line: &[&str]) -> Result<Command, String> {
        parse(line.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn each_argument_after_the_file_goes_to_the_program() {
        assert_eq!(
            parsed(&["run", "main.ts", "--help", "-V", "x"]),
            Ok(Command::Run {
                file: "main.ts".to_owned(),
                args: vec!["--help".to_owned(), "-V".to_owned(), "x".to_owned()],
            })
        );
    }

    #[test]
    fn a_flag_before_the_file_is_a_fault_of_the_command_line() {
        assert_eq!(
            parsed(&["run", "--watch", "main.ts"]),
            Err("run has no option --watch".to_owned())
        );
    }
}
