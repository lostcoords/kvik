//! The fault hook: a module such as `node:process` sees each fault first, and the fault function of the host gets only
//! what the hook did not handle, once, or the error that the hook threw in its place.
#![cfg(feature = "testing")]
#![expect(clippy::unwrap_used, clippy::expect_used, reason = "a test fails by panicking")]

use std::cell::RefCell;
use std::rc::Rc;

use kvik_core::Runtime;
use kvik_core::engine::{Function, Persistent};
use kvik_core::error::{FaultHook, caught};

/// A runtime whose fault hook writes each fault into `globalThis.seen`, handles an error with the message `handled`,
/// and reports `replaced` in place of an error with the message `replace`; and the faults that reach the host.
fn hooked(name: &str) -> (Runtime, Rc<RefCell<Vec<String>>>) {
    let runtime = kvik_core::testing::runtime(name);
    let faults = Rc::new(RefCell::new(Vec::new()));
    let reached = Rc::clone(&faults);
    runtime.set_fault_function(move |fault| reached.borrow_mut().push(fault.message));
    runtime
        .with(|ctx| {
            let hook = ctx.eval(
                r#"globalThis.seen = [];
                   (error, origin, promise) => {
                     seen.push(`${origin} ${error.message} ${promise instanceof Promise}`);
                     if (error.message === "handled") return;
                     throw error.message === "replace" ? new Error("replaced") : error;
                   }"#,
                "hook.js",
            );
            let hook = caught(ctx, hook)?;
            let hook = Function::from_value(hook).expect("the hook is a function");
            ctx.set_userdata(FaultHook(Persistent::save(&hook)));
            Ok(())
        })
        .unwrap();
    (runtime, faults)
}

/// The faults that the hook saw, joined with commas.
fn seen(runtime: &Runtime) -> String {
    runtime
        .with(|ctx| {
            let value = caught(ctx, ctx.eval("seen.join()", "seen.js"))?;
            caught(ctx, kvik_core::engine::FromJs::from_js(&value))
        })
        .unwrap()
}

/// Write `source` as the main module of the test folder `name`, and give its path.
fn main_file(name: &str, source: &str) -> String {
    let path = kvik_core::testing::folder(name).join("main.js");
    std::fs::write(&path, source).unwrap();
    path.to_str().unwrap().to_owned()
}

#[tokio::test(flavor = "local")]
async fn the_hook_sees_each_fault_and_the_host_gets_what_it_did_not_handle() {
    let (runtime, faults) = hooked("faults-hook");
    let main = main_file(
        "faults-hook-files",
        r#"setTimeout(() => { throw new Error("handled"); }, 0);
           Promise.reject(new Error("rejected"));
           setTimeout(() => reportError(new Error("replace")), 5);"#,
    );

    runtime.import_main(&main).await.unwrap();
    runtime.wait_for_idle().await;

    assert_eq!(
        seen(&runtime).split(',').collect::<Vec<_>>(),
        [
            "unhandledRejection rejected true",
            "uncaughtException handled false",
            "uncaughtException replace false"
        ]
    );
    assert_eq!(*faults.borrow(), ["rejected", "replaced"]);
}

#[tokio::test(flavor = "local")]
async fn a_failed_main_module_goes_to_the_hook_and_then_to_the_caller_alone() {
    let (runtime, faults) = hooked("faults-main");
    let handled = main_file("faults-main-handled", r#"throw new Error("handled");"#);
    let failed = main_file("faults-main-failed", r#"await null; throw new Error("failed");"#);

    runtime.import_main(&handled).await.unwrap();
    let error = runtime.import_main(&failed).await.unwrap_err();

    assert!(error.to_string().contains("failed"), "{error}");
    assert_eq!(
        seen(&runtime),
        "unhandledRejection handled false,unhandledRejection failed false"
    );
    assert!(faults.borrow().is_empty(), "{:?}", faults.borrow());
}
