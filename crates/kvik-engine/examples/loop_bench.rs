//! Times the hot paths of the event loop, the cases of `benchmarks/engine/jobs.js` and the posts of a thread:
//! `cargo run --release -p kvik-engine --example loop_bench`.

#![expect(
    clippy::unwrap_used,
    reason = "a benchmark that fails has nothing to report, so it stops"
)]

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use kvik_engine::{Ctx, Engine, Function, IntoJs, Loader, Result, Source, Turn};

const STACK: usize = 1 << 20;

/// The posts of the last case.
const POSTS: usize = 100_000;

/// The cases of `benchmarks/engine/jobs.js`, with `now`, `print`, and `setTimeout` from the host.
const JOBS: &str = r"let start = now();
for (let i = 0; i < 1_000_000; i++) await null;
print(`jobs/await x1M ${(now() - start).toFixed(1)}`);

start = now();
let chain = Promise.resolve(0);
for (let i = 0; i < 300_000; i++) chain = chain.then((n) => n + 1);
await chain;
print(`jobs/then-chain x300k ${(now() - start).toFixed(1)}`);

start = now();
await Promise.all(Array.from({ length: 10_000 }, () => new Promise((resolve) => setTimeout(resolve, 0))));
print(`jobs/timers-at-once x10k ${(now() - start).toFixed(1)}`);";

/// A loader of the one module of the benchmark.
struct Main;

impl Loader for Main {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, _ctx: Ctx<'js>, _name: &str) -> Result<Source<'js>> {
        Ok(Source::text(JOBS))
    }
}

/// The wake of the host: a flag under a lock, which a post sets.
#[derive(Default)]
struct Wake {
    woken: Mutex<bool>,
    condvar: Condvar,
}

impl Wake {
    fn fire(&self) {
        *self.woken.lock().unwrap() = true;
        self.condvar.notify_all();
    }

    fn wait(&self, deadline: Option<Instant>) {
        let mut woken = self.woken.lock().unwrap();
        while !*woken {
            let left = deadline.map_or(Duration::from_secs(10), |at| {
                at.saturating_duration_since(Instant::now())
            });
            if left.is_zero() {
                break;
            }
            woken = self.condvar.wait_timeout(woken, left).unwrap().0;
        }
        *woken = false;
    }
}

/// Turn the loop until nothing keeps it alive.
fn drive(engine: &Engine, wake: &Wake) {
    loop {
        match engine.turn() {
            Turn::Done => return,
            Turn::Ready => {}
            Turn::Wait(deadline) => wake.wait(deadline),
        }
    }
}

fn main() {
    let engine = Engine::new(STACK).unwrap();
    let wake = Arc::new(Wake::default());
    let waker = Arc::clone(&wake);
    engine.set_waker(move || waker.fire());
    engine.set_uncaught(|_ctx, _error| std::process::abort());
    engine.set_loader(Main);

    let ctx = engine.ctx();
    let origin = Instant::now();
    let globals = ctx.globals();
    let now = Function::new(ctx, "now", 0, move |ctx, _args| {
        (origin.elapsed().as_secs_f64() * 1000.0).into_js(ctx)
    })
    .unwrap();
    globals.set("now", now).unwrap();
    let print = Function::new(ctx, "print", 1, |ctx, args| {
        writeln!(std::io::stdout().lock(), "{}", args.get::<String>(0)?).unwrap();
        Ok(ctx.undefined())
    })
    .unwrap();
    globals.set("print", print).unwrap();
    let set_timeout = Function::new(ctx, "setTimeout", 2, |ctx, args| {
        let callback: Function<'_> = args.get(0)?;
        ctx.set_timer(&callback, Duration::from_millis(1), false)
            .get()
            .into_js(ctx)
    })
    .unwrap();
    globals.set("setTimeout", set_timeout).unwrap();

    ctx.run_main("/jobs.js");
    drive(&engine, &wake);

    let counter = Arc::new(AtomicUsize::new(0));
    let hold = engine.hold();
    let poster = engine.poster();
    let started = Instant::now();
    let sender = {
        let counter = Arc::clone(&counter);
        std::thread::spawn(move || {
            let mut hold = Some(hold);
            for index in 0..POSTS {
                let counter = Arc::clone(&counter);
                let release = (index + 1 == POSTS).then(|| hold.take()).flatten();
                poster.post(move |_ctx| {
                    counter.fetch_add(1, Ordering::Relaxed);
                    drop(release);
                    Ok(())
                });
            }
        })
    };
    drive(&engine, &wake);
    sender.join().unwrap();
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(counter.load(Ordering::Relaxed), POSTS);
    writeln!(std::io::stdout().lock(), "posts/thread x100k {elapsed:.1}").unwrap();
}
