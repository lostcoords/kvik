//! The event loop of the engine, against the order that Node 26 gives. A `process.nextTick`, `setTimeout`, and
//! `setImmediate` shim in JavaScript runs on the API of the loop, and the host of the test turns the loop and waits as
//! a host does. A debug build of QuickJS asserts at the drop of the engine that no object is left, so each test here
//! also fails on a leak or a double free.

#![expect(clippy::unwrap_used, reason = "a test and its helpers fail by panicking")]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use kvik_engine::{
    Args, Code, Ctx, Engine, Function, IntoJs, Loader, Object, Persistent, Result, Source, Str, Turn, Type, Value,
};

const STACK: usize = 1 << 20;

/// How long a test waits for the loop before it calls it hung.
const LIMIT: Duration = Duration::from_secs(10);

/// How long the fake file read takes.
const IO: Duration = Duration::from_millis(30);

/// The shim: `process.nextTick`, the timers, and the immediates of Node, on the natives of the test.
const SHIM: &str = r"(function (native) {
  const ticks = [];
  class Timeout {
    constructor(id) { this.id = id; }
    ref() { native.timerRef(this.id, true); return this; }
    unref() { native.timerRef(this.id, false); return this; }
    refresh() { native.timerRefresh(this.id); return this; }
  }
  const delay = (ms) => Math.max(1, ms | 0);
  Object.assign(globalThis, {
    process: { nextTick(fn, ...args) { ticks.push([fn, args]); native.requestTicks(); } },
    setTimeout: (fn, ms = 1, ...args) => new Timeout(native.setTimer(() => fn(...args), delay(ms), false)),
    setInterval: (fn, ms = 1, ...args) => new Timeout(native.setTimer(() => fn(...args), delay(ms), true)),
    clearTimeout: (timer) => { if (timer) native.clearTimer(timer.id); },
    clearInterval: (timer) => { if (timer) native.clearTimer(timer.id); },
    setImmediate: (fn, ...args) => ({ id: native.setImmediate(() => fn(...args)) }),
    clearImmediate: (immediate) => { if (immediate) native.clearImmediate(immediate.id); },
    queueMicrotask: native.queueMicrotask,
    readFile: native.readFile,
    callNow: native.callNow,
    emit: native.emit,
  });
  native.setTickHook(() => {
    try {
      for (let tock; (tock = ticks.shift()); ) tock[0](...tock[1]);
    } finally {
      if (ticks.length) native.requestTicks();
    }
  });
})";

/// The script that `/tmp/nt/t.mjs` and `t.cjs` ran on Node 26, with `readFile` for `fs.readFile`.
const ORDER: &str = r#"const log = (s) => emit(s);
process.nextTick(() => log("tick"));
Promise.resolve().then(() => { log("promise"); process.nextTick(() => log("tick-from-promise")); Promise.resolve().then(() => log("promise2")); });
setTimeout(() => {
  log("\ntimeout");
  Promise.resolve().then(() => log("promise"));
  process.nextTick(() => log("tick"));
}, 0);
readFile(() => {
  log("\nio");
  setTimeout(() => log("timeout"), 0);
  setImmediate(() => log("immediate"));
  Promise.resolve().then(() => log("promise"));
  process.nextTick(() => log("tick"));
});"#;

/// The standard output of `t.mjs` on Node 26.
const NODE_ESM: &str =
    "promise promise2 tick tick-from-promise \ntimeout tick promise \nio tick promise immediate timeout ";

/// The standard output of `t.cjs` on Node 26.
const NODE_CJS: &str =
    "tick promise promise2 tick-from-promise \ntimeout tick promise \nio tick promise immediate timeout ";

/// The waker of the host: a flag that a post sets, and a count of its calls.
#[derive(Default)]
struct Wake {
    woken: Mutex<bool>,
    condvar: Condvar,
    calls: AtomicUsize,
}

