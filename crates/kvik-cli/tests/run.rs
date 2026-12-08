//! `kvik run` and `kvik test`, through the built binary: the output, the arguments, the exit codes, and the end of a
//! program, as Deno gives them.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::{Command, Output};

/// The end of one run of the binary.
struct Run {
    stdout: String,
    stderr: String,
    code: Option<i32>,
    /// The signal that ended the run.
    signal: Option<i32>,
}

/// Write each `(name, source)` of `files` in the test folder of `name`, and run `kvik` there with `arguments`.
fn kvik(name: &str, files: &[(&str, &str)], arguments: &[&str]) -> Run {
    let folder = kvik_core::testing::folder(&format!("kvik-cli-{name}"));
    for (file, source) in files {
        std::fs::write(folder.join(file), source).unwrap();
    }
    let output: Output = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(arguments)
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .output()
        .unwrap();
    Run {
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
        signal: std::os::unix::process::ExitStatusExt::signal(&output.status),
    }
}

#[test]
fn a_program_gets_the_arguments_after_its_file_and_writes_to_stdout_and_stderr() {
    let run = kvik(
        "output",
        &[(
            "main.ts",
            r#"import { args } from "kvik:process";
               const text: string = JSON.stringify(args);
               console.log(text, import.meta.main);
               console.error("to stderr");"#,
        )],
        &["run", "main.ts", "one", "--two"],
    );

    assert_eq!(run.stdout, "[\"one\",\"--two\"] true\n");
    assert_eq!(run.stderr, "to stderr\n");
    assert_eq!(run.code, Some(0));
}

