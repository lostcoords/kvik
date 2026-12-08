//! A close of the operations of a resource rejects the one in flight and each later one with `ECANCELED`, as libuv
//! cancels a request.
#![cfg(feature = "testing")]

use std::rc::Rc;
use std::time::Duration;

use kvik_core::engine::{Ctx, Function, Object, Thrown};
use kvik_core::native::{Operations, state};
use kvik_core::{BakedModules, Extension};

/// Add `wait()`, an operation that never ends, and `close()`, which closes the operations.
fn natives<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "wait",
        Function::new(ctx, "wait", 0, |ctx, _args| {
            let operations: Rc<Operations> = state(ctx)?;
            operations.result(ctx, std::future::pending::<Result<(), String>>())
        })?,
    )?;
    object.set(
        "close",
        Function::new(ctx, "close", 0, |ctx, _args| {
            let operations: Rc<Operations> = state(ctx)?;
            operations.close();
            Ok(ctx.undefined())
        })?,
    )
}

#[tokio::test(flavor = "local")]
async fn a_close_interrupts_the_operation_in_flight_and_each_later_one() {
    let runtime = kvik_core::testing::runtime("operations-close");
    runtime.set_app_data(Rc::new(Operations::default()));
    runtime
        .install(&Extension {
            modules: BakedModules::default(),
            native: "test:operations",
            groups: &[natives],
            globals: None,
        })
        .await
        .unwrap();

    let source = r#"
        import { close, wait } from "test:operations";
        const show = (error) => `${error.name} ${error.code} ${error.errno} ${error.message}`;
        const inFlight = wait().then(() => "settled", show);
        await new Promise((resolve) => setTimeout(resolve, 0));
        close();
        const later = wait().then(() => "settled", show);
        globalThis.result = [await inFlight, await later].join("\n");
    "#;
    let run = kvik_core::testing::run_module(&runtime, "operations-close", source);
    let result = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("a close settles the operations");

    let canceled = format!(
        "Error ECANCELED {} operation canceled",
        -rustix::io::Errno::CANCELED.raw_os_error()
    );
    assert_eq!(result, format!("{canceled}\n{canceled}"));
}