impl Wake {
    fn fire(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.woken.lock().unwrap() = true;
        self.condvar.notify_all();
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// Sleep until `deadline`, or until the waker fired; without a deadline, only the waker ends the wait.
    fn wait(&self, deadline: Option<Instant>) {
        let started = Instant::now();
        let mut woken = self.woken.lock().unwrap();
        while !*woken {
            let left = match deadline {
                Some(deadline) => deadline.saturating_duration_since(Instant::now()),
                None => LIMIT.saturating_sub(started.elapsed()),
            };
            if left.is_zero() {
                assert!(deadline.is_some(), "the loop waits for a wake that never came");
                break;
            }
            woken = self.condvar.wait_timeout(woken, left).unwrap().0;
        }
        *woken = false;
    }
}

/// Add the native `name` to `natives`, which gives `undefined`.
fn native<'js, F>(ctx: Ctx<'js>, natives: &Object<'js>, name: &str, length: u16, f: F)
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<()> + 'static,
{
    let function = Function::new(ctx, name, length, move |ctx, args| {
        f(ctx, args).map(|()| ctx.undefined())
    });
    natives.set(name, function.unwrap()).unwrap();
}

/// Add the native `name` to `natives`, which gives the number `f` returns.
fn native_id<'js, F, I>(ctx: Ctx<'js>, natives: &Object<'js>, name: &str, length: u16, f: F)
where
    F: for<'a, 'v> Fn(Ctx<'v>, &Args<'a, 'v>) -> Result<I> + 'static,
    I: for<'v> IntoJs<'v>,
{
    let function = Function::new(ctx, name, length, move |ctx, args| f(ctx, args)?.into_js(ctx));
    natives.set(name, function.unwrap()).unwrap();
}

/// What an exception or a rejection says: its `message`, or the value itself when it is a string.
fn describe(value: &Value<'_>) -> String {
    Object::from_value(value.clone())
        .and_then(|object| object.get::<String>("message").ok())
        .or_else(|| {
            let is_string = value.type_of() == Type::String;
            is_string.then(|| Str::of(value).unwrap().to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "?".to_owned())
}

/// An engine with the shim, and a host that turns its loop.
struct Rig {
    engine: Engine,
    wake: Arc<Wake>,
    /// What the scripts emitted, and what the hooks reported, in order.
    events: Rc<RefCell<Vec<String>>>,
    /// The uncaught hook stops the loop.
    stop_on_uncaught: Rc<Cell<bool>>,
}

impl Rig {
    fn new() -> Self {
        let engine = Engine::new(STACK).unwrap();
        let wake = Arc::new(Wake::default());
        let events = Rc::new(RefCell::new(Vec::new()));
        let stop_on_uncaught = Rc::new(Cell::new(false));
        let waker = Arc::clone(&wake);
        engine.set_waker(move || waker.fire());
        let seen = Rc::clone(&events);
        let stop = Rc::clone(&stop_on_uncaught);
        engine.set_uncaught(move |ctx, error| {
            seen.borrow_mut().push(format!("uncaught:{}", describe(&error)));
            if stop.get() {
                ctx.stop_loop();
            }
        });
        let seen = Rc::clone(&events);
        engine.set_unhandled(move |_ctx, _promise, reason| {
            seen.borrow_mut().push(format!("unhandled:{}", describe(reason)));
            Ok(())
        });

        let ctx = engine.ctx();
        let natives = Object::new(ctx).unwrap();
        let seen = Rc::clone(&events);
        native(ctx, &natives, "emit", 1, move |_ctx, args| {
            seen.borrow_mut().push(args.get::<String>(0)?);
            Ok(())
        });
        native(ctx, &natives, "requestTicks", 0, |ctx, _args| {
            ctx.request_ticks();
            Ok(())
        });
        native(ctx, &natives, "setTickHook", 1, |ctx, args| {
            ctx.set_tick_hook(&args.get(0)?);
            Ok(())
        });
        native_id(ctx, &natives, "setTimer", 3, |ctx, args| {
            let delay = Duration::from_millis(u64::from(args.get::<u32>(1)?));
            let callback = args.get(0)?;
            Ok(if args.get(2)? {
                ctx.start_interval(&callback, delay)
            } else {
                ctx.start_timer(&callback, delay)
            })
        });
        native(ctx, &natives, "clearTimer", 1, |ctx, args| {
            ctx.clear_timer(args.get(0)?);
            Ok(())
        });
        native(ctx, &natives, "timerRef", 2, |ctx, args| {
            if args.get(1)? {
                ctx.reference_timer(args.get(0)?);
            } else {
                ctx.unreference_timer(args.get(0)?);
            }
            Ok(())
        });
        native(ctx, &natives, "timerRefresh", 1, |ctx, args| {
            ctx.refresh_timer(args.get(0)?);
            Ok(())
        });
        native_id(ctx, &natives, "setImmediate", 1, |ctx, args| {
            Ok(ctx.set_immediate(&args.get(0)?))
        });
        native(ctx, &natives, "clearImmediate", 1, |ctx, args| {
            ctx.clear_immediate(args.get(0)?);
            Ok(())
        });
        native(ctx, &natives, "queueMicrotask", 1, |ctx, args| {
            ctx.enqueue_job(&args.get(0)?)
        });
        native(ctx, &natives, "readFile", 1, |ctx, args| {
            let callback: Persistent<Function<'static>> = Persistent::save(&args.get::<Function<'_>>(0)?);
            let completion = ctx.completion(move |ctx, ()| callback.restore(ctx).call(&[]).map(drop));
            thread::spawn(move || {
                thread::sleep(IO);
                completion.complete(());
            });
            Ok(())
        });
        native(ctx, &natives, "callNow", 1, |ctx, args| {
            let function: Function<'_> = args.get(0)?;
            ctx.macrotask(|| function.call(&[]).map(drop));
            Ok(())
        });
        let install: Function<'_> = Function::from_value(ctx.eval(SHIM, "shim.js").unwrap()).unwrap();
        install.call(&[natives.into_value()]).unwrap();
        drop(install);

        Self {
            engine,
            wake,
            events,
            stop_on_uncaught,
        }
    }

    fn events(&self) -> Vec<String> {
        self.events.borrow().clone()
    }

    /// The events joined as the output of a script that writes each with a space after it.
    fn output(&self) -> String {
        self.events()
            .iter()
            .fold(String::new(), |output, event| output + event + " ")
    }

    /// Run `source` as a script, which is the main of a CJS module: a macrotask.
    fn run_script(&self, source: &str) {
        let ctx = self.engine.ctx();
        ctx.macrotask(|| ctx.eval(source, "main.cjs").map(drop));
    }

    /// Run `source` as the main ES module.
    fn run_module(&self, source: &str) {
        self.engine
            .set_loader(Files(HashMap::from([("/main.mjs".to_owned(), source.to_owned())])));
        self.engine.ctx().run_main("/main.mjs");
    }

    /// Turn the loop until nothing keeps it alive.
    fn drive(&self) {
        let started = Instant::now();
        loop {
            assert!(started.elapsed() < LIMIT, "the loop did not end");
            match self.engine.turn() {
                Turn::Done => return,
                Turn::Ready => {}
                Turn::Wait(deadline) => self.wake.wait(deadline),
            }
        }
    }
}

/// A loader with the files of a test, whose names resolve as they are.
struct Files(HashMap<String, String>);

impl Loader for Files {
    fn resolve(&self, ctx: Ctx<'_>, base: &str, name: &str) -> Result<String> {
        if self.0.contains_key(name) {
            Ok(name.to_owned())
        } else {
            Err(ctx.throw_error(&format!("Cannot find module '{name}' imported from {base}")))
        }
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str) -> Result<Source<'js>> {
        Code::text(ctx, self.0[name].clone(), name).map(Source::from)
    }
}

#[test]
fn an_es_module_runs_in_the_order_of_node() {
    let rig = Rig::new();
    rig.run_module(ORDER);
    rig.drive();
    assert_eq!(rig.output(), NODE_ESM);
}

#[test]
fn a_script_that_runs_as_a_macrotask_runs_in_the_order_of_node() {
    let rig = Rig::new();
    rig.run_script(ORDER);
    rig.drive();
    assert_eq!(rig.output(), NODE_CJS);
}

#[test]
fn ticks_from_promises_and_promises_from_ticks_nest_as_in_node() {
    let rig = Rig::new();
    rig.run_script(
        r#"process.nextTick(() => {
             emit("t1");
             Promise.resolve().then(() => { emit("p1"); process.nextTick(() => emit("t3")); Promise.resolve().then(() => emit("p2")); });
             process.nextTick(() => emit("t2"));
           });
           Promise.resolve().then(() => emit("p0"));
           queueMicrotask(() => emit("m0"));"#,
    );
    rig.drive();
    assert_eq!(rig.events(), ["t1", "t2", "p0", "m0", "p1", "p2", "t3"]);
}

