//! The loader, the imports, the bytecode, and the hooks of the engine. A debug build of QuickJS asserts at the drop of
//! the engine that no object is left, so each test here also fails on a leak or a double free.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test and its helpers fail by panicking"
)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use kvik_engine::{
    Ctx, Engine, FromJs, Function, IntoJs, JobResult, Loader, Object, PromiseEvent, Result, Source, Thrown, Value,
};

const STACK: usize = 1 << 20;

/// What a [`Host`] was asked, in order.
#[derive(Default, Clone)]
struct Log {
    /// The `(base, name)` of each resolve.
    resolved: Rc<RefCell<Vec<(String, String)>>>,
    /// The name of each load.
    loaded: Rc<RefCell<Vec<String>>>,
}

/// A loader with files in memory. A name with a `:` stays as it is, and `main` is `/app/main.js`.
#[derive(Default)]
struct Host {
    files: HashMap<&'static str, &'static str>,
    bytecode: HashMap<&'static str, Vec<u8>>,
    /// Names that resolve, and that no load can read.
    unreadable: Vec<&'static str>,
    log: Log,
}

impl Host {
    fn new(files: &[(&'static str, &'static str)]) -> Self {
        Self {
            files: files.iter().copied().collect(),
            ..Self::default()
        }
    }

    fn knows(&self, name: &str) -> bool {
        self.files.contains_key(name)
            || self.bytecode.contains_key(name)
            || self.unreadable.contains(&name)
            || name == "native:math"
    }
}

/// An `Error` with a Node `code`.
fn coded(ctx: Ctx<'_>, code: &str, message: &str) -> Thrown {
    ctx.throw_error(message);
    let error = Object::from_value(ctx.catch()).unwrap();
    error.set("code", code).unwrap();
    ctx.throw(error.into_value())
}

