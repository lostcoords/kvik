//! The install of the modules of Node, their names, and the invariants that a reader of a buffer or a path counts on.
//! The parity with Node over many inputs is in `compat.rs`.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use kvik_core::Runtime;

/// A runtime with the web globals and the modules of Node.
async fn runtime(name: &str) -> Runtime {
    let runtime = kvik_core::testing::runtime(name);
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    runtime
}

/// The text that the module `source` puts in `globalThis.result`.
async fn run(name: &str, source: &str) -> String {
    kvik_core::testing::run_module(&runtime(name).await, name, source).await
}

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    kvik_core::testing::assert_native_declaration(
        &runtime("kvik-node-natives").await,
        kvik_node::NATIVE,
        include_str!("../types/native.d.ts"),
    )
    .await;
}

#[tokio::test(flavor = "local")]
async fn each_module_has_a_default_export_and_named_exports() {
    let result = run(
        "kvik-node-exports",
        r#"
        import buffer, { Buffer } from "node:buffer";
        import path, { join, posix } from "node:path";
        import posixPath from "node:path/posix";
        import url, { fileURLToPath } from "node:url";
        import stream, { Readable, Stream } from "node:stream";
        import promises, { pipeline } from "node:stream/promises";
        import util, { format, types } from "node:util";
        import utilTypes, { isDate } from "node:util/types";
        import win32, { posix as win32Posix } from "node:path/win32";
        import os, { homedir } from "node:os";
        import assert, { strictEqual } from "node:assert";
        import strict, { equal } from "node:assert/strict";
        import decoders, { StringDecoder } from "node:string_decoder";
        import timers, { setTimeout as timeout } from "node:timers";
        import timerPromises, { setTimeout as sleep } from "node:timers/promises";
        const checks = [
          buffer.Buffer === Buffer, path.join === join, path.posix === path, posix === path, posixPath === path,
          url.fileURLToPath === fileURLToPath, url.URL === URL, url.URLSearchParams === URLSearchParams,
          stream === Stream, stream.Readable === Readable, stream.promises === promises, promises.pipeline === pipeline,
          util.format === format, util.types === types, utilTypes === types, utilTypes.isDate === isDate,
          path.win32 === win32, win32Posix === path, win32.win32 === win32, os.homedir === homedir,
          assert.strictEqual === strictEqual, assert.strict === strict, strict.equal === strictEqual, equal === strictEqual,
          decoders.StringDecoder === StringDecoder, timers.setTimeout === timeout, timeout === globalThis.setTimeout,
          timers.promises === timerPromises, timerPromises.setTimeout === sleep,
        ];
        globalThis.result = JSON.stringify(checks.flatMap((same, index) => (same ? [] : [index])));
        "#,
    )
    .await;
    assert_eq!(result, "[]", "the indexes of the checks that failed");
}

#[tokio::test(flavor = "local")]
async fn a_bare_name_is_the_module_of_node() {
    let result = run(
        "kvik-node-bare",
        r#"
        import { Buffer } from "buffer";
        import path from "path";
        import { fileURLToPath } from "url";
        import { join } from "path";
        import { basename } from "path/posix";
        import { Readable } from "stream";
        import { finished } from "stream/promises";
        import { format } from "util";
        import { isDate } from "util/types";
        import { join as winJoin } from "path/win32";
        import { EOL } from "os";
        import { ok } from "assert";
        import { deepEqual } from "assert/strict";
        import { StringDecoder } from "string_decoder";
        import { setImmediate } from "timers";
        import { scheduler } from "timers/promises";
        ok(true);
        deepEqual([1], [1]);
        globalThis.result = [Buffer.from("a").toString("hex"), path.join("a", "b"), fileURLToPath("file:///x"), join("c", "d"), basename("/e/f"), typeof Readable.from, typeof finished, format("%d", 3), isDate(new Date()), winJoin("a", "b"), JSON.stringify(EOL), new StringDecoder().write(Buffer.from("é")), typeof setImmediate, typeof scheduler.wait].join(" ");
        "#,
    )
    .await;
    assert_eq!(
        result,
        r#"61 a/b /x c/d f function function 3 true a\b "\n" é function function"#
    );
}