#[test]
fn a_timer_that_an_earlier_timer_of_the_same_phase_clears_or_refreshes_does_not_run_then() {
    let rig = Rig::new();
    rig.run_script(
        r#"setTimeout(() => emit("late"), 25);
           setTimeout(() => emit("first"), 5);
           setTimeout(() => emit("second"), 5);
           clearTimeout(setTimeout(() => emit("cleared"), 5));
           const later = setTimeout(() => emit("later"), 15);
           const refreshed = setTimeout(() => emit("refreshed"), 15);
           setTimeout(() => { clearTimeout(later); refreshed.refresh(); }, 10);"#,
    );
    thread::sleep(Duration::from_millis(40));
    rig.drive();
    assert_eq!(rig.events(), ["first", "second", "late", "refreshed"]);
}

#[test]
fn a_repeating_timer_runs_until_it_is_cleared() {
    let rig = Rig::new();
    let started = Instant::now();
    rig.run_script(
        r#"let count = 0;
           const timer = setInterval(() => {
             emit("tick" + ++count);
             if (count === 3) clearInterval(timer);
           }, 10);"#,
    );
    rig.drive();
    assert_eq!(rig.events(), ["tick1", "tick2", "tick3"]);
    assert!(
        started.elapsed() >= Duration::from_millis(30),
        "each run waits the interval again"
    );
}