/// The path `name` in the folder of `base`, without `.` and `..` segments.
fn join(base: &str, name: &str) -> String {
    let mut segments: Vec<&str> = base.split('/').collect();
    segments.pop();
    for segment in name.split('/') {
        match segment {
            "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

/// The bytecode source of `bytes`.
#[expect(unsafe_code, reason = "bytecode comes with a promise of its origin")]
fn bytecode_source<'js>(bytes: Vec<u8>) -> Source<'js> {
    // SAFETY: the bytes come from `compile_module` of this build in the same test.
    unsafe { Source::bytecode(bytes) }
}

impl Loader for Host {
    fn resolve(&self, ctx: Ctx<'_>, base: &str, name: &str) -> Result<String> {
        self.log.resolved.borrow_mut().push((base.to_owned(), name.to_owned()));
        let resolved = if name == "main" {
            "/app/main.js".to_owned()
        } else if name.contains(':') || name.starts_with('/') {
            name.to_owned()
        } else if name.starts_with("./") || name.starts_with("../") {
            join(base, name)
        } else {
            return Err(coded(
                ctx,
                "ERR_MODULE_NOT_FOUND",
                &format!("Cannot find package '{name}' imported from {base}"),
            ));
        };
        if self.knows(&resolved) {
            Ok(resolved)
        } else {
            Err(coded(
                ctx,
                "ERR_MODULE_NOT_FOUND",
                &format!("Cannot find module '{resolved}' imported from {base}"),
            ))
        }
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str) -> Result<Source<'js>> {
        self.log.loaded.borrow_mut().push(name.to_owned());
        if name == "native:math" {
            let exports = Object::new(ctx)?;
            exports.set(
                "add",
                Function::new(ctx, "add", 2, |ctx, args| {
                    (args.get::<f64>(0)? + args.get::<f64>(1)?).into_js(ctx)
                })?,
            )?;
            exports.set("answer", 42)?;
            return Ok(Source::native(exports));
        }
        if let Some(bytes) = self.bytecode.get(name) {
            return Ok(bytecode_source(bytes.clone()));
        }
        let Some(text) = self.files.get(name) else {
            return Err(coded(ctx, "EIO", &format!("cannot read {name}")));
        };
        let source = Source::text(*text);
        if name.starts_with('/') {
            source.meta(ctx, "url", format!("file://{name}"))
        } else {
            Ok(source)
        }
    }
}

/// Run each pending job, and count them. A job that throws fails the test.
fn drain(engine: &Engine) -> usize {
    let mut count = 0;
    loop {
        match engine.run_job() {
            JobResult::Idle => return count,
            JobResult::Ran => count += 1,
            JobResult::Threw(error) => panic!("a job threw {error:?}"),
        }
    }
}

/// Run the jobs, and give the settled value of `promise`: `Ok` for a fulfillment, `Err` for a rejection.
fn settle<'js>(engine: &'js Engine, promise: Value<'js>) -> std::result::Result<Value<'js>, Value<'js>> {
    let ctx = engine.ctx();
    let observe = Function::from_value(
        ctx.eval(
            "(promise) => promise.then(\
                (value) => { globalThis.settled = { ok: true, value }; },\
                (value) => { globalThis.settled = { ok: false, value }; })",
            "observe.js",
        )
        .unwrap(),
    )
    .unwrap();
    observe.call(&[promise]).unwrap();
    drain(engine);
    let settled = Object::from_value(ctx.globals().get("settled").unwrap()).expect("the promise did not settle");
    let value = settled.get("value").unwrap();
    if settled.get::<bool>("ok").unwrap() {
        Ok(value)
    } else {
        Err(value)
    }
}

/// The global `key`.
fn global<'js, T: FromJs<'js>>(engine: &'js Engine, key: &str) -> T {
    engine.ctx().globals().get(key).unwrap()
}

/// The property `key` of the rejection `reason`.
fn field(reason: &Value<'_>, key: &str) -> String {
    Object::from_value(reason.clone()).unwrap().get(key).unwrap()
}

const APP: [(&str, &str); 6] = [
    (
        "/app/main.js",
        r#"import { total } from "./lib/sum.js";
           import "./side.js";
           const dynamic = await import("./dyn.js");
           globalThis.result = total(2, 3) + globalThis.side;
           globalThis.dynamic = dynamic.value;"#,
    ),
    (
        "/app/lib/sum.js",
        r#"import { base } from "../base.js";
           export const total = (a, b) => a + b + base;"#,
    ),
    ("/app/base.js", "export const base = 100;"),
    (
        "/app/side.js",
        "import { base } from './base.js'; globalThis.side = base * 10;",
    ),
    ("/app/dyn.js", r#"export const value = "dynamic";"#),
    ("/app/plain.js", "globalThis.plain = import.meta.main;"),
];

#[test]
fn a_graph_of_relative_imports_loads_each_module_once_through_the_loader() {
    let host = Host::new(&APP);
    let log = host.log.clone();
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let promise = engine.ctx().import("/app/main.js").unwrap();
    settle(&engine, promise).unwrap();

    assert_eq!(global::<f64>(&engine, "result"), 1105.0);
    assert_eq!(global::<String>(&engine, "dynamic"), "dynamic");
    let mut loaded = log.loaded.borrow().clone();
    loaded.sort();
    assert_eq!(
        loaded,
        [
            "/app/base.js",
            "/app/dyn.js",
            "/app/lib/sum.js",
            "/app/main.js",
            "/app/side.js"
        ]
    );
    assert!(
        log.resolved
            .borrow()
            .contains(&("/app/lib/sum.js".to_owned(), "../base.js".to_owned())),
        "the resolver gets the importer as the base"
    );
}

#[test]
fn a_failed_resolve_rejects_the_import_with_the_error_of_the_loader() {
    let host = Host::new(&[
        ("/app/main.js", "import './missing.js';"),
        (
            "/app/catches.js",
            "try { await import('nope'); } catch (error) { globalThis.code = error.code; }",
        ),
    ]);
    let log = host.log.clone();
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let reason = settle(&engine, engine.ctx().import("/app/main.js").unwrap()).unwrap_err();
    assert_eq!(field(&reason, "code"), "ERR_MODULE_NOT_FOUND");
    assert_eq!(
        field(&reason, "message"),
        "Cannot find module '/app/missing.js' imported from /app/main.js"
    );
    assert!(
        log.resolved
            .borrow()
            .contains(&("/app/main.js".to_owned(), "./missing.js".to_owned())),
        "the failure came from the resolver of the host"
    );

    settle(&engine, engine.ctx().import("/app/catches.js").unwrap()).unwrap();
    assert_eq!(global::<String>(&engine, "code"), "ERR_MODULE_NOT_FOUND");
}

#[test]
fn a_failed_load_rejects_the_import_with_the_error_of_the_loader() {
    let mut host = Host::new(&[("/app/main.js", "import './broken.js';")]);
    host.unreadable.push("/app/broken.js");
    let log = host.log.clone();
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let reason = settle(&engine, engine.ctx().import("/app/main.js").unwrap()).unwrap_err();

    assert_eq!(field(&reason, "code"), "EIO");
    assert_eq!(field(&reason, "message"), "cannot read /app/broken.js");
    assert!(
        log.loaded.borrow().contains(&"/app/broken.js".to_owned()),
        "the load ran and failed"
    );
}

#[test]
fn a_panic_of_the_loader_rejects_the_import_with_an_error() {
    struct Panics;
    impl Loader for Panics {
        fn resolve(&self, _ctx: Ctx<'_>, _base: &str, _name: &str) -> Result<String> {
            panic!("resolver exploded");
        }

        fn load<'js>(&self, _ctx: Ctx<'js>, _name: &str) -> Result<Source<'js>> {
            unreachable!("the resolve panics first")
        }
    }
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(Panics);

    let reason = settle(&engine, engine.ctx().import("/anything.js").unwrap()).unwrap_err();

    assert_eq!(
        field(&reason, "message"),
        "the module resolver panicked: resolver exploded"
    );
}

