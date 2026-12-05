//! A failure of `node:fs` throws the error of Node: the code, the text of libuv, the system call, and the paths in the
//! message, and the fields `errno`, `code`, `syscall`, `path`, and `dest`. The sync form throws it, and the promise form
//! rejects with it. A bad argument throws from the sync and the callback forms, and rejects from `node:fs/promises`.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

/// A runtime with `node:fs`.
async fn runtime(name: &str) -> kvik_core::Runtime {
    let runtime = kvik_core::testing::runtime(name).await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();
    runtime
}

#[tokio::test(flavor = "local")]
async fn a_failure_gives_the_message_and_the_fields_of_node() {
    let folder = kvik_core::testing::folder("kvik-fs-errors-files");
    std::fs::create_dir(folder.join("full")).unwrap();
    std::fs::write(folder.join("full/a"), "").unwrap();
    std::fs::write(folder.join("exists"), "").unwrap();
    let runtime = runtime("kvik-fs-errors").await;

    let source = r#"
        import fs from "node:fs";
        import * as promises from "node:fs/promises";
        const at = (name) => `${FOLDER}/${name}`;
        const show = (error) =>
          `${error.constructor.name} ${error.message.replaceAll(FOLDER, "~")} | ${Object.keys(error).join(",")} ${error.errno}`;
        const sync = [
          () => fs.readFileSync(at("none")),
          () => fs.readFileSync(at("full")),
          () => fs.writeFileSync(at("no/x"), ""),
          () => fs.openSync(at("exists"), "wx"),
          () => fs.readdirSync(at("exists")),
          () => fs.statSync(at("none")),
          () => fs.lstatSync(at("none")),
          () => fs.mkdirSync(at("full")),
          () => fs.rmSync(at("none")),
          () => fs.rmdirSync(at("full")),
          () => fs.renameSync(at("none"), at("other")),
          () => fs.copyFileSync(at("exists"), at("exists"), fs.constants.COPYFILE_EXCL),
          () => fs.closeSync(999),
        ];
        const lines = [];
        for (const run of sync) {
          try {
            run();
            lines.push("returned");
          } catch (error) {
            lines.push(show(error));
          }
        }
        lines.push(await promises.readFile(at("none")).then(() => "fulfilled", show));
        lines.push(await promises.rm(at("full")).then(() => "fulfilled", (error) => `${error.name} ${error.code}`));
        lines.push(String(fs.statSync(at("none"), { throwIfNoEntry: false })));
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-errors", &source).await;

    let fields = "errno,code,syscall";
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            format!("Error ENOENT: no such file or directory, open '~/none' | {fields},path -2"),
            format!("Error EISDIR: illegal operation on a directory, read | {fields} -21"),
            format!("Error ENOENT: no such file or directory, open '~/no/x' | {fields},path -2"),
            format!("Error EEXIST: file already exists, open '~/exists' | {fields},path -17"),
            format!("Error ENOTDIR: not a directory, scandir '~/exists' | {fields},path -20"),
            format!("Error ENOENT: no such file or directory, stat '~/none' | {fields},path -2"),
            format!("Error ENOENT: no such file or directory, lstat '~/none' | {fields},path -2"),
            format!("Error EEXIST: file already exists, mkdir '~/full' | {fields},path -17"),
            format!("Error ENOENT: no such file or directory, lstat '~/none' | {fields},path -2"),
            format!(
                "Error ENOTEMPTY: directory not empty, rmdir '~/full' | {fields},path -{}",
                rustix::io::Errno::NOTEMPTY.raw_os_error()
            ),
            format!("Error ENOENT: no such file or directory, rename '~/none' -> '~/other' | {fields},path,dest -2"),
            format!("Error EEXIST: file already exists, copyfile '~/exists' -> '~/exists' | {fields},path,dest -17"),
            format!("Error EBADF: bad file descriptor, close | {fields} -9"),
            format!("Error ENOENT: no such file or directory, open '~/none' | {fields},path -2"),
            "SystemError ERR_FS_EISDIR".to_owned(),
            "undefined".to_owned(),
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn a_bad_argument_throws_from_the_sync_and_callback_forms_and_rejects_from_promises() {
    let runtime = runtime("kvik-fs-arguments").await;

    let source = r#"
        import fs from "node:fs";
        import * as promises from "node:fs/promises";
        const show = (error) => `${error.name} ${error.code} ${error.message}`;
        const thrown = (run) => {
          try {
            run();
            return "returned";
          } catch (error) {
            return show(error);
          }
        };
        const lines = [
          thrown(() => fs.readFileSync(undefined)),
          thrown(() => fs.readFileSync(12.5)),
          thrown(() => fs.readFileSync("a\u0000b")),
          thrown(() => fs.openSync("x", "zz")),
          thrown(() => fs.chmodSync("x", -1)),
          thrown(() => fs.chmodSync("x", "9")),
          thrown(() => fs.closeSync(-1)),
          thrown(() => fs.readFile(undefined, () => {})),
          thrown(() => fs.readFile("x")),
          thrown(() => fs.readFile("x", "utf8")),
          String(fs.existsSync(undefined)),
        ];
        const pending = promises.readFile(undefined);
        lines.push(pending instanceof Promise ? "promise" : "no promise");
        lines.push(await pending.then(() => "fulfilled", show));
        globalThis.result = lines.join("\n");
    "#;
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-arguments", source).await;

    let path =
        "TypeError ERR_INVALID_ARG_TYPE The \"path\" argument must be of type string or an instance of Buffer or URL.";
    assert_eq!(
        result.lines().map(str::to_owned).collect::<Vec<_>>(),
        [
            format!("{path} Received undefined"),
            format!("{path} Received type number (12.5)"),
            "TypeError ERR_INVALID_ARG_VALUE The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received 'a\u{0}b'".to_owned(),
            "TypeError ERR_INVALID_ARG_VALUE The argument 'flags' is invalid. Received 'zz'".to_owned(),
            "RangeError ERR_OUT_OF_RANGE The value of \"mode\" is out of range. It must be >= 0 && <= 4294967295. Received -1".to_owned(),
            "TypeError ERR_INVALID_ARG_VALUE The argument 'mode' must be a 32-bit unsigned integer or an octal string. Received '9'".to_owned(),
            "RangeError ERR_OUT_OF_RANGE The value of \"fd\" is out of range. It must be >= 0 && <= 2147483647. Received -1".to_owned(),
            format!("{path} Received undefined"),
            "TypeError ERR_INVALID_ARG_TYPE The \"cb\" argument must be of type function. Received undefined".to_owned(),
            "TypeError ERR_INVALID_ARG_TYPE The \"cb\" argument must be of type function. Received type string ('utf8')"
                .to_owned(),
            "false".to_owned(),
            "promise".to_owned(),
            format!("{path} Received undefined"),
        ]
    );
}
