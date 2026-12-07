//! A burst of blocking work runs on at most 4 threads at once, as the pool of libuv, and each promise settles.
#![cfg(feature = "testing")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use kvik_core::engine::{Ctx, Function, Object, Promise, Thrown};
use kvik_core::native::spawn_blocking;
use kvik_core::{BakedModules, Extension};

/// How many jobs run now, the most that ran at once, and how many ended.
static RUNNING: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
static ENDED: AtomicUsize = AtomicUsize::new(0);

/// Add `job()`, blocking work that waits until 4 jobs run at once, or for 1 s.
fn natives<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "job",
        Function::new(ctx, "job", 0, |ctx, _args| {
            let work = || {
                let running = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
                MOST.fetch_max(running, Ordering::SeqCst);
                let started = Instant::now();
                while RUNNING.load(Ordering::SeqCst) < 4 && started.elapsed() < Duration::from_secs(1) {
                    std::thread::yield_now();
                }
                RUNNING.fetch_sub(1, Ordering::SeqCst);
                ENDED.fetch_add(1, Ordering::SeqCst);
            };
            spawn_blocking(ctx, work, |ctx, ()| Ok(ctx.undefined())).map(Promise::into_value)
        })?,
    )
}

#[tokio::test(flavor = "local")]
async fn a_burst_of_blocking_work_runs_on_four_threads_at_most() {
    let runtime = kvik_core::testing::runtime("workers-burst");
    runtime
        .install(&Extension {
            modules: BakedModules::default(),
            native: "test:workers",
            groups: &[natives],
            globals: None,
        })
        .await
        .unwrap();

    let source = r#"
        import { job } from "test:workers";
        await Promise.all(Array.from({ length: 64 }, job));
        globalThis.result = "settled";
    "#;
    let run = kvik_core::testing::run_module(&runtime, "workers-burst", source);
    let result = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("each job settles");

    assert_eq!(result, "settled");
    assert_eq!(ENDED.load(Ordering::SeqCst), 64);
    assert_eq!(
        MOST.load(Ordering::SeqCst),
        4,
        "the jobs run on 4 threads at once, and on no more"
    );
}