#[test]
fn a_native_module_exports_its_properties_by_name() {
    let host = Host::new(&[
        (
            "/app/main.js",
            "import { add, answer } from 'native:math'; globalThis.result = add(answer, 1);",
        ),
        ("/app/wrong.js", "import { missing } from 'native:math';"),
    ]);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    settle(&engine, engine.ctx().import("/app/main.js").unwrap()).unwrap();
    assert_eq!(global::<f64>(&engine, "result"), 43.0);

    let reason = settle(&engine, engine.ctx().import("/app/wrong.js").unwrap()).unwrap_err();
    assert_eq!(field(&reason, "name"), "SyntaxError");
}

#[test]
fn bytecode_compiled_on_one_engine_runs_on_another() {
    let (base, lib) = {
        let compiler = Engine::new(STACK).unwrap();
        let ctx = compiler.ctx();
        (
            ctx.compile_module("/app/base.js", "export const base = 41;").unwrap(),
            ctx.compile_module(
                "/app/lib.js",
                "import { base } from './base.js'; export const answer = base + 1;",
            )
            .unwrap(),
        )
    };
    let mut host = Host::new(&[(
        "/app/main.js",
        "import { answer } from './lib.js'; globalThis.result = answer;",
    )]);
    host.bytecode.insert("/app/base.js", base);
    host.bytecode.insert("/app/lib.js", lib);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    settle(&engine, engine.ctx().import("/app/main.js").unwrap()).unwrap();

    assert_eq!(global::<f64>(&engine, "result"), 42.0);
}

#[test]
fn compiled_bytecode_has_no_source_text() {
    let source = "export function marker() { return 'visible'; }";
    let compiler = Engine::new(STACK).unwrap();
    let bytes = compiler.ctx().compile_module("/app/compiled.js", source).unwrap();
    let mut host = Host::new(&[
        ("/app/text.js", source),
        (
            "/app/main.js",
            "import { marker as text } from './text.js'; import { marker as compiled } from './compiled.js';
             globalThis.text = String(text); globalThis.compiled = String(compiled);",
        ),
    ]);
    host.bytecode.insert("/app/compiled.js", bytes);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    settle(&engine, engine.ctx().import("/app/main.js").unwrap()).unwrap();

    assert!(global::<String>(&engine, "text").contains("return 'visible'"));
    assert!(!global::<String>(&engine, "compiled").contains("visible"));
}

