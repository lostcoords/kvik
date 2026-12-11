//! Integration tests for `node:fs` invariants not covered by `compat/builtins/fs-*`: `cp`, `FileHandle` ordering, and
//! `AsyncLocalStorage` across `fs` callbacks.

use crate::common;

#[tokio::test(flavor = "local")]
async fn cp_checks_the_paths_before_it_changes_anything_and_keeps_the_files_of_node() {
    let (result, node) = common::run_script("cp").await;
    assert_eq!(result, node);
}

/// Node does not order the calls on one `FileHandle`: its writes `a`, `b`, `c` give `acb`. Here a call waits for the calls
/// before it, and `close` waits for all of them.
#[tokio::test(flavor = "local")]
async fn the_calls_on_a_file_handle_run_in_order_and_close_waits_for_them() {
    let folder = kvik_core::testing::folder("kvik-fs-handle-order");
    let runtime = common::runtime("kvik-fs-handle-order").await;
    let source = r#"
        import fs from "node:fs";
        import * as promises from "node:fs/promises";
        const path = `${FOLDER}/order`;
        const handle = await promises.open(path, "w+");
        const calls = [handle.write("a"), handle.write("b"), handle.write("c")];
        const closing = handle.close();
        const afterClose = handle.write("d").then(() => "written", (error) => error.code);
        await Promise.all(calls);
        await closing;
        globalThis.result = `${fs.readFileSync(path, "utf8")} ${await afterClose} ${handle.fd}`;
    "#
    .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-handle-order", &source).await;
    assert_eq!(result, "abc EBADF -1");
}

#[tokio::test(flavor = "local")]
async fn async_local_storage_follows_its_run_its_bound_functions_the_timers_and_the_fs_callbacks_as_in_node() {
    let source = include_str!("../../../compat/builtins/async-local-storage.js").replace(
        "console.log(JSON.stringify(seen));",
        "globalThis.result = JSON.stringify(seen);",
    );

    let runtime = common::runtime("kvik-fs-async-hooks").await;
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-async-hooks", &source).await;

    let node = r#"[["s","","default",null],[1,"a","b"],[1,2,null],[3,4,"default"],["enterWith",6],["after","default"],["threw","default"],["microtask",8],["immediate",8],["timeout",8],["after a callback that entered","default"],["readFile callback",9],["after a job that entered","default"],["interval","interval"],["interval","interval"],["microtask this",false],["lengths",0,1]]"#;
    assert_eq!(result, node);
}