#[tokio::test(flavor = "local")]
async fn the_install_adds_the_buffer_and_global_globals() {
    let bare = kvik_core::testing::runtime("kvik-node-no-globals");
    kvik_web::install(&bare).await.unwrap();
    let before = kvik_core::testing::run_module(
        &bare,
        "kvik-node-no-globals",
        "globalThis.result = [typeof Buffer, typeof global].join(' ');",
    )
    .await;
    assert_eq!(before, "undefined undefined");
    drop(bare);

    let after = run(
        "kvik-node-globals",
        r#"
        import { Buffer } from "node:buffer";
        const keys = Object.keys(globalThis);
        globalThis.result = [globalThis.Buffer === Buffer, global === globalThis, keys.includes("Buffer"), keys.includes("global")].join(" ");
        "#,
    )
    .await;
    assert_eq!(after, "true true false true");
}

#[tokio::test(flavor = "local")]
async fn a_lazy_global_becomes_its_value_at_the_first_read_and_a_write_before_wins() {
    let result = run(
        "kvik-node-lazy-globals",
        r#"
        const before = Object.getOwnPropertyDescriptor(globalThis, "URL");
        const url = URL;
        const after = Object.getOwnPropertyDescriptor(globalThis, "URL");
        globalThis.Buffer = 5;
        const buffer = Object.getOwnPropertyDescriptor(globalThis, "Buffer");
        globalThis.result = JSON.stringify([
          typeof before.get, before.enumerable, typeof url, after.value === url, after.writable, after.enumerable,
          new URL("https://a.b/c").pathname, Buffer, buffer.value, buffer.enumerable,
        ]);
        "#,
    )
    .await;
    assert_eq!(
        result,
        r#"["function",false,"function",true,true,false,"/c",5,5,false]"#
    );

    let sealed = run(
        "kvik-node-lazy-sealed",
        r#"
        globalThis.result = "";
        Object.seal(globalThis);
        globalThis.result = [typeof URL, URL === URL, new TextEncoder().encode("é").length, Buffer.from("a").length].join(" ");
        "#,
    )
    .await;
    assert_eq!(
        sealed, "function true 2 1",
        "a sealed globalThis keeps the accessors, which still give the values"
    );
}

#[tokio::test(flavor = "local")]
async fn resolve_starts_in_the_working_folder_of_the_process() {
    let folder = std::env::current_dir().unwrap();
    let folder = folder.to_str().unwrap();
    let result = run(
        "kvik-node-cwd",
        r#"
        import path from "node:path";
        globalThis.result = [path.resolve(), path.resolve("."), path.resolve("a/../b"), path.relative(path.resolve(), "/"), path.resolve("/x", "y")].join("\n");
        "#,
    )
    .await;
    let up = vec![".."; folder.split('/').filter(|part| !part.is_empty()).count()].join("/");
    assert_eq!(result, format!("{folder}\n{folder}\n{folder}/b\n{up}\n/x/y"));
}

#[tokio::test(flavor = "local")]
async fn the_stack_of_an_error_of_node_starts_in_the_public_function() {
    let result = run(
        "kvik-node-stack",
        r#"
        import path from "node:path";
        const frames = [];
        try { path.join("a", 1); } catch (error) { frames.push(error.stack); }
        try { path.basename("a", 1); } catch (error) { frames.push(error.stack); }
        const top = (stack) => stack.split("\n").find((line) => /^\s+at /.test(line)).trim().split(" ")[1];
        globalThis.result = frames.map((stack) => `${/kvik:internal/.test(stack)} ${top(stack)}`).join("\n");
        "#,
    )
    .await;
    assert_eq!(result, "false join\nfalse basename");
}

#[tokio::test(flavor = "local")]
async fn after_an_await_the_store_is_the_default_and_never_the_store_of_another_run() {
    let result = run(
        "kvik-node-async-hooks-await",
        r#"
        import { AsyncLocalStorage } from "node:async_hooks";
        const storage = new AsyncLocalStorage({ defaultValue: "default" });
        const settle = storage.run("settler", () => new Promise((resolve) => setTimeout(resolve, 1)));
        const awaited = storage.run("awaiter", async () => {
          await settle;
          return storage.getStore();
        });
        globalThis.result = JSON.stringify([await awaited, storage.getStore()]);
        "#,
    )
    .await;

    assert_eq!(result, r#"["default","default"]"#);
}

#[tokio::test(flavor = "local")]
async fn assertions_narrow_the_value_they_check_and_reject_a_mismatch() {
    let result = run("kvik-node-assertion-narrowing", include_str!("scripts/assertions.ts")).await;
    assert_eq!(result, "OK ok okok");
}

#[tokio::test(flavor = "local")]
async fn stream_subclasses_flush_and_web_sources_infer_their_controllers() {
    let result = run("kvik-node-stream-subclass", include_str!("scripts/streams.ts")).await;
    assert_eq!(result, "A B ! web");
}
