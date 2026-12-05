//! The scripts of `tests/scripts`. Each `name.js` runs on `node:fs` of kvik in a new folder, which stands for `FOLDER`,
//! and sets `globalThis.result`. The file `name.expected` has the text that Node 26 gives for the same script, so a
//! test pins what Node does: run `name.js` with `node` after you replace `FOLDER` with the path of a new folder, and
//! print `globalThis.result`.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

/// A runtime with `node:fs`.
pub(crate) async fn runtime(name: &str) -> kvik_core::Runtime {
    let runtime = kvik_core::testing::runtime(name).await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();
    runtime
}

/// The result of the script `name`, and the lines that Node gives for it.
pub(crate) async fn run_script(name: &str) -> (Vec<String>, Vec<String>) {
    let folder = kvik_core::testing::folder(&format!("kvik-fs-{name}"));
    let runtime = runtime(&format!("kvik-fs-{name}")).await;
    let root = format!("{}/tests/scripts/{name}", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(format!("{root}.js"))
        .unwrap()
        .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, &format!("kvik-fs-{name}"), &source).await;
    let expected = std::fs::read_to_string(format!("{root}.expected")).unwrap();
    (
        result.lines().map(str::to_owned).collect(),
        expected.lines().map(str::to_owned).collect(),
    )
}