#[test]
fn bytecode_loaded_under_another_name_is_refused() {
    let compiler = Engine::new(STACK).unwrap();
    let bytes = compiler
        .ctx()
        .compile_module("/app/original.js", "export const value = 1;")
        .unwrap();
    let mut host = Host::new(&[]);
    host.bytecode.insert("/app/renamed.js", bytes);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let reason = settle(&engine, engine.ctx().import("/app/renamed.js").unwrap()).unwrap_err();

    assert_eq!(
        field(&reason, "message"),
        "the bytecode of /app/renamed.js has the module name /app/original.js: compile it with the name that loads it"
    );
}

#[test]
fn a_syntax_error_fails_the_compile_and_the_load() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    assert!(ctx.compile_module("/app/bad.js", "export const = ;").is_err());
    assert_eq!(field(&ctx.catch(), "name"), "SyntaxError");

    engine.set_loader(Host::new(&[("/app/bad.js", "export const = ;")]));
    let reason = settle(&engine, ctx.import("/app/bad.js").unwrap()).unwrap_err();
    assert_eq!(field(&reason, "name"), "SyntaxError");
}

#[test]
fn import_meta_has_the_url_and_the_main_flag_of_the_main_module_only() {
    let host = Host::new(&[
        (
            "/app/main.js",
            "import './dep.js'; import 'kvik:thing'; globalThis.main = [import.meta.main, import.meta.url].join();",
        ),
        (
            "/app/dep.js",
            "globalThis.dep = [import.meta.main, import.meta.url].join();",
        ),
        (
            "kvik:thing",
            "globalThis.thing = [import.meta.main, import.meta.url].join();",
        ),
        ("/app/plain.js", "globalThis.plain = import.meta.main;"),
    ]);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let promise = engine.ctx().import_main("main").unwrap();
    settle(&engine, promise).unwrap();
    settle(&engine, engine.ctx().import("/app/plain.js").unwrap()).unwrap();

    assert_eq!(global::<String>(&engine, "main"), "true,file:///app/main.js");
    assert_eq!(global::<String>(&engine, "dep"), "false,file:///app/dep.js");
    assert_eq!(global::<String>(&engine, "thing"), "false,kvik:thing");
    assert!(!global::<bool>(&engine, "plain"));
}

#[test]
fn top_level_await_settles_as_the_jobs_run() {
    let host = Host::new(&[(
        "/app/main.js",
        "globalThis.stage = 1; await null; globalThis.stage = 2; await Promise.resolve().then(() => {}); globalThis.stage = 3;",
    )]);
    let engine = Engine::new(STACK).unwrap();
    engine.set_loader(host);

    let promise = engine.ctx().import("/app/main.js").unwrap();
    assert_eq!(
        global::<u32>(&engine, "stage"),
        1,
        "the module runs until its first await"
    );
    assert!(engine.has_pending_job());

    let observed = settle(&engine, promise);

    assert!(observed.is_ok());
    assert_eq!(global::<u32>(&engine, "stage"), 3);
    assert!(!engine.has_pending_job());
    assert!(matches!(engine.run_job(), JobResult::Idle));
}

#[test]
fn a_job_that_throws_gives_its_exception_and_the_queue_goes_on() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let boom = Function::new(ctx, "boom", 0, |ctx, _| Err(ctx.throw_error("boom"))).unwrap();
    let count = Function::new(ctx, "count", 0, |ctx, _| {
        let globals = ctx.globals();
        let ran: u32 = globals.get("ran").unwrap_or(0);
        globals.set("ran", ran + 1)?;
        Ok(ctx.undefined())
    })
    .unwrap();
    ctx.enqueue_job(&boom).unwrap();
    ctx.enqueue_job(&count).unwrap();

    let JobResult::Threw(error) = engine.run_job() else {
        panic!("the first job should throw");
    };
    assert_eq!(field(&error, "message"), "boom");
    assert!(matches!(engine.run_job(), JobResult::Ran));
    assert!(matches!(engine.run_job(), JobResult::Idle));
    assert_eq!(global::<u32>(&engine, "ran"), 1);
}

