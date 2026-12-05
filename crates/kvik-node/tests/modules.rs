//! The install of the modules of Node, their names, and the invariants that a reader of a buffer or a path counts on.
//! The parity with Node over many inputs is in `conformance.rs`.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use kvik_core::Runtime;

/// A runtime with the web globals and the modules of Node.
async fn runtime(name: &str) -> Runtime {
    let runtime = kvik_core::testing::runtime(name).await;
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
        import url, { fileURLToPath } from "node:url";
        globalThis.result = JSON.stringify([
          buffer.Buffer === Buffer, path.join === join, path.posix === path, posix === path,
          url.fileURLToPath === fileURLToPath, url.URL === URL, url.URLSearchParams === URLSearchParams,
        ]);
        "#,
    )
    .await;
    assert_eq!(result, "[true,true,true,true,true,true,true]");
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
        globalThis.result = [Buffer.from("a").toString("hex"), path.join("a", "b"), fileURLToPath("file:///x"), join("c", "d")].join(" ");
        "#,
    )
    .await;
    assert_eq!(result, "61 a/b /x c/d");
}

#[tokio::test(flavor = "local")]
async fn the_install_adds_the_buffer_and_global_globals() {
    let bare = kvik_core::testing::runtime("kvik-node-no-globals").await;
    kvik_web::install(&bare).await.unwrap();
    let before = kvik_core::testing::run_module(
        &bare,
        "kvik-node-no-globals",
        "globalThis.result = [typeof Buffer, typeof global].join(' ');",
    )
    .await;
    assert_eq!(before, "undefined undefined");

    let after = run(
        "kvik-node-globals",
        r#"
        import { Buffer } from "node:buffer";
        globalThis.result = [globalThis.Buffer === Buffer, global === globalThis, Object.keys(globalThis).includes("Buffer")].join(" ");
        "#,
    )
    .await;
    assert_eq!(after, "true true false");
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
async fn a_slice_shares_the_memory_of_its_buffer() {
    let result = run(
        "kvik-node-slice",
        r#"
        import { Buffer } from "node:buffer";
        const bytes = Buffer.from("abcdef");
        const slice = bytes.slice(1, 4);
        const sub = bytes.subarray(-2);
        slice[0] = 0x58;
        sub[1] = 0x59;
        globalThis.result = [bytes.toString(), slice.toString(), sub.toString(), Buffer.isBuffer(slice), Buffer.isBuffer(sub), Buffer.isBuffer(bytes.map((byte) => byte))].join(" ");
        "#,
    )
    .await;
    assert_eq!(result, "aXcdeY Xcd eY true true true");
}

#[tokio::test(flavor = "local")]
async fn text_encodings_follow_node_for_malformed_input() {
    let result = run(
        "kvik-node-encodings",
        r#"
        import { Buffer } from "node:buffer";
        const hex = (text, encoding) => Buffer.from(text, encoding).toString("hex");
        globalThis.result = JSON.stringify({
          oddHex: hex("abc", "hex"),
          badHex: hex("abzz", "hex"),
          firstBadHex: hex("zzab", "hex"),
          urlSafe: hex("-_-_", "base64"),
          standard: hex("+/+/", "base64url"),
          paddingEnds: hex("YQ==YQ==", "base64"),
          skipped: hex("YW$ Jj\n", "base64"),
          missingPadding: hex("YWJ", "base64"),
          lowByte: hex("ŁłŃń", "base64"),
          utf16: hex("a€😀", "utf16le"),
          oddUtf16: Buffer.from([0x61, 0x00, 0x62]).toString("utf16le"),
          lone: hex("\ud800", "utf8"),
          bom: Buffer.from("﻿a").toString().length,
          latin1: hex("é€", "latin1"),
          ascii: Buffer.from([0xe9, 0x41]).toString("ascii"),
          base64url: Buffer.from([0xfb, 0xff]).toString("base64url"),
          base64: Buffer.from([0xfb, 0xff]).toString("base64"),
          length: [Buffer.byteLength("aGVsbG8=", "base64"), Buffer.byteLength("€"), Buffer.byteLength("€", "ucs2")],
        });
        "#,
    )
    .await;
    assert_eq!(
        result,
        r#"{"oddHex":"ab","badHex":"ab","firstBadHex":"","urlSafe":"fbffbf","standard":"fbffbf","paddingEnds":"61","skipped":"616263","missingPadding":"6162","lowByte":"001083","utf16":"6100ac203dd800de","oddUtf16":"a","lone":"efbfbd","bom":2,"latin1":"e9ac","ascii":"iA","base64url":"-_8","base64":"+/8=","length":[5,3,2]}"#
    );
}

#[tokio::test(flavor = "local")]
async fn an_error_has_the_code_and_the_message_of_node() {
    let result = run(
        "kvik-node-errors",
        r#"
        import { Buffer } from "node:buffer";
        import path from "node:path";
        const caught = (run) => {
          try { run(); } catch (error) { return `${error.name} ${error.code}: ${error.message}`; }
          return "no error";
        };
        globalThis.result = [
          caught(() => Buffer.alloc(4).readUInt16LE(3)),
          caught(() => Buffer.alloc(4).writeUInt8(256)),
          caught(() => Buffer.alloc(4).readUInt8("1")),
          caught(() => Buffer.from("a").toString("utf9")),
          caught(() => Buffer.from(5)),
          caught(() => path.join("a", 1)),
        ].join("\n");
        "#,
    )
    .await;
    assert_eq!(
        result,
        "RangeError ERR_OUT_OF_RANGE: The value of \"offset\" is out of range. It must be >= 0 and <= 2. Received 3\n\
         RangeError ERR_OUT_OF_RANGE: The value of \"value\" is out of range. It must be >= 0 and <= 255. Received 256\n\
         TypeError ERR_INVALID_ARG_TYPE: The \"offset\" argument must be of type number. Received type string ('1')\n\
         TypeError ERR_UNKNOWN_ENCODING: Unknown encoding: utf9\n\
         TypeError ERR_INVALID_ARG_TYPE: The first argument must be of type string or an instance of Buffer, ArrayBuffer, or Array or an Array-like Object. Received type number (5)\n\
         TypeError ERR_INVALID_ARG_TYPE: The \"path\" argument must be of type string. Received type number (1)"
    );
}

#[tokio::test(flavor = "local")]
async fn a_file_url_and_a_path_convert_both_ways() {
    let result = run(
        "kvik-node-url",
        r#"
        import { fileURLToPath, pathToFileURL } from "node:url";
        const path = "/tmp/a b/c#d?e%f\\g~h/é";
        const url = pathToFileURL(path);
        globalThis.result = [url.href, fileURLToPath(url), fileURLToPath(url.href) === path, pathToFileURL("/x/").href].join("\n");
        "#,
    )
    .await;
    assert_eq!(
        result,
        "file:///tmp/a%20b/c%23d%3Fe%25f%5Cg%7Eh/%C3%A9\n/tmp/a b/c#d?e%f\\g~h/é\ntrue\nfile:///x/"
    );
}
