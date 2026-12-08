//! The process part of `kvik:process`, as the namespace `Deno`: the arguments of the host, `exit`, and `exitCode`.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::cell::RefCell;
use std::rc::Rc;

use kvik_core::Runtime;

async fn runtime(name: &str) -> Runtime {
    let runtime = kvik_core::testing::runtime(name);
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();
    runtime
}

#[tokio::test(flavor = "local")]
async fn a_script_reads_the_arguments_that_the_host_gives() {
    let runtime = runtime("kvik-process-args").await;
    kvik_process::set_args(&runtime, vec!["build".to_owned(), "--fast".to_owned()]);

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-args",
        r#"
            import process, { args } from "kvik:process";
            globalThis.result = [JSON.stringify(args), process.args === args, Object.isFrozen(args)].join(" ");
        "#,
    )
    .await;

    assert_eq!(result, r#"["build","--fast"] true true"#);
}

#[tokio::test(flavor = "local")]
async fn the_exit_code_of_a_script_reaches_the_host() {
    let runtime = runtime("kvik-process-exit-code").await;

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit-code",
        r#"
            import process from "kvik:process";
            const before = process.exitCode;
            process.exitCode = 3;
            globalThis.result = `${before} ${process.exitCode}`;
        "#,
    )
    .await;

    assert_eq!(result, "0 3");
    assert_eq!(kvik_process::exit_code(&runtime)(), 3);
}

#[tokio::test(flavor = "local")]
async fn an_exit_code_that_is_no_integer_throws_the_errors_of_deno() {
    let runtime = runtime("kvik-process-exit-code-checks").await;

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit-code-checks",
        r#"
            import process from "kvik:process";
            const set = (value) => {
              try {
                process.exitCode = value;
                return "set";
              } catch (error) {
                return `${error.name}: ${error.message}`;
              }
            };
            globalThis.result = [set("1"), set(1.5), process.exitCode].join("\n");
        "#,
    )
    .await;

    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "TypeError: Exit code must be a number, got: 1 (string)",
            "RangeError: Exit code must be an integer from -2147483648 to 2147483647, got: 1.5",
            "0",
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn exit_gives_its_code_or_the_exit_code_to_the_host_and_stops_the_script() {
    let runtime = runtime("kvik-process-exit").await;
    let codes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&codes);
    kvik_process::set_exit_function(&runtime, move |code| seen.borrow_mut().push(code));

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit",
        r#"
            import process, { exit } from "kvik:process";
            const call = (code) => {
              try {
                exit(code);
                return "returned";
              } catch (error) {
                return error.message;
              }
            };
            const first = call(4);
            process.exitCode = 7;
            globalThis.result = [first, call(), process.exitCode].join("\n");
        "#,
    )
    .await;

    assert_eq!(*codes.borrow(), [4, 7]);
    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "The host did not end the process",
            "The host did not end the process",
            "7"
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn exit_and_exit_code_share_one_check_that_reaches_neither_the_host_nor_the_code() {
    let runtime = runtime("kvik-process-exit-checks").await;
    let codes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&codes);
    kvik_process::set_exit_function(&runtime, move |code| seen.borrow_mut().push(code));

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-exit-checks",
        r#"
            import process, { exit } from "kvik:process";
            const lines = [];
            const values = [NaN, 1.5, Infinity, 2 ** 31, -(2 ** 31) - 1, "1", null];
            for (const value of values) {
              for (const [name, call] of [["exit", () => exit(value)], ["exitCode", () => { process.exitCode = value; }]]) {
                try {
                  call();
                  lines.push(`${name}(${String(value)}) returned`);
                } catch (error) {
                  lines.push(`${name}(${String(value)}) ${error.name}`);
                }
              }
            }
            lines.push(process.exitCode);
            for (const value of [2 ** 31 - 1, -(2 ** 31)]) {
              process.exitCode = value;
              lines.push(process.exitCode);
            }
            try { exit(2 ** 31 - 1); } catch {}
            globalThis.result = lines.join("\n");
        "#,
    )
    .await;

    let mut expected = Vec::new();
    for (value, class) in [
        ("NaN", "RangeError"),
        ("1.5", "RangeError"),
        ("Infinity", "RangeError"),
        ("2147483648", "RangeError"),
        ("-2147483649", "RangeError"),
        ("1", "TypeError"),
        ("null", "TypeError"),
    ] {
        expected.push(format!("exit({value}) {class}"));
        expected.push(format!("exitCode({value}) {class}"));
    }
    expected.extend(["0", "2147483647", "-2147483648"].map(str::to_owned));
    assert_eq!(result.lines().map(str::to_owned).collect::<Vec<_>>(), expected);
    assert_eq!(*codes.borrow(), [i32::MAX]);
}

#[tokio::test(flavor = "local")]
async fn a_fault_reaches_the_host_as_it_is_when_the_process_module_cannot_load() {
    let runtime = kvik_core::testing::runtime("kvik-process-fault-fallback");
    kvik_process::set_main(&runtime, "/main.ts");
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();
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
