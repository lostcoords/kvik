//! The end of the event loop: a runtime is idle when no job, no timer, and no other spawned future is left.
#![cfg(feature = "testing")]
#![expect(clippy::unwrap_used, clippy::expect_used, reason = "a test fails by panicking")]

use std::time::Duration;

use kvik_core::Runtime;
use kvik_core::error::caught;

/// The longest wait of a test. An idle wait that does not end fails the test, not the run.
const LIMIT: Duration = Duration::from_secs(5);

/// A runtime of the test `name` and the path of its module `main.js` with `source`.
fn runtime_with_main(name: &str, source: &str) -> (Runtime, String) {
    let runtime = kvik_core::testing::runtime(name);
    let main = kvik_core::testing::folder(&format!("{name}-files")).join("main.js");
    std::fs::write(&main, source).unwrap();
    (runtime, main.to_str().unwrap().to_owned())
}

fn global(runtime: &Runtime, name: &'static str) -> String {
    runtime
        .with(|ctx| {
            let value = caught(ctx, ctx.eval(&format!("String(globalThis.{name})"), "test.js"))?;
            caught(ctx, kvik_core::engine::FromJs::from_js(&value))
        })
        .unwrap()
}

async fn wait_for_idle(runtime: &Runtime) {
    tokio::time::timeout(LIMIT, runtime.wait_for_idle())
        .await
        .expect("the runtime did not become idle");
}

#[tokio::test(flavor = "local")]
async fn a_waiting_timer_keeps_the_runtime_busy_until_it_fires() {
    let (runtime, main) = runtime_with_main(
        "idle-timer",
        "globalThis.fired = false; setTimeout(() => { globalThis.fired = true; }, 30);",
    );
    runtime.import(&main).await.unwrap();

    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "fired"), "true");
}

#[tokio::test(flavor = "local")]
async fn a_cleared_interval_lets_the_runtime_become_idle() {
    let (runtime, main) = runtime_with_main(
        "idle-interval",
        "globalThis.ticks = 0;
         const id = setInterval(() => { globalThis.ticks += 1; if (globalThis.ticks === 3) clearInterval(id); }, 5);",
    );
    runtime.import(&main).await.unwrap();

    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "ticks"), "3");
}

#[tokio::test(flavor = "local")]
async fn a_timer_after_an_idle_runtime_fires() {
    let (runtime, main) = runtime_with_main("idle-restart", "globalThis.fired = false;");
    runtime.import(&main).await.unwrap();
    wait_for_idle(&runtime).await;

    runtime
        .with(|ctx| {
            caught(
                ctx,
                ctx.eval("setTimeout(() => { globalThis.fired = true; }, 10);", "test.js"),
            )
            .map(drop)
        })
        .unwrap();
    wait_for_idle(&runtime).await;

    assert_eq!(global(&runtime, "fired"), "true");
}

#[tokio::test(flavor = "local")]
async fn an_import_whose_top_level_await_never_settles_ends_unsettled() {
    let (runtime, main) = runtime_with_main("idle-never", "await new Promise(() => {});");

    let imported = tokio::time::timeout(LIMIT, runtime.import(&main)).await;

    assert!(matches!(imported, Ok(Err(kvik_core::Error::Unsettled))), "{imported:?}");
}

#[tokio::test(flavor = "local")]
async fn an_import_waits_for_its_top_level_await() {
    let (runtime, main) = runtime_with_main(
        "idle-await",
        "await new Promise((resolve) => setTimeout(resolve, 20)); globalThis.done = true;",
    );

    runtime.import(&main).await.unwrap();

    assert_eq!(global(&runtime, "done"), "true");
}

#[tokio::test(flavor = "local")]
async fn an_import_gives_the_throw_of_its_top_level_await() {
    let (runtime, main) = runtime_with_main("idle-throw", "await null; throw new RangeError('late failure');");

    let text = runtime.import(&main).await.unwrap_err().to_string();

    assert!(text.contains("RangeError: late failure"), "{text}");
}

#[tokio::test(flavor = "local")]
async fn a_dropped_runtime_frees_its_engine_at_once() {
    let first = kvik_core::testing::runtime("idle-drop-first");
    first
        .with(|ctx| caught(ctx, ctx.eval("setInterval(() => {}, 1000)", "test.js")).map(drop))
        .unwrap();
    drop(first);

    let second = kvik_core::testing::runtime("idle-drop-second");
    let main = kvik_core::testing::folder("idle-drop-files").join("main.js");
    std::fs::write(&main, "globalThis.done = true;").unwrap();
    second.import(main.to_str().unwrap()).await.unwrap();
    assert_eq!(global(&second, "done"), "true");
}

#[tokio::test(flavor = "local", start_paused = true)]
async fn under_a_paused_clock_a_timer_fires_without_a_wait_of_wall_time() {
    let (runtime, main) = runtime_with_main(
        "idle-paused",
        "globalThis.fired = false; setTimeout(() => { globalThis.fired = true; }, 6000);",
    );
    runtime.import(&main).await.unwrap();
    let started = std::time::Instant::now();

    runtime.wait_for_idle().await;

    assert_eq!(global(&runtime, "fired"), "true");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the timer waited {:?} of wall time",
        started.elapsed()
    );
}