#[test]
fn a_refreshed_timer_starts_its_delay_again() {
    let rig = Rig::new();
    rig.run_script(
        r#"const start = Date.now();
           const timer = setTimeout(() => emit(Date.now() - start >= 55 ? "restarted" : "early"), 40);
           setTimeout(() => timer.refresh(), 20);"#,
    );
    rig.drive();
    assert_eq!(rig.events(), ["restarted"]);
}

#[test]
fn an_unreferenced_timer_does_not_keep_the_loop_alive_and_a_referenced_one_does() {
    let alone = Rig::new();
    alone.run_script(r#"setTimeout(() => emit("never"), 5000).unref();"#);
    assert_eq!(
        alone.engine.turn(),
        Turn::Done,
        "the unreferenced timer keeps nothing alive"
    );
    assert_eq!(alone.events(), Vec::<String>::new());

    drop(alone);
    let rig = Rig::new();
    rig.run_script(
        r#"setTimeout(() => emit("short"), 5).unref();
           setTimeout(() => emit("main"), 30);
           setTimeout(() => emit("never"), 300).unref();
           setTimeout(() => emit("again"), 10).unref().ref();"#,
    );
    rig.drive();
    assert_eq!(rig.events(), ["short", "again", "main"]);
}

#[test]
fn an_immediate_that_an_immediate_sets_waits_for_the_next_turn_and_a_cleared_one_never_runs() {
    let rig = Rig::new();
    rig.run_script(
        r#"setImmediate(() => { emit("a"); setImmediate(() => emit("b")); });
           setImmediate(() => emit("c"));
           clearImmediate(setImmediate(() => emit("cleared")));"#,
    );
    assert_eq!(rig.engine.turn(), Turn::Ready, "the immediate of the turn waits");
    assert_eq!(rig.events(), ["a", "c"]);
    assert_eq!(rig.engine.turn(), Turn::Done);
    assert_eq!(rig.events(), ["a", "c", "b"]);
}

#[test]
fn the_phases_of_a_turn_run_timers_then_posts_then_tasks_then_immediates_then_closes() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let emit = |text: &'static str| {
        let events = Rc::clone(&rig.events);
        Function::new(ctx, text, 0, move |ctx, _args| {
            events.borrow_mut().push(text.to_owned());
            Ok(ctx.undefined())
        })
        .unwrap()
    };
    let events = Rc::clone(&rig.events);
    ctx.queue_close(move |_ctx| {
        events.borrow_mut().push("close".to_owned());
        Ok(())
    });
    ctx.set_immediate(&emit("immediate"));
    let events = Rc::clone(&rig.events);
    ctx.queue_task(move |ctx| {
        events.borrow_mut().push("task".to_owned());
        let events = Rc::clone(&events);
        ctx.queue_task(move |_ctx| {
            events.borrow_mut().push("task of a task".to_owned());
            Ok(())
        });
        Ok(())
    });
    assert!(ctx.poster().post(|ctx| ctx.eval("emit('post')", "post.js").map(drop)));
    ctx.start_timer(&emit("timer"), Duration::from_millis(1));
    thread::sleep(Duration::from_millis(10));

    assert_eq!(rig.engine.turn(), Turn::Ready);
    assert_eq!(rig.events(), ["timer", "post", "task", "immediate", "close"]);
    assert_eq!(rig.engine.turn(), Turn::Done);
    assert_eq!(rig.events().last().map(String::as_str), Some("task of a task"));
}