#[test]
fn a_bare_name_of_a_module_of_node_is_that_module_and_another_bare_name_fails() {
    let run = kvik(
        "bare",
        &[(
            "main.js",
            r#"import fs from "fs";
               import { readFileSync } from "node:fs";
               import { readFile } from "fs/promises";
               console.log(fs.readFileSync === readFileSync, typeof readFile);"#,
        )],
        &["run", "main.js"],
    );
    assert_eq!((run.stdout.as_str(), run.code), ("true function\n", Some(0)));

    let missing = kvik(
        "bare-package",
        &[("main.js", r#"import chalk from "chalk";"#)],
        &["run", "main.js"],
    );
    assert!(
        missing.stderr.contains("Cannot find package 'chalk'"),
        "{}",
        missing.stderr
    );
    assert_eq!(missing.code, Some(1));
}

/// A CommonJS main file runs as a callback, so its ticks run before its promises; an ES module runs as a job, so its
/// promises run first. The outputs are those of Node 26.
#[test]
fn a_commonjs_main_runs_its_ticks_before_its_promises_and_an_es_module_after() {
    let order = r#"Promise.resolve().then(() => console.log("promise"));
                   process.nextTick(() => console.log("tick"));"#;
    let commonjs = kvik(
        "commonjs-main",
        &[("main.js", &format!("{order}\nconsole.log(require.main === module);"))],
        &["run", "main.js"],
    );
    let module = kvik(
        "module-main",
        &[("main.js", &format!("{order}\nexport {{}};"))],
        &["run", "main.js"],
    );

    assert_eq!(
        (commonjs.stdout.as_str(), commonjs.code),
        ("true\ntick\npromise\n", Some(0))
    );
    assert_eq!((module.stdout.as_str(), module.code), ("promise\ntick\n", Some(0)));
}

/// Only the module of a CommonJS file may import the CommonJS loader of kvik.
#[test]
fn an_es_module_cannot_import_the_commonjs_loader() {
    let run = kvik(
        "commonjs-loader",
        &[("main.mjs", r#"import { load } from "kvik:internal/commonjs";"#)],
        &["run", "main.mjs"],
    );

    assert!(
        run.stderr
            .contains("only a built-in module imports a kvik:internal module"),
        "{}",
        run.stderr
    );
    assert_eq!(run.code, Some(1));
}

/// Node gives each name of the list below the outcome that the test expects (checked with `node` 26, with the
/// importing file as `.`).
#[test]
fn a_module_that_is_not_found_has_the_code_and_the_message_of_node() {
    let run = kvik(
        "not-found",
        &[(
            "main.js",
            r#"for (const name of ["node:nope", "node:internal/util", "internal/util", "chalk", "@scope/pkg/deep", "./gone.js"]) {
                 try { await import(name); } catch (error) {
                   console.log(error.name, error.code, error.message.replaceAll(import.meta.dirname, "."));
                 }
               }"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(
        run.stdout,
        "Error ERR_UNKNOWN_BUILTIN_MODULE No such built-in module: node:nope\n\
         Error ERR_UNKNOWN_BUILTIN_MODULE No such built-in module: node:internal/util\n\
         Error ERR_MODULE_NOT_FOUND Cannot find package 'internal' imported from ./main.js\n\
         Error ERR_MODULE_NOT_FOUND Cannot find package 'chalk' imported from ./main.js\n\
         Error ERR_MODULE_NOT_FOUND Cannot find package '@scope/pkg' imported from ./main.js\n\
         Error ERR_MODULE_NOT_FOUND Cannot find module './gone.js' imported from ./main.js\n"
    );
}

#[test]
fn an_import_of_type_json_or_text_gives_the_file_and_a_wrong_type_throws_the_error_of_node() {
    let run = kvik(
        "attributes",
        &[
            ("package.json", r#"{ "name": "app", "version": "1.2.3" }"#),
            ("notes.md", "# Notes\nü\n"),
            ("broken.json", "{ broken"),
            ("lib.js", "export default 1;"),
            (
                "main.ts",
                r#"import { version } from "./package.json" with { type: "json" };
                   import pkg from "./package.json" with { type: "json" };
                   import notes from "./notes.md" with { type: "text" };
                   import raw from "./package.json" with { type: "text" };
                   const again = await import("./package.json", { with: { type: "json" } });
                   console.log(version, pkg.name, again.default === pkg, JSON.parse(raw).version, JSON.stringify(notes));
                   const wrong: [string, ImportCallOptions?][] = [
                     ["./package.json"],
                     ["./package.json", { with: { type: "yaml" } }],
                     ["./lib.js", { with: { type: "json" } }],
                     ["node:fs", { with: { type: "text" } }],
                     ["./package.json", { with: { mode: "json" } }],
                     ["./package.json", { with: { type: "yaml", mode: "json" } }],
                     ["./broken.json", { with: { type: "json" } }],
                   ];
                   for (const [name, options] of wrong) {
                     try { await import(name, options); } catch (error) {
                       console.log(error.name, error.code, error.message.replaceAll(import.meta.dirname, "."));
                     }
                   }"#,
            ),
        ],
        &["run", "main.ts"],
    );

    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "1.2.3 app true 1.2.3 \"# Notes\\nü\\n\"\n\
         TypeError ERR_IMPORT_ATTRIBUTE_MISSING Module \"file://./package.json\" needs an import attribute of \"type: json\"\n\
         TypeError ERR_IMPORT_ATTRIBUTE_UNSUPPORTED Import attribute \"type\" with value \"yaml\" is not supported in file://./package.json\n\
         TypeError ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE Module \"file://./lib.js\" is not of type \"json\"\n\
         TypeError ERR_IMPORT_ATTRIBUTE_TYPE_INCOMPATIBLE Module \"node:fs\" is not of type \"text\"\n\
         TypeError ERR_IMPORT_ATTRIBUTE_UNSUPPORTED Import attribute \"mode\" with value \"json\" is not supported in file://./package.json\n\
         TypeError ERR_IMPORT_ATTRIBUTE_UNSUPPORTED Import attribute \"mode\" with value \"json\" is not supported in file://./package.json\n\
         SyntaxError undefined ./broken.json: Expected property name or '}' in JSON at position 2 (line 1 column 3)\n"
    );
}

#[test]
fn a_waiting_timer_keeps_the_program_alive_and_exit_code_is_its_code() {
    let run = kvik(
        "timer",
        &[(
            "main.js",
            r#"import process from "kvik:process";
               setTimeout(() => { console.log("fired"); process.exitCode = 4; }, 30);"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "fired\n");
    assert_eq!(run.code, Some(4));
}

/// Node restores the default action when the last listener goes: a later SIGUSR2 ends the process by the signal, before
/// the timer that keeps it alive.
#[test]
fn a_signal_without_a_listener_left_ends_the_program_by_the_signal() {
    let run = kvik(
        "signal-default",
        &[(
            "main.js",
            r#"process.on("SIGUSR2", (name) => {
                 console.log("heard", name);
                 process.removeAllListeners("SIGUSR2");
                 process.kill(process.pid, "SIGUSR2");
               });
               setTimeout(() => console.log("alive"), 2000);
               process.kill(process.pid, "SIGUSR2");"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "heard SIGUSR2\n");
    let usr2 = if cfg!(target_os = "linux") { 12 } else { 31 };
    assert_eq!((run.code, run.signal), (None, Some(usr2)));
}

/// The kernel discards SIGTSTP in an orphaned process group, such as the one of a new session, and so does Node once
/// the last listener is gone: the program goes on. A stopped program would wait for SIGCONT until the deadline.
#[test]
#[expect(
    unsafe_code,
    reason = "setsid in the child before exec calls no allocator and touches no lock"
)]
fn a_stop_signal_without_a_listener_left_is_discarded_in_an_orphaned_group() {
    use std::os::unix::process::CommandExt;

    let folder = kvik_core::testing::folder("kvik-cli-signal-orphaned");
    std::fs::write(
        folder.join("main.js"),
        r#"const listener = () => {};
           process.on("SIGTSTP", listener);
           process.off("SIGTSTP", listener);
           setTimeout(() => {
             process.kill(process.pid, "SIGTSTP");
             setTimeout(() => console.log("running"), 50);
           }, 10);"#,
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
    command
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdout(std::process::Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if child.try_wait().unwrap().is_none() {
        child.kill().unwrap();
    }
    let output = child.wait_with_output().unwrap();

    assert_eq!(String::from_utf8(output.stdout).unwrap(), "running\n");
    assert_eq!(output.status.code(), Some(0));
}

/// A group that is not orphaned stops at SIGTSTP once the last listener is gone, as Node's does, and goes on at SIGCONT.
#[test]
#[expect(unsafe_code, reason = "waitpid writes only the local status")]
fn a_stop_signal_without_a_listener_left_stops_a_group_that_is_not_orphaned() {
    use std::os::unix::process::CommandExt;

    let folder = kvik_core::testing::folder("kvik-cli-signal-stop");
    std::fs::write(
        folder.join("main.js"),
        r#"const listener = () => {};
           process.on("SIGTSTP", listener);
           process.off("SIGTSTP", listener);
           setTimeout(() => {
             process.kill(process.pid, "SIGTSTP");
             console.log("continued");
           }, 10);"#,
    )
    .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdout(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = libc::pid_t::try_from(child.id()).unwrap();
    let mut status = 0;
    let waited = unsafe { libc::waitpid(pid, &raw mut status, libc::WUNTRACED) };
    assert!(
        waited == pid && libc::WIFSTOPPED(status),
        "the wait gave {waited} with the status {status:#x}"
    );
    send_signal(pid, libc::SIGCONT);
    let output = child.wait_with_output().unwrap();

    assert_eq!(String::from_utf8(output.stdout).unwrap(), "continued\n");
    assert_eq!(output.status.code(), Some(0));
}

/// Send `signal` to the process `pid`.
#[expect(unsafe_code, reason = "kill takes only numbers")]
fn send_signal(pid: libc::pid_t, signal: libc::c_int) {
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

/// Node gives a signal its default action again when the last listener goes, so a signal that the program sends itself
/// then acts inside `kill`, before more JavaScript runs, also when no event loop turn comes.
#[test]
fn a_signal_without_a_listener_acts_inside_kill() {
    let run = kvik(
        "signal-in-kill",
        &[(
            "main.js",
            r#"const listener = () => {};
               process.on("SIGTERM", listener);
               process.off("SIGTERM", listener);
               process.kill(process.pid, "SIGTERM");
               const end = Date.now() + 200;
               while (Date.now() < end);
               console.log("after");"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!((run.stdout.as_str(), run.signal), ("", Some(15)));
}

/// `kvik test` runs each test file in its own runtime inside one process: a signal unwatched in an earlier file can
/// still be watched in a later file without leaving the OS disposition at `SIG_DFL`.
#[test]
fn kvik_test_re_watches_a_signal_across_test_files() {
    let run = kvik(
        "test-signal-rewatch",
        &[
            (
                "a.test.js",
                r#"import { test } from "kvik:test";
                   test("watch and unwatch", () => {
                     const fn = () => {};
                     process.on("SIGUSR1", fn);
                     process.off("SIGUSR1", fn);
                   });"#,
            ),
            (
                "b.test.js",
                r#"import { test } from "kvik:test";
                   test("watch again", async () => {
                     let heard = 0;
                     const keep = setTimeout(() => {}, 5000);
                     const done = new Promise((resolve) => {
                       process.once("SIGUSR1", () => {
                         heard += 1;
                         clearTimeout(keep);
                         resolve();
                       });
                     });
                     process.kill(process.pid, "SIGUSR1");
                     await done;
                     if (heard !== 1) throw new Error(`expected 1, got ${heard}`);
                   });"#,
            ),
        ],
        &["test"],
    );

    assert_eq!((run.code, run.signal), (Some(0), None), "stderr:\n{}", run.stderr);
}

/// Rust and Node ignore `SIGPIPE` at startup so writes to a closed pipe fail with `EPIPE` instead of killing the
/// process; adding and removing a `SIGPIPE` listener must preserve `SIG_IGN`.
#[test]
fn sigpipe_stays_ignored_after_on_and_off() {
    let folder = kvik_core::testing::folder("kvik-cli-sigpipe-ignored");
    std::fs::write(
        folder.join("main.js"),
        r#"const fn = () => {};
           process.on("SIGPIPE", fn);
           process.off("SIGPIPE", fn);
           process.stdout.on("error", (error) => {
             process.stderr.write(`caught ${error.code}\n`);
           });
           setTimeout(() => process.stdout.write("hello\n"), 50);"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "caught EPIPE\n");
}

/// A signal that started as `SIG_IGN` (such as `SIGHUP` under `nohup`) must stay ignored after `on` and `off`.
#[test]
#[expect(unsafe_code, reason = "pre_exec sets SIGHUP to SIG_IGN in the child before exec")]
fn a_signal_ignored_at_start_stays_ignored_after_on_and_off() {
    use std::os::unix::process::CommandExt;

    let folder = kvik_core::testing::folder("kvik-cli-sighup-ignored");
    std::fs::write(
        folder.join("main.js"),
        r#"const fn = () => {};
           process.on("SIGHUP", fn);
           process.off("SIGHUP", fn);
           process.kill(process.pid, "SIGHUP");
           console.log("survived");"#,
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
    command
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            if libc::signal(libc::SIGHUP, libc::SIG_IGN) == libc::SIG_ERR {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "survived\n");
}

/// Node warns of an unsettled top-level `await` only when the exit code is 0: a code that the program set stays, quietly.
#[test]
fn an_unsettled_top_level_await_with_an_exit_code_ends_with_that_code_and_no_warning() {
    let run = kvik(
        "never-with-code",
        &[("main.js", "process.exitCode = 3;\nawait new Promise(() => {});")],
        &["run", "main.js"],
    );

    assert_eq!((run.stderr.as_str(), run.code), ("", Some(3)));
}

/// Only a program with a main module ends at a fault, so `kvik test` emits no `exit` for one and keeps `exitCode`.
#[test]
fn kvik_test_emits_no_exit_for_a_fault() {
    let run = kvik(
        "test-no-exit",
        &[(
            "a.test.js",
            r#"import { test } from "kvik:test";
               process.on("exit", (code) => console.log("exit listener", code));
               test("one", async () => {
                 setTimeout(() => { throw new Error("late"); }, 0);
                 await new Promise((resolve) => setTimeout(resolve, 20));
               });
               test("two", () => console.log("exitCode", process.exitCode));"#,
        )],
        &["test"],
    );

    assert!(!run.stdout.contains("exit listener"), "{}", run.stdout);
    assert!(run.stdout.contains("exitCode undefined"), "{}", run.stdout);
}

/// Node emits `exit` on the way out of an uncaught exception, ignores a throw of its listener there, and prints the
/// first error.
#[test]
fn a_throw_of_an_exit_listener_after_an_uncaught_exception_leaves_the_first_error() {
    let run = kvik(
        "exit-listener-throws",
        &[(
            "main.js",
            r#"process.on("exit", (code) => {
                 console.log("exit", code);
                 throw new Error("from exit");
               });
               setTimeout(() => { throw new Error("first"); }, 0);"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "exit 1\n");
    assert!(run.stderr.contains("Error: first"), "{}", run.stderr);
    assert!(!run.stderr.contains("from exit"), "{}", run.stderr);
    assert_eq!(run.code, Some(1));
}

#[test]
fn exit_ends_the_program_at_once_with_its_code() {
    let run = kvik(
        "exit",
        &[(
            "main.ts",
            r#"import { exit } from "kvik:process";
               setTimeout(() => console.log("timer"), 0);
               console.log("before");
               exit(3);
               console.log("after");"#,
        )],
        &["run", "main.ts"],
    );

    assert_eq!(run.stdout, "before\n");
    assert_eq!(run.code, Some(3));
}

#[test]
fn the_first_uncaught_throw_ends_the_program_with_code_1() {
    let run = kvik(
        "throw",
        &[(
            "main.js",
            r#"setTimeout(() => { throw new RangeError("first"); }, 10);
               setTimeout(() => console.log("later"), 200);"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "");
    assert!(run.stderr.starts_with("RangeError: first\n"), "{}", run.stderr);
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_main_module_that_throws_ends_the_program_while_a_timer_waits() {
    let run = kvik(
        "throw-main",
        &[(
            "main.js",
            r#"setInterval(() => console.log("tick"), 20);
               throw new Error("boom");"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "");
    assert!(run.stderr.contains("Error: boom"), "{}", run.stderr);
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_child_that_ended_keeps_nothing_alive() {
    let run = kvik(
        "child",
        &[(
            "main.js",
            r#"import { Command } from "kvik:process";
               const child = new Command("true").spawn();
               console.log((await child.status).success);"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "true\n");
    assert_eq!(run.code, Some(0));
}

#[test]
fn an_unhandled_rejection_ends_the_program_with_code_1() {
    let run = kvik(
        "rejection",
        &[("main.js", r#"Promise.reject(new TypeError("nobody waits"));"#)],
        &["run", "main.js"],
    );

    assert!(run.stderr.starts_with("TypeError: nobody waits\n"), "{}", run.stderr);
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_throw_of_the_main_module_ends_the_program_with_code_1() {
    let run = kvik(
        "main-throw",
        &[("main.ts", "await null;\nthrow new Error(\"at the top\");")],
        &["run", "main.ts"],
    );

    assert!(run.stderr.starts_with("Error: at the top\n"), "{}", run.stderr);
    assert_eq!(run.code, Some(1));
}

/// Node ends such a program with code 13.
#[test]
fn a_top_level_await_that_never_settles_ends_the_program_with_code_13() {
    let run = kvik(
        "never",
        &[("main.js", "await new Promise(() => {});\nconsole.log(\"after\");")],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "");
    assert_eq!(run.stderr, "kvik: the top-level await of main.js never settled\n");
    assert_eq!(run.code, Some(13));
}

#[test]
fn a_missing_file_is_an_error_of_kvik() {
    let run = kvik("missing", &[], &["run", "missing.ts"]);

    assert_eq!(
        run.stderr,
        "kvik: cannot read missing.ts: No such file or directory (os error 2)\n"
    );
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_bad_command_line_gives_the_usage_and_code_2() {
    for arguments in [&[][..], &["build"], &["run"], &["run", "--watch", "main.ts"]] {
        let run = kvik("usage", &[], arguments);

        assert!(run.stderr.starts_with("kvik: "), "{arguments:?}: {}", run.stderr);
        assert!(
            run.stderr.contains("Usage: kvik run <file>"),
            "{arguments:?}: {}",
            run.stderr
        );
        assert_eq!(run.code, Some(2), "{arguments:?}");
    }
}

#[test]
fn help_and_version_write_to_stdout() {
    let help = kvik("help", &[], &["--help"]);
    let version = kvik("version", &[], &["--version"]);

    assert!(help.stdout.starts_with("Usage: kvik run <file>"), "{}", help.stdout);
    assert_eq!(version.stdout, format!("kvik {}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!((help.code, version.code), (Some(0), Some(0)));
}

/// `text` without its durations, such as `(12ms)`, `(80µs)`, or `(900ns)`, without the lines of a stack, and without the empty
/// lines at its end.
fn steady(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with("    at ")) {
        let mut kept = String::new();
        let mut rest = line;
        while let Some(start) = rest.find(" (") {
            let (before, after) = rest.split_at(start);
            kept.push_str(before);
            let inside = &after[2..];
            let digits = inside.find(|character: char| !character.is_ascii_digit()).unwrap_or(0);
            let unit = ["ms)", "µs)", "ns)", "s)"]
                .into_iter()
                .find(|unit| inside[digits..].starts_with(unit));
            match unit {
                Some(unit) if digits > 0 => {
                    kept.push_str(" (…)");
                    rest = &inside[digits + unit.len()..];
                }
                _ => {
                    kept.push_str(" (");
                    rest = inside;
                }
            }
        }
        kept.push_str(rest);
        lines.push(kept);
    }
    lines.join("\n").trim_end().to_owned()
}

#[test]
fn kvik_test_runs_each_test_file_and_reports_as_deno_test() {
    let run = kvik(
        "test-output",
        &[
            (
                "math.test.ts",
                r#"import { assertEquals } from "kvik:assert";
import { test } from "kvik:test";
test("adds", () => assertEquals(1 + 1, 2));
test("fails", () => assertEquals({ a: [1, 2] }, { a: [1, 3] }));
test({ name: "skipped", ignore: true, fn() {} });
test("logs", () => console.log("hello from a test"));
test("steps", async (t) => {
  await t.step("one", () => {});
  await t.step("two", () => { throw new Error("step broke"); });
});
test({ name: "hangs", fn: () => new Promise(() => {}) });
test({ name: "loops", timeout: 50, fn: () => { while (true) {} } });
test("nested", async (t) => {
  await t.step("outer", async (t) => {
    await t.step("inner", () => {});
  });
});
"#,
            ),
            (
                "other_test.ts",
                r#"import { test } from "kvik:test"; test("other", () => {});"#,
            ),
            ("broken.test.ts", r#"throw new Error("import broke");"#),
            ("notes.ts", "not a test file"),
        ],
        &["test"],
    );

    assert_eq!(
        steady(&run.stdout),
        r"Uncaught error from ./broken.test.ts FAILED
running 8 tests from ./math.test.ts
adds ... ok (…)
fails ... FAILED (…)
skipped ... ignored (…)
logs ...
------- output -------
hello from a test
----- output end -----
logs ... ok (…)
steps ...
  one ... ok (…)
  two ... FAILED (…)
steps ... FAILED (due to 1 failed step) (…)
hangs ... FAILED (…)
loops ... FAILED (…)
nested ...
  outer ...
    inner ... ok (…)
  outer ... ok (…)
nested ... ok (…)
running 1 test from ./other_test.ts
other ... ok (…)

 ERRORS 

./broken.test.ts (uncaught error)
error: (in promise) Error: import broke
This error was not caught from a test and caused the test runner to fail on the referenced module.
It most likely originated from a dangling promise, event/timeout handler or top-level code.

fails => ./math.test.ts:4:1
error: AssertionError: Values are not equal.


    [Diff] Actual / Expected


    {
      a: [
        1,
-       2
+       3
      ]
    }


steps ... two => ./math.test.ts:9:11
error: Error: step broke

hangs => ./math.test.ts:11:1
error: Promise resolution is still pending but the event loop has already resolved.

loops => ./math.test.ts:12:1
error: Test timed out after 50ms.

 FAILURES 

./broken.test.ts (uncaught error)
fails => ./math.test.ts:4:1
steps ... two => ./math.test.ts:9:11
hangs => ./math.test.ts:11:1
loops => ./math.test.ts:12:1

FAILED | 4 passed (3 steps) | 5 failed (1 step) | 1 ignored (…)"
    );
    assert_eq!(run.stderr, "error: Test failed\n");
    assert_eq!(run.code, Some(1));
}

#[test]
fn kvik_test_writes_the_output_of_hooks_and_steps_where_it_comes_as_deno_test() {
    let run = kvik(
        "test-hooks",
        &[
            (
                "a.test.ts",
                r#"import { test } from "kvik:test";
console.log("top");
test.beforeEach(() => console.log("each"));
test.afterAll(() => console.log("all"));
test("steps", async (t) => {
  console.log("before");
  await t.step("one", () => console.log("in one"));
  await t.step({ name: "skipped", ignore: true, fn() {} });
  await t.step("failing", async (t) => { await t.step("inner", () => { throw new Error("inner broke"); }); });
});
test("second", () => {});
"#,
            ),
            (
                "b.test.ts",
                r#"import { test } from "kvik:test";
test.beforeAll(() => { throw new Error("setup broke"); });
test("never", () => {});
"#,
            ),
        ],
        &["test"],
    );

    assert_eq!(
        steady(&run.stdout),
        r"------- pre-test output -------
top
----- pre-test output end -----
running 2 tests from ./a.test.ts
steps ...
------- output -------
each
before
----- output end -----
  one ...
------- output -------
in one
----- output end -----
  one ... ok (…)
  skipped ... ignored (…)
  failing ...
    inner ... FAILED (…)
  failing ... FAILED (due to 1 failed step) (…)
steps ... FAILED (due to 1 failed step) (…)
second ...
------- output -------
each
----- output end -----
second ... ok (…)
------- post-test output -------
all
----- post-test output end -----
running 1 test from ./b.test.ts
Uncaught error from ./b.test.ts FAILED

 ERRORS 

steps ... failing ... inner => ./a.test.ts:9:50
error: Error: inner broke

./b.test.ts (uncaught error)
error: Error: setup broke
This error was not caught from a test and caused the test runner to fail on the referenced module.
It most likely originated from a dangling promise, event/timeout handler or top-level code.

 FAILURES 

steps ... failing ... inner => ./a.test.ts:9:50
./b.test.ts (uncaught error)

FAILED | 1 passed (1 step) | 2 failed (2 steps) | 0 ignored (1 step) (…)"
    );
    assert_eq!(run.code, Some(1));
}

#[test]
fn kvik_test_with_fail_fast_stops_after_the_first_failed_test_and_still_runs_the_after_all_hooks() {
    let run = kvik(
        "test-fail-fast",
        &[
            (
                "a.test.ts",
                r#"import { test } from "kvik:test";
test.afterAll(() => console.log("cleanup"));
test("fails", () => { throw new Error("first"); });
test("not run", () => {});
"#,
            ),
            ("b.test.ts", r#"console.log("not loaded");"#),
        ],
        &["test", "--fail-fast"],
    );

    assert_eq!(
        steady(&run.stdout),
        r"running 2 tests from ./a.test.ts
fails ... FAILED (…)
------- post-test output -------
cleanup
----- post-test output end -----

 ERRORS 

fails => ./a.test.ts:3:1
error: Error: first

 FAILURES 

fails => ./a.test.ts:3:1

FAILED | 0 passed | 1 failed (…)"
    );
    assert_eq!(run.code, Some(1));
}

#[test]
fn kvik_test_with_a_filter_or_only_runs_a_part_and_only_fails_the_run() {
    let source = r#"import { test } from "kvik:test";
test("first", () => {});
test("second", () => {});
"#;
    let filtered = kvik("test-filter", &[("a.test.ts", source)], &["test", "--filter", "sec"]);
    assert_eq!(
        steady(&filtered.stdout),
        "running 1 test from ./a.test.ts\nsecond ... ok (…)\n\nok | 1 passed | 0 failed | 1 filtered out (…)"
    );
    assert_eq!(filtered.code, Some(0));

    let only = kvik(
        "test-only",
        &[("a.test.ts", &source.replace(r#"test("first""#, r#"test.only("first""#))],
        &["test"],
    );
    assert!(
        steady(&only.stdout).ends_with("ok | 1 passed | 0 failed | 1 filtered out (…)"),
        "{}",
        only.stdout
    );
    assert_eq!(only.stderr, "error: Test failed because the \"only\" option was used\n");
    assert_eq!(only.code, Some(1));
}

#[test]
fn kvik_test_without_a_test_file_fails() {
    let run = kvik("test-none", &[("main.ts", "")], &["test"]);
    assert_eq!(run.stderr, "error: No test modules found\n");
    assert_eq!(run.code, Some(1));
}

#[test]
fn kvik_test_shows_a_thrown_value_that_is_no_error_as_inspect_does() {
    let run = kvik(
        "test-thrown-values",
        &[(
            "values.test.ts",
            r#"import { test } from "kvik:test";
test("string", () => { throw "str"; });
test("object", () => { throw { a: 1, b: [2] }; });
test("step", async (t) => { await t.step("inner", () => { throw 42; }); });
"#,
        )],
        &["test"],
    );
    let errors: Vec<String> = steady(&run.stdout)
        .lines()
        .filter(|line| line.starts_with("error: "))
        .map(str::to_owned)
        .collect();
    assert_eq!(errors, ["error: 'str'", "error: { a: 1, b: [ 2 ] }", "error: 42"]);
}

/// Writing to a closed stdout pipe returns `false`, passes `EPIPE` to the write callback, and emits `error`.
#[test]
fn stdout_write_epipe_calls_callback_and_emits_error() {
    use std::io::{BufRead as _, BufReader, Write as _};

    let folder = kvik_core::testing::folder("kvik-cli-stdout-epipe");
    std::fs::write(
        folder.join("main.js"),
        r#"const events = [];
           process.stdout.on("error", (error) => {
             events.push(`event:${error.code}:${error.syscall}`);
             process.stderr.write(`${events.join(",")}\n`);
           });
           process.stderr.write("ready\n");
           process.stdin.once("data", () => {
             const ok = process.stdout.write("hello\n", (error) => {
               events.push(`cb:${error?.code}:${error?.syscall}`);
             });
             events.push(`ret:${ok}`);
             process.stdin.destroy();
           });"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut ready = String::new();
    stderr.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    drop(child.stdout.take());
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"go\n").unwrap();
    drop(stdin);
    let mut rest = String::new();
    stderr.read_line(&mut rest).unwrap();
    let status = child.wait().unwrap();

    assert_eq!(status.code(), Some(0));
    assert_eq!(rest, "ret:false,cb:EPIPE:write,event:EPIPE:write\n");
}

/// `process.stdout.write` flushes synchronously before returning, so bytes reach the pipe even before `SIGKILL`.
#[test]
fn stdout_write_is_synchronous_and_flushed() {
    let run = kvik(
        "stdout-sync-flush",
        &[(
            "main.js",
            r#"process.stdout.write("flushed-sync\n");
               process.kill(process.pid, "SIGKILL");"#,
        )],
        &["run", "main.js"],
    );

    assert_eq!(run.signal, Some(libc::SIGKILL));
    assert_eq!(run.stdout, "flushed-sync\n");
}

/// `process.stdin` reads split UTF-8 chunks from a pipe, and piping it to `stdout` does not end `stdout` even when
/// `globalThis.process` is cleared (`_isStdio`).
#[test]
fn stdin_reads_split_utf8_from_pipe_and_pipes_to_stdout() {
    use std::io::{BufRead as _, BufReader, Write as _};

    let folder = kvik_core::testing::folder("kvik-cli-stdin-pipe");
    std::fs::write(
        folder.join("utf8.js"),
        r#"process.stdin.setEncoding("utf8");
           const chunks = [];
           const iter = process.stdin[Symbol.asyncIterator]();
           const first = iter.next();
           process.stderr.write("ready\n");
           const r1 = await first;
           if (!r1.done) chunks.push(r1.value);
           process.stderr.write("got-first\n");
           for await (const chunk of iter) chunks.push(chunk);
           process.stdout.write(`${chunks.join("")}|${chunks.length}|${process.stdin.readableEnded}\n`);"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "utf8.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    stderr.read_line(&mut line).unwrap();
    assert_eq!(line, "ready\n");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"h\xc3").unwrap();
    stdin.flush().unwrap();
    line.clear();
    stderr.read_line(&mut line).unwrap();
    assert_eq!(line, "got-first\n");
    stdin.write_all(b"\xa9!").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "hé!|2|true\n");

    std::fs::write(
        folder.join("pipe.js"),
        r#"const { stdin, stdout } = process;
           globalThis.process = undefined;
           stdin.pipe(stdout);
           stdin.on("end", () => {
             setTimeout(() => {
               stdout.write(`|${stdout.writable}|${stdout.writableEnded}\n`);
             }, 10);
           });"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "pipe.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"piped-data").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "piped-data|true|false\n");
}

/// `process.stdin` reads a regular file redirected onto fd 0 as `Buffer` chunks until EOF.
#[test]
fn stdin_reads_from_regular_file() {
    let folder = kvik_core::testing::folder("kvik-cli-stdin-file");
    let input_path = folder.join("input.txt");
    std::fs::write(&input_path, "line 1\nline 2\n").unwrap();
    std::fs::write(
        folder.join("main.js"),
        r#"const chunks = [];
           let allBuffers = true;
           for await (const chunk of process.stdin) {
             if (!Buffer.isBuffer(chunk)) allBuffers = false;
             chunks.push(chunk);
           }
           process.stdout.write(`${allBuffers}:${Buffer.concat(chunks).toString("utf8")}`);"#,
    )
    .unwrap();
    let file = std::fs::File::open(&input_path).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::from(file))
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true:line 1\nline 2\n");
}

/// Destroying `process.stdin` while a read is blocked in `poll(2)` on an open pipe cancels the blocking thread, emits
/// `'close'`, rejects `for await` with `ERR_STREAM_PREMATURE_CLOSE`, invokes `finished()`, and exits promptly.
#[test]
fn stdin_destroy_on_open_pipe_exits_promptly() {
    let folder = kvik_core::testing::folder("kvik-cli-stdin-destroy");
    std::fs::write(
        folder.join("main.js"),
        r#"import { finished } from "node:stream";
           const events = [];
           process.stdin.on("close", () => events.push("close"));
           finished(process.stdin, (error) => events.push(`finished:${error?.code ?? "ok"}`));
           setTimeout(() => process.stdin.destroy(), 30);
           try {
             for await (const _chunk of process.stdin) {}
           } catch (error) {
             events.push(`iter:${error.code}`);
           }
           process.stdout.write(`${events.join(",")}\n`);"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            _ = child.kill();
            _ = child.wait();
            panic!("child hung after process.stdin.destroy() with open pipe");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    drop(stdin);
    let mut stdout = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut stdout).unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(stdout.contains("close"), "stdout: {stdout}");
    assert!(
        stdout.contains("finished:ERR_STREAM_PREMATURE_CLOSE"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("iter:ERR_STREAM_PREMATURE_CLOSE"), "stdout: {stdout}");
}

/// Pausing `process.stdin` cancels the pending read so an open pipe does not keep the process alive, and resuming again
/// continues reading fd 0.
#[test]
fn stdin_pause_exits_and_resume_reads_again() {
    use std::io::Write as _;

    let folder = kvik_core::testing::folder("kvik-cli-stdin-pause");
    std::fs::write(
        folder.join("pause.js"),
        r"process.stdin.resume();
           setTimeout(() => process.stdin.pause(), 30);",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "pause.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= deadline {
            _ = child.kill();
            _ = child.wait();
            panic!("child hung after process.stdin.pause() with open pipe");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    drop(stdin);
    assert_eq!(status.code(), Some(0));

    std::fs::write(
        folder.join("resume.js"),
        r#"const chunks = [];
           process.stdin.on("data", (chunk) => chunks.push(chunk));
           process.stdin.on("end", () => process.stdout.write(Buffer.concat(chunks).toString("utf8")));
           setTimeout(() => {
             process.stdin.pause();
             setTimeout(() => process.stdin.resume(), 20);
           }, 20);"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "resume.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(80));
    stdin.write_all(b"after-resume\n").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "after-resume\n");
}

/// `process.stdin` redirected from `/dev/null` reaches EOF immediately with zero chunks.
#[test]
fn stdin_dev_null_ends_immediately() {
    let folder = kvik_core::testing::folder("kvik-cli-stdin-null");
    std::fs::write(
        folder.join("main.js"),
        r"let count = 0;
           for await (const _chunk of process.stdin) count += 1;
           process.stdout.write(`${count}:${process.stdin.readableEnded}\n`);",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "0:true\n");
}

/// Reading `process.stdin` when fd 0 is not readable (write-only) emits an `EBADF` error with syscall `"read"`.
#[test]
#[expect(
    unsafe_code,
    reason = "pre_exec redirects fd 0 to a write-only /dev/null in the child before exec"
)]
fn stdin_unreadable_fd_emits_ebadf() {
    use std::os::unix::process::CommandExt;

    let folder = kvik_core::testing::folder("kvik-cli-stdin-ebadf");
    std::fs::write(
        folder.join("main.js"),
        r#"process.stdin.on("error", (error) => {
             process.stdout.write(`${error.code}:${error.syscall}\n`);
           });
           process.stdin.resume();"#,
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
    command
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            let fd = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY);
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::dup2(fd, libc::STDIN_FILENO) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if fd != libc::STDIN_FILENO {
                libc::close(fd);
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "EBADF:read\n");
}

/// Accessing `process.stdout`/`stdin` lazily before importing `node:stream` still shares the same `node:stream` classes.
#[test]
fn stdio_lazy_load_shares_node_stream_identity() {
    let run = kvik(
        "stdio-lazy-identity",
        &[(
            "main.js",
            r#"const out = process.stdout;
               const input = process.stdin;
               const { Readable, Writable } = await import("node:stream");
               console.log(out instanceof Writable, input instanceof Readable);"#,
        )],
        &["run", "main.js"],
    );
    assert_eq!(
        (run.code, run.stderr.as_str(), run.stdout.as_str()),
        (Some(0), "", "true true\n")
    );
}

/// `util.debuglog` honors `NODE_DEBUG` wildcards and `util.styleText` honors `FORCE_COLOR` / `NO_COLOR`.
#[test]
fn util_debuglog_and_style_text_honor_environment() {
    let folder = kvik_core::testing::folder("kvik-cli-util-env");
    std::fs::write(
        folder.join("main.js"),
        r#"import { debuglog, styleText } from "node:util";
           const log = debuglog("kvik_net");
           const other = debuglog("other");
           log("port %d", 8080);
           other("silent");
           process.stdout.write(`${log.enabled}:${other.enabled}:${JSON.stringify(styleText("red", "hi"))}\n`);"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.js"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .env("NODE_DEBUG", "kvik_*")
        .env("FORCE_COLOR", "1")
        .env_remove("NO_COLOR")
        .env_remove("NODE_DISABLE_COLORS")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "true:false:\"\\u001b[31mhi\\u001b[39m\"\n"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("KVIK_NET ") && stderr.ends_with(": port 8080\n"),
        "stderr: {stderr}"
    );
}
