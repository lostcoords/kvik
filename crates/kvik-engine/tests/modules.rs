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
    Code, Ctx, Engine, FromJs, Function, IntoJs, JobResult, Loader, Object, Result, Source, Thrown, Value,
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

/// The loader of a compile: each import keeps its name and is an empty module, as kvik-build compiles.
struct KeepNames;

impl Loader for KeepNames {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, _attributes: &[(String, String)]) -> Result<Source<'js>> {
        Code::text(ctx, "", name).map(Source::from)
    }
}

/// The bytecode of each module of `modules`, a source and a name, compiled in order on an engine of its own, or
/// `None` for a module that does not compile.
fn compile<const N: usize>(modules: &[(&str, &str); N]) -> [Option<Vec<u8>>; N] {
    let engine = Engine::new(STACK);
    engine.set_loader(KeepNames);
    let ctx = engine.ctx();
    modules.map(|(source, name)| Code::text(ctx, source, name).and_then(|code| code.to_bytecode()).ok())
}

/// The module of `bytes`, compiled with the name `name`.
#[expect(unsafe_code, reason = "bytecode comes with a promise of its origin")]
fn bytecode_code<'js>(ctx: Ctx<'js>, bytes: &[u8], name: &str) -> Result<Code<'js>> {
    // SAFETY: the bytes come from `compile` of this build in the same test.
    unsafe { Code::bytecode(ctx, bytes, name) }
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

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, _attributes: &[(String, String)]) -> Result<Source<'js>> {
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
            return Ok(Source::Native(exports));
        }
        if let Some(bytes) = self.bytecode.get(name) {
            return bytecode_code(ctx, bytes, name).map(Source::from);
        }
        let Some(text) = self.files.get(name) else {
            return Err(coded(ctx, "EIO", &format!("cannot read {name}")));
        };
        let code = Code::text(ctx, *text, name)?;
        if name.starts_with('/') {
            code.meta("url", format!("file://{name}")).map(Source::from)
        } else {
            Ok(code.into())
        }
    }
}

