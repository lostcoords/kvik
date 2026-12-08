//! The contract of the global `process` with the host: the arguments that it gives, the exit code that it reads, and
//! the exit function that `process.exit` calls.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::cell::RefCell;
use std::rc::Rc;

use kvik_core::Runtime;

async fn runtime(name: &str, main: &str, args: &[&str]) -> Runtime {
    let runtime = kvik_core::testing::runtime(name);
    kvik_process::set_main(&runtime, main);
    kvik_process::set_args(&runtime, args.iter().map(|&arg| arg.to_owned()).collect());
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();
    runtime
}

#[tokio::test(flavor = "local")]
async fn process_argv_holds_the_main_module_and_the_arguments_that_the_host_gives() {
    let runtime = runtime("kvik-process-args", "/app/main.ts", &["build", "--fast"]).await;

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-args",
        r#"
            import nodeProcess from "node:process";
            globalThis.result = [nodeProcess === process, JSON.stringify(process.argv.slice(1))].join(" ");
        "#,
    )
    .await;

    assert_eq!(result, r#"true ["/app/main.ts","build","--fast"]"#);
}

#[tokio::test(flavor = "local")]
async fn the_exit_code_reaches_the_host_and_a_rejected_one_leaves_it() {
    let runtime = runtime("kvik-process-exit-code", "/main.ts", &[]).await;
    let code = kvik_process::exit_code(&runtime);

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit-code",
        r#"
            const set = (value) => {
              try {
                process.exitCode = value;
                return "set";
              } catch (error) {
                return error.code;
              }
            };
            globalThis.result = [process.exitCode, set("3"), set(1.5), set(true), process.exitCode].join(" ");
        "#,
    )
    .await;

    assert_eq!(result, " set ERR_OUT_OF_RANGE ERR_INVALID_ARG_TYPE 3");
    assert_eq!(code(), 3);
}

#[tokio::test(flavor = "local")]
async fn exit_gives_its_code_or_the_exit_code_to_the_host_and_a_rejected_code_never_reaches_it() {
    let runtime = runtime("kvik-process-exit", "/main.ts", &[]).await;
    let codes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&codes);
    kvik_process::set_exit_function(&runtime, move |code| seen.borrow_mut().push(code));

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit",
        r#"
            const call = (code) => {
              try {
                process.exit(code);
              } catch (error) {
                return error.code ?? error.message;
              }
            };
            const lines = [call(4), call(1.5)];
            process.exitCode = 7;
            lines.push(call());
            globalThis.result = lines.join("\n");
        "#,
    )
    .await;

    assert_eq!(*codes.borrow(), [4, 7]);
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "the host did not end the process",
            "ERR_OUT_OF_RANGE",
            "the host did not end the process"
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn a_fault_reaches_the_host_as_it_is_when_the_process_module_cannot_load() {
    let runtime = runtime("kvik-process-fault-fallback", "/main.ts", &[]).await;
    let faults = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&faults);
    runtime.set_fault_function(move |error| seen.borrow_mut().push(error.message));

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-fault-fallback",
        r#"
            Object.defineProperties = undefined;
            setTimeout(() => { throw new Error("the error of the program"); });
            globalThis.result = "started";
        "#,
    )
    .await;
    runtime.wait_for_idle().await;

    assert_eq!(result, "started");
    assert_eq!(
        *faults.borrow(),
        ["the error of the program"],
        "not the failed load of the process module"
    );
}
