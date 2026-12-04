//! The end of the event loop: a runtime is idle when no job, no timer, and no other spawned future is left.
#![cfg(feature = "testing")]
#![expect(clippy::unwrap_used, clippy::expect_used, reason = "a test fails by panicking")]

use std::time::Duration;

use kvik_core::Runtime;
use kvik_core::error::caught;
use rquickjs::Ctx;

/// The longest wait of a test. An idle wait that does not end fails the test, not the run.
const LIMIT: Duration = Duration::from_secs(5);

/// A runtime of the test `name` and the path of its module `main.js` with `source`.
async fn runtime_with_main(name: &str, source: &str) -> (Runtime, String) {
    let runtime = kvik_core::testing::runtime(name).await;
    let main = kvik_core::testing::folder(&format!("{name}-files")).join("main.js");
    std::fs::write(&main, source).unwrap();
    (runtime, main.to_str().unwrap().to_owned())
}

async fn global(runtime: &Runtime, name: &'static str) -> String {
    runtime
        .with(async move |ctx: Ctx<'_>| caught(&ctx, ctx.eval::<String, _>(format!("String(globalThis.{name})"))))
        .await
        .unwrap()
}

async fn wait_for_idle(runtime: &Runtime) {
    tokio::time::timeout(LIMIT, runtime.wait_for_idle())
        .await
        .expect("the runtime did not become idle")
        .unwrap();
}

#[tokio::test(flavor = "local")]
async fn a_waiting_timer_keeps_the_runtime_busy_until_it_fires() {
    let (runtime, main) = runtime_with_main(
        "idle-timer",
        "globalThis.fired = false; setTimeout(() => { globalThis.fired = true; }, 30);",
    )
    .await;
    runtime.import(&main).await.unwrap();

    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "fired").await, "true");
}

#[tokio::test(flavor = "local")]
async fn a_cleared_interval_lets_the_runtime_become_idle() {
    let (runtime, main) = runtime_with_main(
        "idle-interval",
        "globalThis.ticks = 0;
         const id = setInterval(() => { globalThis.ticks += 1; if (globalThis.ticks === 3) clearInterval(id); }, 5);",
    )
    .await;
    runtime.import(&main).await.unwrap();

    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "ticks").await, "3");
}

#[tokio::test(flavor = "local")]
async fn a_timer_after_an_idle_runtime_fires() {
    let (runtime, main) = runtime_with_main("idle-restart", "globalThis.fired = false;").await;
    runtime.import(&main).await.unwrap();
    wait_for_idle(&runtime).await;

    runtime
        .with(async |ctx: Ctx<'_>| {
            caught(
                &ctx,
                ctx.eval::<(), _>("setTimeout(() => { globalThis.fired = true; }, 10);"),
            )
        })
        .await
        .unwrap();
    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "fired").await, "true");
}

#[tokio::test(flavor = "local")]
async fn a_top_level_await_that_never_settles_leaves_the_runtime_idle() {
    let (runtime, main) = runtime_with_main("idle-never", "await new Promise(() => {});").await;

    tokio::select! {
        biased;
        imported = runtime.import(&main) => panic!("the import settled: {imported:?}"),
        () = wait_for_idle(&runtime) => {}
    }
}

#[tokio::test(flavor = "local")]
async fn an_import_waits_for_its_top_level_await() {
    let (runtime, main) = runtime_with_main(
        "idle-await",
        "await new Promise((resolve) => setTimeout(resolve, 20)); globalThis.done = true;",
    )
    .await;

    runtime.import(&main).await.unwrap();

    assert_eq!(global(&runtime, "done").await, "true");
}

#[tokio::test(flavor = "local")]
async fn an_import_gives_the_throw_of_its_top_level_await() {
    let (runtime, main) = runtime_with_main("idle-throw", "await null; throw new RangeError('late failure');").await;

    let text = runtime.import(&main).await.unwrap_err().to_string();

    assert!(text.contains("RangeError: late failure"), "{text}");
}