#[test]
fn a_post_from_another_thread_wakes_the_host_and_runs_on_the_engine_thread() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let poster = ctx.poster();
    let hold = ctx.hold();
    let engine_thread = thread::current().id();
    let ran_on = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&ran_on);
    let worker = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        assert!(poster.post(move |ctx| {
            drop(hold);
            *slot.lock().unwrap() = Some(thread::current().id());
            ctx.eval("emit('posted')", "post.js").map(drop)
        }));
    });
    assert_eq!(
        rig.engine.turn(),
        Turn::Wait(None),
        "only the hold keeps the loop alive"
    );
    rig.drive();
    worker.join().unwrap();
    assert_eq!(rig.events(), ["posted"]);
    assert_eq!(*ran_on.lock().unwrap(), Some(engine_thread));
    assert_eq!(
        rig.wake.calls(),
        2,
        "the post woke the host once, and the release of the hold once"
    );
}

#[test]
fn many_posts_wake_the_host_once_and_one_turn_runs_them_all_with_a_checkpoint_after_each() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let poster = ctx.poster();
    let order = Arc::new(Mutex::new(Vec::new()));
    let sender = {
        let order = Arc::clone(&order);
        thread::spawn(move || {
            for index in 0..1000 {
                let order = Arc::clone(&order);
                assert!(poster.post(move |ctx| {
                    order.lock().unwrap().push(format!("task{index}"));
                    let done = Function::new(ctx, "done", 0, move |ctx, _args| {
                        order.lock().unwrap().push(format!("job{index}"));
                        Ok(ctx.undefined())
                    })?;
                    ctx.enqueue_job(&done)
                }));
            }
        })
    };
    sender.join().unwrap();
    assert_eq!(rig.wake.calls(), 1, "only the first post found the queue empty");
    assert_eq!(rig.engine.turn(), Turn::Done);
    let order = order.lock().unwrap();
    assert_eq!(order.len(), 2000);
    assert!(
        order
            .chunks(2)
            .enumerate()
            .all(|(index, pair)| pair == [format!("task{index}"), format!("job{index}")]),
        "each task is followed by its job before the next task"
    );
}

