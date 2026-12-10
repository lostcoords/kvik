//! `kvik compile` through the built binary: the executable runs its program from memory with each of its arguments,
//! after its sources are gone.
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
                r#"const args = process.argv.slice(2);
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
            r#"import process from "node:process";
               if (process.argv[2] === "throw") throw new Error("boom");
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
fn a_compile_builds_on_the_target_binary_and_a_refused_one_keeps_the_old_output() {
    let folder = project("target-binary", &[("main.ts", "console.log('on the target');")]);
    std::fs::copy(kvik(), folder.join("other-kvik")).unwrap();
    std::fs::write(folder.join("notes.txt"), "no kvik here").unwrap();

    let built = run(
        kvik(),
        &folder,
        &["compile", "--target-binary", "other-kvik", "-o", "app", "main.ts"],
    );
    let refused = run(
        kvik(),
        &folder,
        &["compile", "--target-binary=notes.txt", "-o", "app", "main.ts"],
    );

    assert_eq!(built.code, Some(0), "{}", built.stderr);
    assert_eq!(
        (refused.code, refused.stderr.as_str()),
        (Some(1), "kvik: notes.txt is no kvik binary: it has no engine stamp\n")
    );
    assert_eq!(run(&folder.join("app"), &folder, &[]).stdout, "on the target\n");
    assert!(!folder.join(".app.kvik-partial").exists());
}

