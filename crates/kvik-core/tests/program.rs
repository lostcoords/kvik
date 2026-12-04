//! A compiled program: a runtime with `Options::program` loads each module from the program, not from files, and its
//! `import.meta` shows the folder of the executable.
#![cfg(feature = "testing")]

use kvik_core::error::caught;
use kvik_core::{Options, Program, Runtime};
use rquickjs::Ctx;

#[tokio::test(flavor = "local")]
async fn a_compiled_program_runs_from_memory_below_the_folder_of_its_executable() {
    let source = kvik_core::testing::folder("program-source");
    std::fs::create_dir(source.join("lib")).unwrap();
    let absolute = source.join("lib/absolute.ts");
    std::fs::write(&absolute, "export function fail(): never { throw new Error('fail'); }").unwrap();
    std::fs::write(
        source.join("main.ts"),
        format!("import {{ fail }} from '{}';\n", absolute.display())
            + "import { x } from './lib/x.ts';
         const late = await import(import.meta.dirname + '/lib/late.ts');
         let missing: string;
         const name = 'other.ts';
         try { await import('./lib/' + name); missing = 'loaded'; } catch (error) { missing = String(error); }
         let stack = '';
         try { fail(); } catch (error) { stack = (error as Error).stack ?? ''; }
         globalThis.result = [x, late.y, import.meta.main, import.meta.filename, missing, stack.trim()].join('|');",
    )
    .unwrap();
    std::fs::write(source.join("lib/x.ts"), "export const x: number = 1;").unwrap();
    std::fs::write(source.join("lib/late.ts"), "export const y: number = 2;").unwrap();
    std::fs::write(source.join("lib/other.ts"), "export const z: number = 3;").unwrap();
    let program = Program::compile(&source.join("main.ts"), &[source.join("lib/late.ts")]).unwrap();

    let target = kvik_core::testing::folder("program-target");
    std::fs::write(target.join("binary"), "not a binary").unwrap();
    program
        .write_executable(&target.join("binary"), &target.join("app"))
        .unwrap();
    std::fs::remove_dir_all(&source).unwrap();
    let program = Program::read(&target.join("app")).unwrap().unwrap();
    let entry = program.entry();
    let runtime = Runtime::new_with(Options {
        cache: Some(kvik_core::testing::folder("program-cache")),
        program: Some(program),
        ..Options::default()
    })
    .await
    .unwrap();

    runtime.import_main(&entry).await.unwrap();

    let result = runtime
        .with(async |ctx: Ctx<'_>| caught(&ctx, ctx.eval::<String, _>("globalThis.result")))
        .await
        .unwrap();
    assert_eq!(
        result,
        format!(
            "1|2|true|{}|TypeError: the compiled program has no module /kvik-program/lib/other.ts: give it to kvik \
             compile with --include|at fail (/kvik-program/lib/absolute.ts:1:43)\n    at <anonymous> \
             (/kvik-program/main.ts:8:16)",
            target.join("main.ts").display()
        )
    );
}

#[test]
fn a_compile_names_an_import_that_is_no_file() {
    let source = kvik_core::testing::folder("program-missing");
    std::fs::write(source.join("main.ts"), "import './gone.ts';").unwrap();

    let error = Program::compile(&source.join("main.ts"), &[]).unwrap_err();

    assert_eq!(
        error.to_string(),
        format!(
            "{} imports ./gone.ts, and {} is no file",
            source.join("main.ts").display(),
            source.join("gone.ts").display()
        )
    );
}