#[test]
fn the_interrupt_handler_stops_an_infinite_loop_past_a_catch() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let asked = Rc::new(Cell::new(0_u32));
    let stop = Rc::new(Cell::new(true));
    let (counter, flag) = (Rc::clone(&asked), Rc::clone(&stop));
    engine.set_interrupt(move || {
        counter.set(counter.get() + 1);
        flag.get()
    });

    assert!(
        ctx.eval(
            "try { for (;;) {} } catch (error) { globalThis.caught = true; }",
            "loop.js"
        )
        .is_err()
    );
    let error = ctx.catch();

    assert!(asked.get() > 0, "the handler ran");
    assert!(error.is_error());
    assert_eq!(field(&error, "message"), "interrupted");
    assert!(
        ctx.globals().get::<Option<bool>>("caught").unwrap().is_none(),
        "no catch of the script takes the interrupt"
    );

    stop.set(false);
    assert_eq!(ctx.eval("1 + 1", "after.js").unwrap().as_number(), Some(2.0));
}

#[test]
fn the_rejection_tracker_sees_an_unhandled_rejection_and_then_its_handler() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let events = Rc::new(RefCell::new(Vec::new()));
    let same = Rc::new(Cell::new(false));
    let (log, same_promise) = (Rc::clone(&events), Rc::clone(&same));
    engine.set_rejection_tracker(move |ctx, promise, reason, handled| {
        log.borrow_mut().push((field(reason, "message"), handled));
        let globals = ctx.globals();
        if handled {
            let seen: Value<'_> = globals.get("seen").unwrap();
            same_promise.set(promise.is_same(&seen));
        } else {
            globals.set("seen", promise).unwrap();
        }
    });

    ctx.eval("globalThis.rejected = Promise.reject(new Error('late'));", "reject.js")
        .unwrap();
    assert_eq!(*events.borrow(), [("late".to_owned(), false)]);

    ctx.eval("globalThis.rejected.catch(() => {});", "handle.js").unwrap();
    drain(&engine);

    assert_eq!(
        *events.borrow(),
        [("late".to_owned(), false), ("late".to_owned(), true)]
    );
    assert!(same.get(), "the late handler reports the promise that was unhandled");
}

#[test]
fn a_handled_rejection_does_not_reach_the_tracker_as_unhandled() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let unhandled = Rc::new(Cell::new(0_u32));
    let counter = Rc::clone(&unhandled);
    engine.set_rejection_tracker(move |_ctx, _promise, _reason, handled| {
        if !handled {
            counter.set(counter.get() + 1);
        }
    });

    ctx.eval(
        "new Promise((_, reject) => globalThis.reject = reject).catch(() => {}); globalThis.reject(new Error('seen'));",
        "handled.js",
    )
    .unwrap();
    drain(&engine);
    assert_eq!(unhandled.get(), 0, "a promise with a handler is not unhandled");

    ctx.eval("Promise.reject(new Error('alone'));", "alone.js").unwrap();
    assert_eq!(unhandled.get(), 1, "a promise with no handler is");
}

#[test]
fn the_promise_hook_reports_each_promise_and_the_resolution_by_a_thenable() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&events);
    engine.set_promise_hook(move |_ctx, event, _promise, parent| {
        log.borrow_mut().push((event, parent.is_undefined()));
    });

    ctx.eval(
        "globalThis.root = Promise.resolve(1); globalThis.child = root.then(() => {});",
        "hook.js",
    )
    .unwrap();
    assert!(
        events.borrow().contains(&(PromiseEvent::Init, false)),
        "a promise made by then has a parent"
    );
    assert!(
        events.borrow().contains(&(PromiseEvent::Init, true)),
        "a root promise has none"
    );
    assert!(events.borrow().contains(&(PromiseEvent::Resolve, true)));
    assert!(!events.borrow().iter().any(|(event, _)| *event == PromiseEvent::Before));

    ctx.eval(
        "new Promise((resolve) => resolve({ then(done) { done(1); } }));",
        "thenable.js",
    )
    .unwrap();
    drain(&engine);

    let kinds: Vec<PromiseEvent> = events.borrow().iter().map(|(event, _)| *event).collect();
    let before = kinds.iter().position(|event| *event == PromiseEvent::Before).unwrap();
    let after = kinds.iter().position(|event| *event == PromiseEvent::After).unwrap();
    assert!(before < after);
}
