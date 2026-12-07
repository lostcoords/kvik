//! The main module of a program: only the module of `Runtime::import_main` has `import.meta.main`, as in Deno.
#![cfg(feature = "testing")]

use kvik_core::error::caught;

#[tokio::test(flavor = "local")]
async fn only_the_main_module_has_import_meta_main() {
    let runtime = kvik_core::testing::runtime("main-module");
    let folder = kvik_core::testing::folder("main-module-files");
    std::fs::write(
        folder.join("main.ts"),
        "import { main as imported } from './part.ts';\nglobalThis.result = `${import.meta.main} ${imported}`;",
    )
    .unwrap();
    std::fs::write(folder.join("part.ts"), "export const main = import.meta.main;").unwrap();
    std::fs::write(folder.join("other.ts"), "globalThis.other = import.meta.main;").unwrap();

    runtime
        .import_main(folder.join("main.ts").to_str().unwrap())
        .await
        .unwrap();
    runtime.import(folder.join("other.ts").to_str().unwrap()).await.unwrap();

    let result = runtime
        .with(|ctx| {
            let value = caught(ctx, ctx.eval("`${globalThis.result} ${globalThis.other}`", "test.js"))?;
            caught(ctx, kvik_core::engine::FromJs::from_js(&value))
        })
        .unwrap();
    let result: String = result;
    assert_eq!(result, "true false false");
}
