//! `kvik run`, through the built binary: the output, the arguments, the exit codes, and the end of a program, as Deno
//! gives them.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::{Command, Output};

/// The end of one run of the binary.
struct Run {
    stdout: String,
    stderr: String,
    code: Option<i32>,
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
        // The strip cache stays in the test folder.
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .output()
        .unwrap();
    Run {
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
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

#[test]
fn a_top_level_await_that_never_settles_ends_the_program_with_code_1() {
    let run = kvik(
        "never",
        &[("main.js", "await new Promise(() => {});\nconsole.log(\"after\");")],
        &["run", "main.js"],
    );

    assert_eq!(run.stdout, "");
    assert_eq!(run.stderr, "kvik: the top-level await of main.js never settled\n");
    assert_eq!(run.code, Some(1));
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
