//! A failure of `kvik:fs` rejects with the error that Deno gives: the class of `kvik:errors`, the POSIX `code`, and the
//! text of the operating system with the operation and the path. A bad argument rejects with a `TypeError` or a
//! `RangeError` before the operation starts.

#[tokio::test(flavor = "local")]
async fn a_failure_gives_the_class_the_code_and_the_message_of_deno() {
    let folder = kvik_core::testing::folder("kvik-fs-errors-files");
    std::fs::create_dir(folder.join("full")).unwrap();
    std::fs::write(folder.join("full/a"), "").unwrap();
    std::fs::write(folder.join("exists"), "").unwrap();
    let runtime = kvik_core::testing::runtime("kvik-fs-errors").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();

    let source = r#"
        import * as errors from "kvik:errors";
        import * as fs from "kvik:fs";
        const lines = [];
        const show = (error) => `${error instanceof errors[error.name] ? "class" : "other"} ${error.name} ${error.code} ${error.message}`;
        const cases = [
          () => fs.readFile("none", { folder: FOLDER }),
          () => fs.readTextFile("full", { folder: FOLDER }),
          () => fs.writeFile("no/x", new Uint8Array(), { folder: FOLDER }),
          () => fs.writeFile("exists", new Uint8Array(), { folder: FOLDER, createNew: true }),
          () => Array.fromAsync(fs.readDir("exists", { folder: FOLDER })),
          () => fs.stat("none", { folder: FOLDER }),
          () => fs.lstat("none", { folder: FOLDER }),
          () => fs.mkdir("full", { folder: FOLDER }),
          () => fs.remove("none", { folder: FOLDER }),
          () => fs.rename("none", "other", { folder: FOLDER }),
        ];
        for (const run of cases) lines.push(await run().then(() => "fulfilled", show));
        const full = await fs.remove("full", { folder: FOLDER }).then(() => undefined, (error) => error);
        lines.push(`${full.constructor === Error} ${full.code}`);
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-errors", &source).await;

    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "class NotFound ENOENT No such file or directory (os error 2): readfile 'none'",
            "class IsADirectory EISDIR Is a directory (os error 21): readfile 'full'",
            "class NotFound ENOENT No such file or directory (os error 2): writefile 'no/x'",
            "class AlreadyExists EEXIST File exists (os error 17): writefile 'exists'",
            "class NotADirectory ENOTDIR Not a directory (os error 20): readdir 'exists'",
            "class NotFound ENOENT No such file or directory (os error 2): stat 'none'",
            "class NotFound ENOENT No such file or directory (os error 2): lstat 'none'",
            "class AlreadyExists EEXIST File exists (os error 17): mkdir 'full'",
            "class NotFound ENOENT No such file or directory (os error 2): remove 'none'",
            "class NotFound ENOENT No such file or directory (os error 2): rename 'none' -> 'other'",
            "true ENOTEMPTY",
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn a_bad_number_or_data_rejects_before_the_operation_and_a_good_one_goes_through() {
    let folder = kvik_core::testing::folder("kvik-fs-arguments-files");
    std::fs::write(folder.join("text"), "abcdef").unwrap();
    let runtime = kvik_core::testing::runtime("kvik-fs-arguments").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();

    let source = r#"
        import * as fs from "kvik:fs";
        const folder = FOLDER;
        const show = (error) => `${error.name}: ${error.message}`;
        const lines = [];
        const cases = [
          ["read position NaN", () => fs.readFile("text", { folder, position: NaN })],
          ["read position 1.9", () => fs.readFile("text", { folder, position: 1.9 })],
          ["read position -1", () => fs.readFile("text", { folder, position: -1 })],
          ["read position Infinity", () => fs.readFile("text", { folder, position: Infinity })],
          ["read position null", () => fs.readFile("text", { folder, position: null })],
          ["read position string", () => fs.readFile("text", { folder, position: "1" })],
          ["read length NaN", () => fs.readFile("text", { folder, length: NaN })],
          ["read length -1", () => fs.readFile("text", { folder, length: -1 })],
          ["read length null", () => fs.readFile("text", { folder, length: null })],
          ["write mode NaN", () => fs.writeFile("nan", new Uint8Array(), { folder, mode: NaN })],
          ["write mode 1.5", () => fs.writeFile("nan", new Uint8Array(), { folder, mode: 1.5 })],
          ["write mode -1", () => fs.writeFile("nan", new Uint8Array(), { folder, mode: -1 })],
          ["write mode 0o10000", () => fs.writeFile("nan", new Uint8Array(), { folder, mode: 0o10000 })],
          ["write mode string", () => fs.writeTextFile("nan", "", { folder, mode: "600" })],
          ["mkdir mode NaN", () => fs.mkdir("nan", { folder, mode: NaN })],
          ["write string data", () => fs.writeFile("nan", "x", { folder })],
        ];
        for (const [name, run] of cases) lines.push(`${name} => ${await run().then(() => "fulfilled", show)}`);

        const part = await fs.readFile("text", { folder, position: 2, length: 3 });
        await fs.writeFile("mode", new Uint8Array(), { folder, mode: 0o7777 });
        await fs.writeTextFile("lone", "a\uD800b", { folder });
        lines.push(new TextDecoder().decode(part));
        lines.push([...await fs.readFile("lone", { folder })].join(","));
        lines.push((await fs.stat("mode", { folder })).isFile);
        lines.push(await fs.stat("nan", { folder }).then(() => "exists", () => "missing"));
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &format!("{:?}", folder.display().to_string()));
    let result = kvik_core::testing::run_module(&runtime, "kvik-fs-arguments", &source).await;

    let position = |got: &str| {
        format!("RangeError: The option position must be an integer from 0 to 9007199254740991, got: {got}")
    };
    let length =
        |got: &str| format!("RangeError: The option length must be an integer from 0 to 9007199254740991, got: {got}");
    let mode = |got: &str| format!("RangeError: The option mode must be an integer from 0 to 4095, got: {got}");
    assert_eq!(
        result.lines().map(str::to_owned).collect::<Vec<_>>(),
        [
            format!("read position NaN => {}", position("NaN")),
            format!("read position 1.9 => {}", position("1.9")),
            format!("read position -1 => {}", position("-1")),
            format!("read position Infinity => {}", position("Infinity")),
            "read position null => TypeError: The option position must be a number, got: null (object)".to_owned(),
            "read position string => TypeError: The option position must be a number, got: 1 (string)".to_owned(),
            format!("read length NaN => {}", length("NaN")),
            format!("read length -1 => {}", length("-1")),
            "read length null => TypeError: The option length must be a number, got: null (object)".to_owned(),
            format!("write mode NaN => {}", mode("NaN")),
            format!("write mode 1.5 => {}", mode("1.5")),
            format!("write mode -1 => {}", mode("-1")),
            format!("write mode 0o10000 => {}", mode("4096")),
            "write mode string => TypeError: The option mode must be a number, got: 600 (string)".to_owned(),
            format!("mkdir mode NaN => {}", mode("NaN")),
            "write string data => TypeError: The data of writeFile must be a Uint8Array".to_owned(),
            "cde".to_owned(),
            "97,239,191,189,98".to_owned(),
            "true".to_owned(),
            "missing".to_owned(),
        ]
    );
}