#[test]
fn a_throwing_timer_reaches_the_uncaught_hook_and_the_loop_goes_on_unless_the_host_stops_it() {
    let script = r#"setTimeout(() => { throw new Error("boom"); }, 5);
                    setTimeout(() => emit("second"), 5);
                    setImmediate(() => emit("immediate"));
                    setTimeout(() => emit("later"), 20);"#;

    let going = Rig::new();
    going.run_script(script);
    thread::sleep(Duration::from_millis(30));
    going.drive();
    assert_eq!(
        going.events(),
        ["uncaught:boom", "second", "later", "immediate"][..],
        "without a stop, the loop keeps running its timers, after the throw"
    );

    drop(going);
    let stopped = Rig::new();
    stopped.stop_on_uncaught.set(true);
    stopped.run_script(script);
    thread::sleep(Duration::from_millis(30));
    assert_eq!(stopped.engine.turn(), Turn::Done);
    assert_eq!(
        stopped.events(),
        ["uncaught:boom"],
        "the second timer of the phase did not run"
    );
    thread::sleep(Duration::from_millis(30));
    assert_eq!(stopped.engine.turn(), Turn::Done);
    assert_eq!(stopped.events(), ["uncaught:boom"], "nothing runs after the stop");
}

#[test]
fn stopping_the_loop_ends_the_checkpoint_that_runs() {
    let rig = Rig::new();
    rig.stop_on_uncaught.set(true);
    rig.run_script(
        r#"process.nextTick(() => emit("tick"));
           Promise.resolve().then(() => emit("promise"));
           throw new Error("main");"#,
    );
    assert_eq!(rig.events(), ["uncaught:main"]);
    assert_eq!(rig.engine.turn(), Turn::Done);
}

#[test]
fn an_exception_of_each_kind_of_callback_reaches_the_uncaught_hook() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    assert!(ctx.poster().post(|ctx| Err(ctx.throw_error("post"))));
    ctx.queue_task(|ctx| Err(ctx.throw_error("task")));
    ctx.queue_close(|ctx| Err(ctx.throw_error("close")));
    rig.run_script(
        r#"process.nextTick(() => { throw new Error("tick"); });
           process.nextTick(() => emit("tick2"));
           queueMicrotask(() => { throw new Error("microtask"); });
           setImmediate(() => { throw new Error("immediate"); });
           setTimeout(() => { throw new Error("timer"); }, 1);
           Promise.reject(new Error("rejection")).catch(() => emit("caught"));
           throw new Error("main");"#,
    );
    thread::sleep(Duration::from_millis(5));
    rig.drive();
    let mut events = rig.events();
    events.sort();
    assert_eq!(
        events,
        [
            "caught",
            "tick2",
            "uncaught:close",
            "uncaught:immediate",
            "uncaught:main",
            "uncaught:microtask",
            "uncaught:post",
            "uncaught:task",
            "uncaught:tick",
            "uncaught:timer",
        ]
    );
}

#[test]
fn an_unhandled_rejection_is_reported_after_the_checkpoint_and_one_handled_in_the_tick_is_not() {
    let rig = Rig::new();
    rig.run_script(
        r#"Promise.reject(new Error("a"));
           const b = Promise.reject(new Error("b"));
           Promise.resolve().then(() => { emit("p"); b.catch(() => emit("caught-b")); });
           process.nextTick(() => emit("t"));
           setTimeout(() => {
             emit("|");
             Promise.reject(new Error("c"));
             Promise.resolve().then(() => emit("p-c"));
             process.nextTick(() => emit("t-c"));
           }, 1);"#,
    );
    rig.drive();
    assert_eq!(rig.output(), "t p caught-b unhandled:a | t-c p-c unhandled:c ");
}

