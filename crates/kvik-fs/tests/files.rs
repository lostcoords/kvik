//! The work of `node:fs` on real files, with the results that Node gives for the same calls.

#[tokio::test(flavor = "local")]
async fn the_sync_callback_and_promise_forms_give_the_results_of_node() {
    let folder = kvik_core::testing::folder("kvik-fs-files");
    let runtime = kvik_core::testing::runtime("kvik-fs-files").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();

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
