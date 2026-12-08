//! `kvik compile` through the built binary: the executable runs its program from memory with each of its arguments,
//! after its sources are gone, as `deno compile` gives it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The end of one run of a binary.
struct Run {
    stdout: String,
    stderr: String,
    code: Option<i32>,
}

/// Run `binary` in `folder` with `arguments`.
fn run(binary: &Path, folder: &Path, arguments: &[&str]) -> Run {
    let output = Command::new(binary)
        .args(arguments)
        .current_dir(folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .output()
        .unwrap();
    Run {
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

/// A folder of `name` with each `(path, source)` of `files`.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = kvik_core::testing::folder(&format!("kvik-compile-{name}"));
    for (file, source) in files {
        let path = folder.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    folder
}

fn kvik() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_kvik"))
}

#[test]
fn a_compiled_program_runs_from_memory_with_each_argument_after_its_sources_are_gone() {
    let folder = project(
        "memory",
        &[
            (
                "app/main.ts",
                r#"import { args } from "kvik:process";
                   import { greet } from "./lib/greet.ts";
                   const late = await import(import.meta.dirname + "/lib/late.ts");
                   console.log(greet(late.name), JSON.stringify(args), import.meta.main, import.meta.url);"#,
            ),
            (
                "app/lib/greet.ts",
                "export const greet = (name: string): string => `hello ${name}`;",
            ),
            ("app/lib/late.ts", "export const name: string = 'late';"),
        ],
    );

    let compiled = run(
        kvik(),
        &folder.join("app"),
        &["compile", "--include", "lib/late.ts", "main.ts"],
    );
    assert_eq!(
        (compiled.code, compiled.stderr.as_str()),
        (Some(0), "Compile main.ts to app\n")
    );
    std::fs::create_dir(folder.join("bin")).unwrap();
    std::fs::rename(folder.join("app/app"), folder.join("bin/app")).unwrap();
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &["run", "--help", "a b"]);

    assert_eq!(ran.stderr, "");
    assert_eq!(
        ran.stdout,
        format!(
            "hello late [\"run\",\"--help\",\"a b\"] true file://{}\n",
            folder.join("bin/main.ts").display()
        )
    );
    assert_eq!(ran.code, Some(0));
}

#[test]
fn a_compiled_program_holds_each_file_of_an_import_of_type_json_or_text() {
    let folder = project(
        "attributes",
        &[
            ("app/package.json", r#"{ "version": "1.2.3" }"#),
            ("app/skills/SKILL.md", "# Skill\n"),
            (
                "app/cli/main.ts",
                r#"import { version } from "../package.json" with { type: "json" };
                   import { skill } from "./skill.ts";
                   const again = await import("../package.json", { with: { type: "json" } });
                   console.log(version, again.version, JSON.stringify(skill));"#,
            ),
            (
                "app/cli/skill.ts",
                r#"import text from "../skills/SKILL.md" with { type: "text" };
                   export const skill: string = text;"#,
            ),
        ],
    );

    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/vostro", "app/cli/main.ts"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/vostro"), &folder, &[]);

    assert_eq!(ran.stderr, "");
    assert_eq!(ran.stdout, "1.2.3 1.2.3 \"# Skill\\n\"\n");
}

#[test]
fn a_compiled_program_ends_as_kvik_run_ends() {
    let folder = project(
        "exit",
        &[(
            "tool.ts",
            r#"import process from "kvik:process";
               if (process.args[0] === "throw") throw new Error("boom");
               process.exitCode = 3;"#,
        )],
    );
    assert_eq!(
        run(kvik(), &folder, &["compile", "-o", "out/tool", "tool.ts"]).code,
        Some(0)
    );

    let thrown = run(&folder.join("out/tool"), &folder, &["throw"]);
    let ended = run(&folder.join("out/tool"), &folder, &[]);

    assert_eq!(thrown.code, Some(1));
    assert!(
        thrown
            .stderr
            .starts_with("Error: boom\n    at <anonymous> (/kvik-program/tool.ts:2:"),
        "{}",
        thrown.stderr
    );
    assert_eq!(ended.code, Some(3));
}

#[test]
fn a_module_out_of_the_program_names_include() {
    let folder = project(
        "include",
        &[
            ("main.ts", "const name = 'other.ts';\nawait import('./' + name);"),
            ("other.ts", "console.log('loaded');"),
        ],
    );
    assert_eq!(run(kvik(), &folder, &["compile", "main.ts", "-o", "app"]).code, Some(0));

    let ran = run(&folder.join("app"), &folder, &[]);

    assert_eq!(ran.code, Some(1));
    assert!(
        ran.stderr.starts_with(
            "TypeError: the compiled program has no module /kvik-program/other.ts: give it to kvik compile with \
             --include"
        ),
        "{}",
        ran.stderr
    );
}

#[test]
fn a_compile_keeps_a_file_that_is_no_compiled_program() {
    let folder = project("keep", &[("main.ts", "console.log(1);"), ("notes.txt", "keep me")]);

    let refused = run(kvik(), &folder, &["compile", "-o", "notes.txt", "main.ts"]);
    let first = run(kvik(), &folder, &["compile", "-o", "app", "main.ts"]);
    let again = run(kvik(), &folder, &["compile", "-o", "app", "main.ts"]);

    assert_eq!(refused.code, Some(1));
    assert_eq!(
        refused.stderr,
        "kvik: cannot compile to notes.txt because the file exists and is no compiled program: remove it, or give \
         --output another name\n"
    );
    assert_eq!(std::fs::read_to_string(folder.join("notes.txt")).unwrap(), "keep me");
    assert_eq!((first.code, again.code), (Some(0), Some(0)));
}

#[test]
fn a_program_of_another_build_stops_with_an_error() {
    let folder = project("stamp", &[("main.ts", "console.log(1);")]);
    assert_eq!(run(kvik(), &folder, &["compile", "-o", "app", "main.ts"]).code, Some(0));
    let mut bytes = std::fs::read(folder.join("app")).unwrap();
    let stamp = bytes.windows(5).rposition(|window| window == b"kvik ").unwrap();
    bytes[stamp + 5] = b'9';
    std::fs::write(folder.join("app"), bytes).unwrap();
    #[cfg(target_os = "macos")]
    assert!(
        Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(folder.join("app"))
            .status()
            .unwrap()
            .success()
    );

    let ran = run(&folder.join("app"), &folder, &[]);

    assert_eq!(ran.code, Some(1));
    assert!(
        ran.stderr.starts_with("kvik: the program was compiled by kvik 9"),
        "{}",
        ran.stderr
    );
    assert!(ran.stderr.ends_with(": compile it again\n"), "{}", ran.stderr);
}

#[cfg(target_os = "macos")]
#[test]
fn a_compiled_program_has_a_valid_ad_hoc_signature() {
    let folder = project("signature", &[("main.ts", "console.log(1);")]);
    assert_eq!(run(kvik(), &folder, &["compile", "-o", "app", "main.ts"]).code, Some(0));

    let verified = Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(folder.join("app"))
        .output()
        .unwrap();

    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );
}
