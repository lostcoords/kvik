//! A failure of `kvik:fs` rejects with the error that Deno gives: the class of `kvik:errors`, the POSIX `code`, and the
//! text of the operating system with the operation and the path.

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
            // A failure without a class of its own is an `Error` with its code.
            "true ENOTEMPTY",
        ]
    );
}