/// Run each pending job. A job that throws fails the test.
fn drain(engine: &Engine) {
    loop {
        match engine.run_job() {
            JobResult::Idle => return,
            JobResult::Ran => {}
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

/// An engine with `loader`.
fn engine_with(loader: impl Loader) -> Engine {
    let engine = Engine::new(STACK);
    engine.set_loader(loader);
    engine
}

/// Import `name`, run the jobs, and give the settled value of the import.
fn import<'js>(engine: &'js Engine, name: &str) -> std::result::Result<Value<'js>, Value<'js>> {
    settle(engine, engine.ctx().import(name).unwrap())
}

/// The global `key`.
fn global<'js, T: FromJs<'js>>(engine: &'js Engine, key: &str) -> T {
    engine.ctx().globals().get(key).unwrap()
}

/// The property `key` of the rejection `reason`.
fn field(reason: &Value<'_>, key: &str) -> String {
    Object::from_value(reason.clone()).unwrap().get(key).unwrap()
}

const APP: [(&str, &str); 5] = [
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
];

#[test]
fn a_graph_of_relative_imports_loads_each_module_once_through_the_loader() {
    let host = Host::new(&APP);
    let log = host.log.clone();
    let engine = engine_with(host);

    import(&engine, "/app/main.js").unwrap();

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
    let engine = engine_with(Host::new(&[
        ("/app/main.js", "import './missing.js';"),
        (
            "/app/catches.js",
            "try { await import('nope'); } catch (error) { globalThis.code = error.code; }",
        ),
    ]));

    let reason = import(&engine, "/app/main.js").unwrap_err();
    assert_eq!(field(&reason, "code"), "ERR_MODULE_NOT_FOUND");
    assert_eq!(
        field(&reason, "message"),
        "Cannot find module '/app/missing.js' imported from /app/main.js"
    );

    import(&engine, "/app/catches.js").unwrap();
    assert_eq!(global::<String>(&engine, "code"), "ERR_MODULE_NOT_FOUND");
}

#[test]
fn a_failed_load_rejects_the_import_with_the_error_of_the_loader() {
    let mut host = Host::new(&[("/app/main.js", "import './broken.js';")]);
    host.unreadable.push("/app/broken.js");
    let engine = engine_with(host);

    let reason = import(&engine, "/app/main.js").unwrap_err();

    assert_eq!(field(&reason, "code"), "EIO");
    assert_eq!(field(&reason, "message"), "cannot read /app/broken.js");
}

#[test]
fn a_native_module_exports_its_properties_by_name() {
    let engine = engine_with(Host::new(&[
        (
            "/app/main.js",
            "import { add, answer } from 'native:math'; globalThis.result = add(answer, 1);",
        ),
        ("/app/wrong.js", "import { missing } from 'native:math';"),
    ]));

    import(&engine, "/app/main.js").unwrap();
    assert_eq!(global::<f64>(&engine, "result"), 43.0);

    let reason = import(&engine, "/app/wrong.js").unwrap_err();
    assert_eq!(field(&reason, "name"), "SyntaxError");
}

#[test]
fn bytecode_compiled_on_one_engine_runs_on_another() {
    let [lib, base] = compile(&[
        (
            "import { base } from './base.js'; export const answer = base + 1;",
            "/app/lib.js",
        ),
        ("export const base = 41;", "/app/base.js"),
    ])
    .map(Option::unwrap);
    let mut host = Host::new(&[(
        "/app/main.js",
        "import { answer } from './lib.js'; globalThis.result = answer;",
    )]);
    host.bytecode.insert("/app/base.js", base);
    host.bytecode.insert("/app/lib.js", lib);
    let engine = engine_with(host);

    import(&engine, "/app/main.js").unwrap();

    assert_eq!(global::<f64>(&engine, "result"), 42.0);
}

#[test]
fn compiled_bytecode_has_no_source_text() {
    let source = "export function marker() { return 'visible'; }";
    let [bytes] = compile(&[(source, "/app/compiled.js")]).map(Option::unwrap);
    let mut host = Host::new(&[
        ("/app/text.js", source),
        (
            "/app/main.js",
            "import { marker as text } from './text.js'; import { marker as compiled } from './compiled.js';
             globalThis.text = String(text); globalThis.compiled = String(compiled);",
        ),
    ]);
    host.bytecode.insert("/app/compiled.js", bytes);
    let engine = engine_with(host);

    import(&engine, "/app/main.js").unwrap();

    assert!(global::<String>(&engine, "text").contains("return 'visible'"));
    assert!(!global::<String>(&engine, "compiled").contains("visible"));
}

#[test]
fn bytecode_loaded_under_another_name_is_refused() {
    let [bytes] = compile(&[("export const value = 1;", "/app/original.js")]).map(Option::unwrap);
    let mut host = Host::new(&[]);
    host.bytecode.insert("/app/renamed.js", bytes);
    let engine = engine_with(host);

    let reason = import(&engine, "/app/renamed.js").unwrap_err();

    assert_eq!(
        field(&reason, "message"),
        "the bytecode of /app/renamed.js has the module name /app/original.js: compile it with the name that loads it"
    );
}

#[test]
fn a_syntax_error_fails_the_compile_and_the_load() {
    assert_eq!(compile(&[("export const = ;", "/app/bad.js")]), [None]);

    let engine = engine_with(Host::new(&[("/app/bad.js", "export const = ;")]));
    let reason = import(&engine, "/app/bad.js").unwrap_err();
    assert_eq!(field(&reason, "name"), "SyntaxError");
}

#[test]
fn import_meta_has_the_url_and_the_main_flag_of_the_main_module_only() {
    let engine = engine_with(Host::new(&[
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
    ]));

    settle(&engine, engine.ctx().import_main("main").unwrap()).unwrap();
    import(&engine, "/app/plain.js").unwrap();

    assert_eq!(global::<String>(&engine, "main"), "true,file:///app/main.js");
    assert_eq!(global::<String>(&engine, "dep"), "false,file:///app/dep.js");
    assert_eq!(global::<String>(&engine, "thing"), "false,kvik:thing");
    assert!(!global::<bool>(&engine, "plain"));
}

#[test]
fn top_level_await_settles_as_the_jobs_run() {
    let engine = engine_with(Host::new(&[(
        "/app/main.js",
        "globalThis.stage = 1; await null; globalThis.stage = 2; await Promise.resolve().then(() => {}); globalThis.stage = 3;",
    )]));

    let promise = engine.ctx().import("/app/main.js").unwrap();
    assert_eq!(
        global::<u32>(&engine, "stage"),
        1,
        "the module runs until its first await"
    );

    settle(&engine, promise).unwrap();

    assert_eq!(global::<u32>(&engine, "stage"), 3);
}

#[test]
fn a_job_that_throws_gives_its_exception_and_the_queue_goes_on() {
    let engine = Engine::new(STACK);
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
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let stop = Rc::new(Cell::new(true));
    let flag = Rc::clone(&stop);
    engine.set_interrupt(move || flag.get());

    assert!(
        ctx.eval(
            "try { for (;;) {} } catch (error) { globalThis.caught = true; }",
            "loop.js"
        )
        .is_err()
    );
    let error = ctx.catch();

    assert!(error.is_error());
    assert_eq!(field(&error, "message"), "interrupted");
    assert!(
        ctx.globals().get::<Option<bool>>("caught").unwrap().is_none(),
        "no catch of the script takes the interrupt"
    );

    stop.set(false);
    assert_eq!(ctx.eval("1 + 1", "after.js").unwrap().as_number(), Some(2.0));
}

/// A loader whose native module `fails` throws from a getter of its exports, and whose other names are the given texts.
struct Failing(HashMap<&'static str, &'static str>);

impl Loader for Failing {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, _attributes: &[(String, String)]) -> Result<Source<'js>> {
        if name == "fails" {
            let exports = Object::from_value(ctx.eval("({ get broken() { throw new Error('getter') } })", "e.js")?);
            return Ok(Source::Native(exports.unwrap()));
        }
        Code::text(ctx, self.0[name], name).map(Source::from)
    }
}