#[test]
fn a_handler_that_comes_after_the_report_does_not_report_again() {
    let rig = Rig::new();
    rig.run_script(
        r#"const a = Promise.reject(new Error("a"));
           setTimeout(() => { a.catch(() => emit("caught-a")); }, 5);"#,
    );
    rig.drive();
    assert_eq!(rig.events(), ["unhandled:a", "caught-a"]);
}

#[test]
fn an_unhandled_rejection_report_that_throws_reaches_the_uncaught_hook() {
    let rig = Rig::new();
    rig.engine
        .set_unhandled(|ctx, _promise, _reason| Err(ctx.throw_error("report")));
    rig.run_script(r#"Promise.reject(new Error("a"));"#);
    assert_eq!(rig.events(), ["uncaught:report"]);
}

#[test]
fn a_main_module_that_fails_is_an_uncaught_exception_and_not_an_unhandled_rejection() {
    let thrown = Rig::new();
    thrown.run_module(r#"emit("start"); await null; throw new Error("boom");"#);
    assert_eq!(thrown.events(), ["start", "uncaught:boom"]);

    drop(thrown);
    let broken = Rig::new();
    broken.run_module(r#"import "./missing.js"; emit("never");"#);
    assert_eq!(
        broken.events(),
        ["uncaught:Cannot find module './missing.js' imported from /main.mjs"]
    );
    assert_eq!(broken.engine.turn(), Turn::Done);
}

#[test]
fn a_native_that_calls_back_into_javascript_does_not_run_a_checkpoint_under_the_script() {
    let scenario = r#"globalThis.scenario = () => {
         emit("a");
         callNow(() => {
           process.nextTick(() => emit("tick"));
           Promise.resolve().then(() => emit("promise"));
           emit("b");
         });
         emit("c");
       };"#;

    let nested = Rig::new();
    nested.run_script(&format!("{scenario} scenario();"));
    assert_eq!(
        nested.events(),
        ["a", "b", "c", "tick", "promise"],
        "the checkpoint comes at the end of the script"
    );

    drop(nested);
    let outermost = Rig::new();
    outermost.run_script(scenario);
    let ctx = outermost.engine.ctx();
    let function: Function<'_> = ctx.globals().get("scenario").unwrap();
    function.call(&[]).unwrap();
    assert_eq!(
        outermost.events(),
        ["a", "b", "tick", "promise", "c"],
        "outside any macrotask, the native is the outermost entry and the checkpoint runs at its exit"
    );
}

#[test]
fn a_hold_keeps_the_loop_alive_until_it_drops_or_unreferences_and_a_release_wakes_the_host() {
    let rig = Rig::new();
    let mut hold = rig.engine.ctx().hold();
    assert_eq!(rig.engine.turn(), Turn::Wait(None));
    hold.unreference();
    assert_eq!(rig.wake.calls(), 1, "the last referenced hold released");
    assert_eq!(rig.engine.turn(), Turn::Done);
    hold.reference();
    assert_eq!(rig.engine.turn(), Turn::Wait(None));
    thread::spawn(move || drop(hold)).join().unwrap();
    assert_eq!(
        rig.wake.calls(),
        2,
        "a hold that drops on another thread wakes the host"
    );
    assert_eq!(rig.engine.turn(), Turn::Done);
}

#[test]
fn a_completion_runs_its_closure_on_the_engine_thread_and_one_that_drops_cancels_it() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let events = Rc::clone(&rig.events);
    let engine_thread = thread::current().id();
    let kept = Persistent::save(&Object::new(ctx).unwrap().into_value());
    let completion = ctx.completion(move |ctx, number: u32| {
        assert_eq!(thread::current().id(), engine_thread);
        let object = Object::from_value(kept.restore(ctx)).unwrap();
        object.set("number", number)?;
        events
            .borrow_mut()
            .push(format!("completed:{}", object.get::<u32>("number")?));
        Ok(())
    });
    assert_eq!(
        rig.engine.turn(),
        Turn::Wait(None),
        "the completion keeps the loop alive"
    );
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(10));
        assert!(completion.complete(7));
    });
    rig.drive();
    assert_eq!(rig.events(), ["completed:7"]);

    let kept = Persistent::save(&Object::new(ctx).unwrap().into_value());
    let events = Rc::clone(&rig.events);
    let abandoned = ctx.completion(move |_ctx, (): ()| {
        let _kept = &kept;
        events.borrow_mut().push("never".to_owned());
        Ok(())
    });
    assert_eq!(rig.engine.turn(), Turn::Wait(None));
    drop(abandoned);
    rig.drive();
    assert_eq!(rig.events(), ["completed:7"]);
}

