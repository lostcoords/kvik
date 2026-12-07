//! A program that does not start throws the error that Deno gives: the class of `kvik:errors`, the POSIX `code`, and
//! the text after `Failed to spawn`. A field of the wrong type throws a `TypeError` before the start.

#[tokio::test(flavor = "local")]
async fn a_failed_start_gives_the_class_the_code_and_the_message_of_deno() {
    let folder = kvik_core::testing::folder("kvik-process-errors-files");
    std::fs::write(folder.join("plain"), "").unwrap();
    let runtime = kvik_core::testing::runtime("kvik-process-errors");
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();

    let source = r#"
        import * as errors from "kvik:errors";
        import { Command } from "kvik:process";
        const show = (error) => `${error instanceof errors[error.name] ? "class" : "other"} ${error.name} ${error.code} ${error.message}`;
        const start = (command, options) => {
          try {
            new Command(command, options).spawn();
            return "started";
          } catch (error) {
            return show(error);
          }
        };
        globalThis.result = [
          start("kvik-no-such-program"),
          start("ls", { cwd: "FOLDER/none" }),
          start("FOLDER/plain"),
          await new Command("kvik-no-such-program").output().then(() => "fulfilled", show),
        ].join("\n");
    "#
    .replace("FOLDER", &folder.display().to_string());
    let result = kvik_core::testing::run_module(&runtime, "kvik-process-errors", &source).await;

    let folder = folder.display();
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "class NotFound ENOENT Failed to spawn 'kvik-no-such-program': entity not found".to_owned(),
            format!("class NotFound ENOENT Failed to spawn 'ls': No such cwd '{folder}/none'"),
            format!("class PermissionDenied EACCES Failed to spawn '{folder}/plain': Permission denied (os error 13)"),
            "class NotFound ENOENT Failed to spawn 'kvik-no-such-program': entity not found".to_owned(),
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn a_field_of_the_wrong_type_throws_a_type_error_before_the_start() {
    let folder = kvik_core::testing::folder("kvik-process-types-files");
    let runtime = kvik_core::testing::runtime("kvik-process-types");
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();

    let source = r#"
        import { Command } from "kvik:process";
        const show = (error) => `${error.name}: ${error.message}`;
        const touch = ["FOLDER/never"];
        const cases = [
          new Command("touch", { args: [1] }),
          new Command("touch", { args: [...touch, null] }),
          new Command("touch", { args: "FOLDER/never" }),
          new Command("touch", { args: touch, env: { A: 1 } }),
          new Command("touch", { args: touch, env: "A=1" }),
          new Command("touch", { args: touch, cwd: 5 }),
          new Command(5),
        ];
        const lines = [];
        for (const command of cases) {
          lines.push(await command.output().then(() => "fulfilled", show));
          try {
            command.spawn();
            lines.push("started");
          } catch (error) {
            lines.push(show(error));
          }
        }
        lines.push(await new Command("touch", { args: ["FOLDER/started"], env: { A: "1" } }).output().then((o) => o.success, show));
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &folder.display().to_string());
    let result = kvik_core::testing::run_module(&runtime, "kvik-process-types", &source).await;

    let mut expected = Vec::new();
    for message in [
        "The option args must be an array of strings",
        "The option args must be an array of strings",
        "The option args must be an array of strings",
        "The option env must be an object with string values",
        "The option env must be an object with string values",
        "The option cwd must be a string",
        "The command must be a string",
    ] {
        expected.push(format!("TypeError: {message}"));
        expected.push(format!("TypeError: {message}"));
    }
    expected.push("true".to_owned());
    assert_eq!(result.lines().map(str::to_owned).collect::<Vec<_>>(), expected);
    assert!(folder.join("started").exists(), "the valid call starts the program");
    assert!(!folder.join("never").exists(), "a rejected call starts no program");
}
