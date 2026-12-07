//! The work of `node:fs` on real files, with the results that Node gives for the same calls.

use crate::common;

#[tokio::test(flavor = "local")]
async fn the_sync_callback_and_promise_forms_give_the_results_of_node() {
    let folder = kvik_core::testing::folder("kvik-fs-files");
    let runtime = common::runtime("kvik-fs-files").await;

    let source = r#"
        import fs from "node:fs";
        import * as promises from "node:fs/promises";
        const base = FOLDER;
        const at = (name) => `${base}/${name}`;
        const lines = [];

        fs.writeFileSync(at("text"), "héllo");
        fs.appendFileSync(at("text"), Buffer.from(" world"));
        const bytes = fs.readFileSync(at("text"));
        lines.push(`${Buffer.isBuffer(bytes)} ${bytes.length} ${fs.readFileSync(at("text"), "utf8")}`);
        lines.push(fs.readFileSync(at("text"), { encoding: "hex" }).slice(0, 6));

        lines.push(String(fs.mkdirSync(at("a/b/c"), { recursive: true })).replace(base, "~"));
        lines.push(String(fs.mkdirSync(at("a/b/c"), { recursive: true })));
        fs.writeFileSync(at("a/z"), "");
        fs.writeFileSync(at("a/b/y"), "");
        lines.push(fs.readdirSync(at("a"), { recursive: true }).join(" "));
        lines.push(
          fs
            .readdirSync(at("a"), { withFileTypes: true })
            .map((entry) => `${entry.name}:${entry.isDirectory() ? "d" : "f"}:${entry.parentPath === at("a")}`)
            .join(" "),
        );

        const fd = fs.openSync(at("fd"), "w+");
        lines.push(String(fs.writeSync(fd, "abcdef")));
        fs.writeSync(fd, "XY", 1);
        const part = Buffer.alloc(4);
        lines.push(`${fs.readSync(fd, part, 0, 4, 0)} ${part.toString()}`);
        lines.push(`${fs.fstatSync(fd).size} ${fs.fstatSync(fd).isFile()}`);
        fs.closeSync(fd);

        const stats = fs.statSync(at("a"));
        lines.push(`${stats.isDirectory()} ${stats.isFile()} ${stats.mtime instanceof Date}`);
        fs.symlinkSync("text", at("link"));
        lines.push(`${fs.lstatSync(at("link")).isSymbolicLink()} ${fs.statSync(at("link")).isFile()} ${fs.readlinkSync(at("link"))}`);
        lines.push(String(fs.realpathSync(at("link")) === fs.realpathSync(at("text"))));

        fs.cpSync(at("a"), at("copy"), { recursive: true });
        lines.push(fs.readdirSync(at("copy"), { recursive: true }).join(" "));
        fs.rmSync(at("copy"), { recursive: true });
        lines.push(String(fs.existsSync(at("copy"))));

        lines.push(await promises.readFile(at("text"), "utf8"));
        await promises.writeFile(at("promise"), "p");
        lines.push((await promises.readdir(base)).join(" "));
        {
          await using handle = await promises.open(at("promise"), "r+");
          await handle.write("q", 1);
          lines.push(`${await handle.readFile("utf8")} ${handle.fd > 2}`);
        }

        const order = [];
        await new Promise((resolve) => {
          fs.readFile(at("promise"), "utf8", (error, text) => {
            order.push(`callback ${error} ${text}`);
            resolve();
          });
          order.push("after the call");
        });
        lines.push(order.join(", "));
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-files", &source).await;

    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "true 12 héllo world",
            "68c3a9",
            "~/a",
            "undefined",
            "b z b/c b/y",
            "b:d:true z:f:true",
            "6",
            "4 aXYd",
            "6 true",
            "true false true",
            "true true text",
            "true",
            "b z b/c b/y",
            "false",
            "héllo world",
            "a fd link promise text",
            "pq true",
            "after the call, callback null pq",
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn cp_checks_the_paths_before_it_changes_anything_and_keeps_the_files_of_node() {
    let (result, node) = common::run_script("cp").await;
    assert_eq!(result, node);
}

#[tokio::test(flavor = "local")]
async fn the_arguments_and_the_results_of_each_operation_are_those_of_node() {
    let (result, node) = common::run_script("behaviors").await;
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
    let source = include_str!("../../../conformance/builtins/async-local-storage.js").replace(
        "console.log(JSON.stringify(seen));",
        "globalThis.result = JSON.stringify(seen);",
    );

    let runtime = common::runtime("kvik-fs-async-hooks").await;
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-async-hooks", &source).await;

    let node = r#"[["s","","default",null],[1,"a","b"],[1,2,null],[3,4,"default"],["enterWith",6],["after","default"],["threw","default"],["microtask",8],["immediate",8],["timeout",8],["after a callback that entered","default"],["readFile callback",9],["after a job that entered","default"],["interval","interval"],["interval","interval"],["microtask this",false],["lengths",0,1]]"#;
    assert_eq!(result, node);
}