#[test]
fn a_native_module_that_fails_to_load_leaves_nothing_behind_and_fails_again() {
    let engine = engine_with(Failing(HashMap::new()));
    for _ in 0..2 {
        let reason = import(&engine, "fails").unwrap_err();
        assert_eq!(field(&reason, "message"), "getter");
    }
}

/// A loader that gives the attributes of an import with attributes as its default export, logs each load, and gives
/// the given texts otherwise.
struct Typed(HashMap<&'static str, &'static str>, Rc<RefCell<Vec<String>>>);

impl Loader for Typed {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, attributes: &[(String, String)]) -> Result<Source<'js>> {
        self.1.borrow_mut().push(format!("{name} {attributes:?}"));
        if attributes.is_empty() {
            return Code::text(ctx, self.0[name], name).map(Source::from);
        }
        let exports = Object::new(ctx)?;
        exports.set("default", format!("{attributes:?}"))?;
        Ok(Source::Native(exports))
    }
}

#[test]
fn one_name_with_two_sets_of_attributes_is_two_modules_and_the_loader_gets_each_attribute() {
    let loads = Rc::new(RefCell::new(Vec::new()));
    let engine = engine_with(Typed(
        HashMap::from([
            (
                "/main.js",
                r#"import plain from "/d.js";
                   import json from "/d.js" with { type: "json" };
                   import two from "/d.js" with { type: "text", mode: "x" };
                   const again = await import("/d.js", { with: { mode: "x", type: "text" } });
                   globalThis.seen = [plain, json, two, again.default === two];"#,
            ),
            ("/d.js", "export default 1;"),
        ]),
        Rc::clone(&loads),
    ));

    import(&engine, "/main.js").unwrap();

    let seen = engine.ctx().eval("JSON.stringify(seen)", "seen.js").unwrap();
    assert_eq!(
        String::from_js(&seen).unwrap(),
        r#"[1,"[(\"type\", \"json\")]","[(\"type\", \"text\"), (\"mode\", \"x\")]",true]"#
    );
    let mut loads = loads.borrow().clone();
    loads.sort();
    assert_eq!(
        loads,
        [
            r#"/d.js [("type", "json")]"#,
            r#"/d.js [("type", "text"), ("mode", "x")]"#,
            "/d.js []",
            "/main.js []",
        ]
    );
}

