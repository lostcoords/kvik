//! A program that does not start throws the error that Deno gives: the class of `kvik:errors`, the POSIX `code`, and
//! the text after `Failed to spawn`.

#[tokio::test(flavor = "local")]
async fn a_failed_start_gives_the_class_the_code_and_the_message_of_deno() {
    let folder = kvik_core::testing::folder("kvik-process-errors-files");
    std::fs::write(folder.join("plain"), "").unwrap();
    let runtime = kvik_core::testing::runtime("kvik-process-errors").await;
    kvik_web::install(&runtime).await.unwrap();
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