#[test]
fn a_program_of_another_build_stops_with_an_error() {
    let folder = project("stamp", &[("main.ts", "console.log(1);")]);
    assert_eq!(run(kvik(), &folder, &["compile", "-o", "app", "main.ts"]).code, Some(0));
    let mut bytes = std::fs::read(folder.join("app")).unwrap();
    let stamp = bytes.windows(12).rposition(|window| window == b"kvik engine ").unwrap();
    bytes[stamp + 12] = b'x';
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
        ran.stderr
            .starts_with("kvik: the program was compiled by kvik engine x"),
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

#[test]
fn package_conditions_imports_self_references_and_commonjs_reexports_survive_relocation() {
    let folder = project(
        "packages",
        &[
            (
                "app/package.json",
                r##"{"name":"app","type":"module","exports":{"./self":"./self.mjs"},"imports":{"#value":"./value.mjs"}}"##,
            ),
            (
                "app/main.mjs",
                r##"
            import assert from "node:assert/strict";
            import { createRequire } from "node:module";
            import { branch } from "dual";
            import { answer } from "legacy";
            import value from "#value";
            import { self } from "app/self";
            const require = createRequire(import.meta.url);
            assert.equal(require("dual").branch, "require");
            assert.equal(require("legacy").answer, answer);
            console.log(branch, answer, value, self, require("./data.json").version,
                require.resolve("dual").endsWith("/dual/cjs.cjs"));
        "##,
            ),
            ("app/value.mjs", "export default 'internal';"),
            ("app/self.mjs", "export const self = 'self';"),
            ("app/data.json", r#"{"version":"1.2.3"}"#),
            (
                "app/node_modules/dual/package.json",
                r#"{"exports":{"import":"./esm.mjs","require":"./cjs.cjs"}}"#,
            ),
            ("app/node_modules/dual/esm.mjs", "export const branch = 'import';"),
            ("app/node_modules/dual/cjs.cjs", "exports.branch = 'require';"),
            ("app/node_modules/legacy/package.json", r#"{"main":"index.cjs"}"#),
            (
                "app/node_modules/legacy/index.cjs",
                "module.exports = require('./inner.cjs');",
            ),
            ("app/node_modules/legacy/inner.cjs", "exports.answer = 42;"),
        ],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.mjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "import 42 internal self 1.2.3 true\n");
}

#[test]
fn a_commonjs_main_keeps_its_cache_cycles_main_identity_and_callback_order() {
    let folder = project(
        "commonjs",
        &[
            ("app/package.json", r#"{"type":"commonjs"}"#),
            (
                "app/main.cjs",
                r#"
            const assert = require("node:assert/strict");
            const a = require("./a");
            assert.equal(require.main, module);
            assert.equal(__filename, process.argv[1]);
            assert.equal(require("./a"), a);
            assert.equal(a.sawPartial, true);
            assert.equal(require("./esm.mjs").default, "esm");
            const name = "late.cjs";
            console.log(a.done, require("./" + name), require("./data.json").answer);
            process.nextTick(() => console.log("tick"));
            Promise.resolve().then(() => console.log("promise"));
        "#,
            ),
            (
                "app/a.js",
                "exports.done = false; exports.sawPartial = require('./b').sawPartial; exports.done = true;",
            ),
            ("app/b.js", "exports.sawPartial = require('./a').done === false;"),
            ("app/esm.mjs", "export default 'esm';"),
            ("app/late.cjs", "module.exports = require('./included.cjs');"),
            ("app/included.cjs", "module.exports = 'included';"),
            ("app/data.json", r#"{"answer":42}"#),
        ],
    );
    let compiled = run(
        kvik(),
        &folder,
        &["compile", "--include", "app/late.cjs", "-o", "bin/app", "app/main.cjs"],
    );
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "true included 42\ntick\npromise\n");
}

#[cfg(unix)]
#[test]
fn linked_packages_keep_realpath_identity_and_their_nested_dependency_versions() {
    let folder = project(
        "linked",
        &[
            ("app/package.json", r#"{"type":"module"}"#),
            (
                "app/main.mjs",
                r#"
            import linked from "linked";
            import real from "./store/linked/index.cjs";
            import { createRequire } from "node:module";
            const require = createRequire(import.meta.url);
            console.log(linked === real, linked.version, linked.real, require("dep").version);
        "#,
            ),
            ("app/store/linked/package.json", r#"{"main":"index.cjs"}"#),
            (
                "app/store/linked/index.cjs",
                "module.exports = { version: require('dep').version, real: __filename.includes('/store/linked/') };",
            ),
            (
                "app/store/linked/node_modules/dep/package.json",
                r#"{"main":"index.js"}"#,
            ),
            (
                "app/store/linked/node_modules/dep/index.js",
                "exports.version = 'nested';",
            ),
            ("app/node_modules/dep/package.json", r#"{"main":"index.js"}"#),
            ("app/node_modules/dep/index.js", "exports.version = 'hoisted';"),
        ],
    );
    std::os::unix::fs::symlink("../store/linked", folder.join("app/node_modules/linked")).unwrap();
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.mjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "true nested true hoisted\n");
}

#[test]
fn a_module_can_be_bundled_as_both_code_and_text() {
    let folder = project(
        "code-and-text",
        &[
            (
                "app/main.mts",
                r#"
            import { value } from "./value.mjs";
            import source from "./value.mjs" with { type: "text" };
            const answer: number = value;
            console.log(answer, source.includes("export const value"));
        "#,
            ),
            ("app/value.mjs", "export const value = 42;"),
        ],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.mts"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "42 true\n");
}

#[test]
fn optional_requires_keep_their_runtime_error_and_do_not_block_compilation() {
    let folder = project(
        "optional-require",
        &[(
            "app/main.cjs",
            r#"
        try { require("missing-optional-package"); } catch (error) { console.log(error.code); }
        try { require("./missing-file.cjs"); } catch (error) { console.log(error.code); }
    "#,
        )],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.cjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "MODULE_NOT_FOUND\nMODULE_NOT_FOUND\n");
}

#[test]
fn sloppy_commonjs_and_hashbangs_keep_their_script_semantics() {
    let folder = project(
        "sloppy",
        &[(
            "app/main.cjs",
            r#"#!/usr/bin/env node
        console.log("\033[1m" === "\u001b[1m");
        const value = { answer: 42 };
        with (value) { console.log(answer); }
        return;
    "#,
        )],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.cjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "true\n42\n");
}

#[test]
fn caught_dynamic_imports_and_native_addons_preserve_their_runtime_errors() {
    let folder = project(
        "caught-loads",
        &[
            (
                "app/main.mjs",
                r#"
            import { createRequire } from "node:module";
            const require = createRequire(import.meta.url);
            try { await import("not-installed"); } catch (error) { console.log(error.code); }
            try { await import("./data.json"); } catch (error) { console.log(error.code); }
            try { require("./addon.node"); } catch (error) { console.log(error.code); }
            console.log(require.resolve("./page.html").endsWith("/page.html"));
            try { await import("pkg/private"); } catch (error) { console.log(error.code); }
            console.log(require("pkg"));
        "#,
            ),
            ("app/page.html", "not javascript"),
            ("app/data.json", "{}"),
            ("app/addon.node", "not a native addon"),
            ("app/node_modules/pkg/package.json", r#"{"exports":"./main.cjs"}"#),
            ("app/node_modules/pkg/main.cjs", "module.exports = 'public';"),
        ],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.mjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(
        ran.stdout,
        "ERR_MODULE_NOT_FOUND\nERR_IMPORT_ATTRIBUTE_MISSING\nERR_DLOPEN_FAILED\ntrue\nERR_PACKAGE_PATH_NOT_EXPORTED\npublic\n"
    );
}

#[test]
fn a_json_import_without_an_attribute_is_rejected_before_writing_an_executable() {
    let folder = project(
        "json-attribute",
        &[
            ("main.mjs", "import data from './data.json'; console.log(data);"),
            ("data.json", "{}"),
        ],
    );
    let compiled = run(kvik(), &folder, &["compile", "-o", "app", "main.mjs"]);
    assert_eq!(compiled.code, Some(1));
    assert!(
        compiled
            .stderr
            .contains("a .json module needs the import attribute type: \"json\""),
        "{}",
        compiled.stderr
    );
    assert!(!folder.join("app").exists());
}

#[cfg(unix)]
#[test]
fn a_hoisted_linked_package_keeps_its_exports_and_subpaths_without_a_direct_realpath_import() {
    let folder = project(
        "linked-exports",
        &[
            ("app/package.json", r#"{"type":"module"}"#),
            (
                "app/main.mjs",
                "import { x } from 'linked'; import { y } from 'linked/sub'; console.log(x, y);",
            ),
            (
                "app/store/linked/package.json",
                r#"{"name":"linked","exports":{".":"./main.mjs","./sub":"./sub.mjs"}}"#,
            ),
            ("app/store/linked/main.mjs", "export const x = 'main';"),
            ("app/store/linked/sub.mjs", "export const y = 'sub';"),
        ],
    );
    std::fs::create_dir(folder.join("node_modules")).unwrap();
    std::os::unix::fs::symlink("../app/store/linked", folder.join("node_modules/linked")).unwrap();
    let compiled = run(kvik(), &folder, &["compile", "-o", "bin/app", "app/main.mjs"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    std::fs::remove_dir_all(folder.join("app")).unwrap();
    std::fs::remove_dir_all(folder.join("node_modules")).unwrap();
    let ran = run(&folder.join("bin/app"), &folder, &[]);
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "main sub\n");
}