#[test]
fn json_text_parses_and_a_broken_text_is_a_syntax_error() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();

    let value = Object::from_value(ctx.parse_json(r#"{"a":[1,"b"]}"#, "a.json").unwrap()).unwrap();
    assert_eq!(value.get::<Vec<Value<'_>>>("a").unwrap().len(), 2);

    assert!(ctx.parse_json("{a:", "b.json").is_err());
    assert_eq!(field(&ctx.catch(), "name"), "SyntaxError");
}

/// A loader that keeps a persistent, as a loader that caches a module value does.
struct Keeping {
    _kept: kvik_engine::Persistent,
}

impl Loader for Keeping {
    fn resolve(&self, _ctx: Ctx<'_>, _base: &str, name: &str) -> Result<String> {
        Ok(name.to_owned())
    }

    fn load<'js>(&self, ctx: Ctx<'js>, name: &str, _attributes: &[(String, String)]) -> Result<Source<'js>> {
        Code::text(ctx, "export {};", name).map(Source::from)
    }
}

#[test]
fn the_loader_and_the_interrupt_handler_drop_what_they_keep_before_the_runtime() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let object = Object::new(ctx).unwrap();
    engine.set_loader(Keeping {
        _kept: kvik_engine::Persistent::save(&object),
    });
    let kept = kvik_engine::Persistent::save(&object);
    engine.set_interrupt(move || {
        let _kept = &kept;
        false
    });
    drop(object);
    drop(engine);
}

#[test]
fn import_sync_caches_shares_identity_and_escapes_special_names() {
    let host = Host::new(&[
        ("/mod.js", "export const token = {}; export default 7;"),
        ("/special\"\\1\u{2028}.js", "export const ok = true;"),
    ]);
    let log = host.log.clone();
    let engine = engine_with(host);
    let ctx = engine.ctx();

    let first = Object::from_value(ctx.import_sync("/mod.js").unwrap()).unwrap();
    let second = Object::from_value(ctx.import_sync("/mod.js").unwrap()).unwrap();
    assert_eq!(first.get::<i32>("default").unwrap(), 7);
    assert_eq!(log.loaded.borrow().as_slice(), &["/mod.js"]);

    let esm = Object::from_value(import(&engine, "/mod.js").unwrap()).unwrap();
    let same: bool = Function::from_value(ctx.eval("(a, b, c) => a === b && b === c", "eq.js").unwrap())
        .unwrap()
        .call(&[
            first.get::<Value<'_>>("token").unwrap(),
            second.get::<Value<'_>>("token").unwrap(),
            esm.get::<Value<'_>>("token").unwrap(),
        ])
        .and_then(|value| FromJs::from_js(&value))
        .unwrap();
    assert!(same);

    let special = Object::from_value(ctx.import_sync("/special\"\\1\u{2028}.js").unwrap()).unwrap();
    assert!(special.get::<bool>("ok").unwrap());
}

#[test]
fn import_sync_marks_failed_and_async_promises_handled_and_rejects_reentrancy() {
    let host = Host::new(&[
        ("/throws.js", "throw new Error('boom');"),
        ("/async.js", "await Promise.resolve(); throw new Error('late');"),
        ("/reentrant.js", "globalThis.syncLoad('/reentrant.js');"),
    ]);
    let engine = engine_with(host);
    let ctx = engine.ctx();

    let unhandled = Rc::new(RefCell::new(Vec::<String>::new()));
    let seen = Rc::clone(&unhandled);
    engine.set_unhandled(move |_ctx, _promise, reason| {
        seen.borrow_mut().push(field(reason, "message"));
        Ok(())
    });

    ctx.globals()
        .set(
            "syncLoad",
            Function::new(ctx, "syncLoad", 1, |ctx, args| {
                let name = args.get::<String>(0)?;
                ctx.import_sync(&name)
            })
            .unwrap(),
        )
        .unwrap();

    ctx.macrotask(|| {
        assert!(ctx.import_sync("/throws.js").is_err());
        assert_eq!(field(&ctx.catch(), "message"), "boom");

        assert!(ctx.import_sync("/async.js").is_err());
        assert!(field(&ctx.catch(), "message").contains("async module"));

        assert!(ctx.import_sync("/reentrant.js").is_err());
        assert!(field(&ctx.catch(), "message").contains("re-entrantly"));
    });
    _ = engine.turn();
    assert!(
        unhandled.borrow().is_empty(),
        "unexpected unhandled rejections: {:?}",
        unhandled.borrow()
    );
}