#[test]
fn a_post_after_the_engine_dropped_is_refused() {
    let engine = Engine::new(STACK).unwrap();
    let poster = engine.ctx().poster();
    assert!(poster.post(|_ctx| Ok(())));
    let completion = engine.ctx().completion(|_ctx, (): ()| Ok(()));
    drop(engine);
    assert!(!poster.post(|_ctx| Ok(())));
    assert!(!completion.complete(()));
}

#[test]
fn an_engine_dropped_with_work_pending_frees_every_value_that_the_work_keeps() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    rig.run_script(
        r#"setTimeout(() => {}, 1000);
           setInterval(() => {}, 1000);
           setImmediate(() => {});
           process.nextTick(() => {});
           Promise.reject(new Error("pending report"));"#,
    );
    let kept = Persistent::save(&Object::new(ctx).unwrap().into_value());
    ctx.queue_task(move |_ctx| {
        let _kept = &kept;
        Ok(())
    });
    let kept = Persistent::save(&Object::new(ctx).unwrap().into_value());
    ctx.queue_close(move |_ctx| {
        let _kept = &kept;
        Ok(())
    });
    let kept = Persistent::save(&Object::new(ctx).unwrap().into_value());
    let _completion = ctx.completion(move |_ctx, (): ()| {
        let _kept = &kept;
        Ok(())
    });
    let _hold = ctx.hold();
    let outside = Object::new(ctx).unwrap();
    ctx.eval("Promise.reject(new Error('outside'))", "outside.js").unwrap();
    drop(outside);
}

#[test]
fn unhandled_rejections_are_reported_in_the_order_of_node_when_an_earlier_one_is_handled() {
    let rig = Rig::new();
    rig.run_script(r#"const a = Promise.reject("a"); Promise.reject("b"); Promise.reject("c"); a.catch(() => {});"#);
    assert_eq!(rig.events(), ["unhandled:b", "unhandled:c"]);
}

#[test]
fn a_panic_caught_inside_a_macrotask_leaves_the_next_checkpoint_working() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ctx.macrotask(|| panic!("a broken native"));
    }));
    assert!(caught.is_err());
    rig.run_script(r#"Promise.resolve().then(() => emit("job"));"#);
    assert_eq!(rig.events(), ["job"]);
}

#[test]
fn a_post_from_a_worker_that_then_drops_its_hold_still_runs() {
    let rig = Rig::new();
    let ctx = rig.engine.ctx();
    let hold = ctx.hold();
    let poster = ctx.poster();
    thread::spawn(move || {
        assert!(poster.post(|ctx| ctx.eval(r#"emit("posted")"#, "post.js").map(drop)));
        drop(hold);
    })
    .join()
    .unwrap();
    assert_eq!(rig.engine.turn(), Turn::Done);
    assert_eq!(rig.events(), ["posted"]);
}
