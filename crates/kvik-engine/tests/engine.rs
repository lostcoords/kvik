//! The engine frees each value it makes: a debug build of QuickJS asserts at the drop of the engine that no object
//! is left, so each test here also fails on a leak or a double free.

use std::cell::Cell;
use std::rc::Rc;

use kvik_engine::{Args, Ctx, Engine, Function, IntoJs, Object, Result, Str, Type, Value};

const STACK: usize = 1 << 20;

/// The message of the exception that waits in `ctx`.
fn caught_message(ctx: Ctx<'_>) -> Option<String> {
    Object::from_value(ctx.catch())?.get::<String>("message").ok()
}

#[test]
fn values_convert_both_ways_and_free_their_references() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();

    let object = Object::from_value(
        ctx.eval("({ n: 2 ** 40, s: 'héllo', list: [1, 2] })", "test.js")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(object.get::<u64>("n").unwrap(), 1 << 40);
    assert_eq!(object.get::<String>("s").unwrap(), "héllo");
    assert_eq!(object.get::<Value<'_>>("list").unwrap().type_of(), Type::Array);
    assert_eq!(object.get::<Option<u32>>("missing").unwrap(), None);

    object.set("back", vec![1_u32, 2, 3]).unwrap();
    let copy = object.clone();
    drop(object);
    assert_eq!(copy.get::<Value<'_>>("back").unwrap().type_of(), Type::Array);
}

#[test]
fn a_conversion_checks_the_type_and_the_range_without_coercion() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let object = Object::from_value(ctx.eval("({ s: '5', n: -1, f: 1.5 })", "test.js").unwrap()).unwrap();

    assert!(object.get::<u32>("s").is_err());
    assert_eq!(caught_message(ctx).as_deref(), Some("expected a number, got string"));
    assert!(object.get::<u32>("n").is_err());
    assert_eq!(
        caught_message(ctx).as_deref(),
        Some("expected an integer of u32, got -1")
    );
    assert!(object.get::<i64>("f").is_err());
    assert_eq!(
        caught_message(ctx).as_deref(),
        Some("expected an integer of i64, got 1.5")
    );
    assert!(object.get::<String>("n").is_err());
    assert_eq!(caught_message(ctx).as_deref(), Some("expected a string, got number"));
}

#[test]
fn a_lone_surrogate_reads_as_the_replacement_character() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let value = ctx.eval("'a\\uD800b'", "test.js").unwrap();
    assert_eq!(Str::of(&value).unwrap().to_string_lossy(), "a\u{FFFD}b");

    let two = ctx.eval("'\\uDC00\\uD800é'", "test.js").unwrap();
    assert_eq!(Str::of(&two).unwrap().to_string_lossy(), "\u{FFFD}\u{FFFD}é");

    let plain = ctx.eval("'plain'", "test.js").unwrap();
    assert!(matches!(
        Str::of(&plain).unwrap().to_string_lossy(),
        std::borrow::Cow::Borrowed("plain")
    ));
}

/// Add `a + b` as the global function `add`.
fn add<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>) -> Result<Value<'js>> {
    (args.get::<f64>(0)? + args.get::<f64>(1)?).into_js(ctx)
}

#[test]
fn a_native_function_takes_its_arguments_and_throws_on_a_bad_one() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    ctx.globals()
        .set("add", Function::new(ctx, "add", 2, add).unwrap())
        .unwrap();

    let sum = ctx.eval("add(2, 3)", "test.js").unwrap();
    assert_eq!(sum.as_number(), Some(5.0));
    let name = ctx.eval("add.name + add.length", "test.js").unwrap();
    assert_eq!(Str::of(&name).unwrap().to_string_lossy(), "add2");

    let error = ctx
        .eval(
            "try { add('x', 1) } catch (e) { e.constructor.name + ': ' + e.message }",
            "test.js",
        )
        .unwrap();
    assert_eq!(
        Str::of(&error).unwrap().to_string_lossy(),
        "TypeError: expected a number, got string"
    );
}

/// Counts its drops.
struct Counted(Rc<Cell<u32>>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn a_closure_keeps_its_capture_until_the_function_is_collected() {
    let drops = Rc::new(Cell::new(0));

    {
        let engine = Engine::new(STACK);
        let ctx = engine.ctx();
        let counted = Counted(Rc::clone(&drops));
        let calls = Rc::new(Cell::new(0));
        let seen = Rc::clone(&calls);
        let function = Function::new(ctx, "count", 0, move |ctx, _args| {
            let _keep = &counted;
            seen.set(seen.get() + 1);
            seen.get().into_js(ctx)
        })
        .unwrap();
        ctx.globals().set("count", function).unwrap();
        let name = ctx
            .eval("count(); count(); count.name + count.length", "test.js")
            .unwrap();
        assert_eq!(Str::of(&name).unwrap().to_string_lossy(), "count0");
        assert_eq!(calls.get(), 2);
        assert_eq!(drops.get(), 0);

        ctx.eval("delete globalThis.count", "test.js").unwrap();
        engine.run_gc();
        assert_eq!(drops.get(), 1);
    }
    assert_eq!(drops.get(), 1);
}

#[test]
fn a_call_of_a_script_function_gives_its_result_or_its_throw() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let twice = Function::from_value(
        ctx.eval(
            "(x) => { if (x < 0) throw new RangeError('negative'); return x * 2 }",
            "test.js",
        )
        .unwrap(),
    )
    .unwrap();

    let four = twice.call(&[2.into_js(ctx).unwrap()]).unwrap();
    assert_eq!(four.as_number(), Some(4.0));
    assert!(twice.call(&[(-1).into_js(ctx).unwrap()]).is_err());
    assert_eq!(caught_message(ctx).as_deref(), Some("negative"));
}

#[test]
fn a_deep_recursion_throws_a_range_error() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let name = ctx
        .eval(
            "function f() { return f() } try { f() } catch (e) { e.constructor.name }",
            "test.js",
        )
        .unwrap();
    assert_eq!(Str::of(&name).unwrap().to_string_lossy(), "RangeError");
}

thread_local! {
    /// The drops of [`Guard`].
    static GUARD_DROPS: Cell<u32> = const { Cell::new(0) };
}

/// A capture with no bytes that counts its drops.
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        GUARD_DROPS.set(GUARD_DROPS.get() + 1);
    }
}

#[test]
fn a_capture_with_no_bytes_drops_with_its_function() {
    {
        let engine = Engine::new(STACK);
        let ctx = engine.ctx();
        let guard = Guard;
        let function = Function::new(ctx, "guarded", 0, move |ctx, _args| {
            let _guard = &guard;
            Ok(ctx.undefined())
        })
        .unwrap();
        ctx.globals().set("guarded", function).unwrap();
        ctx.eval("guarded()", "test.js").unwrap();
        assert_eq!(GUARD_DROPS.get(), 0);
    }
    assert_eq!(GUARD_DROPS.get(), 1);
}

#[test]
fn catch_with_no_exception_gives_undefined() {
    let engine = Engine::new(STACK);
    assert_eq!(engine.ctx().catch().type_of(), Type::Undefined);
}

#[test]
fn a_thrown_message_keeps_all_its_text_and_a_key_keeps_its_zero_byte() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    let long = "é".repeat(300);
    ctx.throw_type_error(&long);
    assert_eq!(caught_message(ctx).as_deref(), Some(long.as_str()));

    let object = Object::new(ctx).unwrap();
    object.set("a", 1).unwrap();
    assert_eq!(object.get::<Option<u32>>("a\0b").unwrap(), None);
}

/// Host data that holds a JavaScript object.
struct Held(kvik_engine::Persistent);

#[test]
fn userdata_is_found_by_its_type_and_drops_before_the_runtime() {
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    assert!(ctx.userdata::<u32>().is_none());

    ctx.set_userdata(7_u32);
    ctx.set_userdata(8_u32);
    ctx.set_userdata(Held(kvik_engine::Persistent::save(&Object::new(ctx).unwrap())));

    assert_eq!(ctx.userdata::<u32>().as_deref(), Some(&8));
    assert!(ctx.userdata::<Held>().unwrap().0.restore(ctx).is_object());
}

#[test]
fn an_interrupt_throws_an_uncatchable_error() {
    let engine = Engine::new(STACK);
    engine.set_interrupt(|| true);
    let ctx = engine.ctx();

    assert!(ctx.eval("try { for (;;) {} } catch { 'caught' }", "test.js").is_err());
    let error = ctx.catch();
    assert!(error.is_uncatchable());
    assert!(!ctx.eval("new Error('plain')", "test.js").unwrap().is_uncatchable());
}

/// Run the test `name` again in a child process with the log of the JIT on, and return the log; `None` in the child,
/// which runs the body of the test. A JIT test checks the log, so it fails when the function never compiled.
#[expect(clippy::unwrap_used, reason = "a test fails by panicking")]
fn jit_log_of(name: &str) -> Option<String> {
    if std::env::var_os("KVIK_JIT_LOG").is_some() {
        return None;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env("KVIK_JIT_LOG", "1")
        .env_remove("KVIK_JIT")
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        output.status.success(),
        "{}{log}",
        String::from_utf8_lossy(&output.stdout)
    );
    Some(log)
}

/// A loop that the JIT compiled polls for interrupts as the interpreter does: the interrupt stops a loop that would
/// run for seconds.
#[test]
fn an_interrupt_stops_a_compiled_loop() {
    if let Some(log) = jit_log_of("engine::an_interrupt_stops_a_compiled_loop") {
        assert!(log.contains("kvik jit: compiled spin ("), "{log}");
        return;
    }
    let engine = Engine::new(STACK);
    let armed = Rc::new(Cell::new(false));
    let flag = Rc::clone(&armed);
    engine.set_interrupt(move || flag.get());
    let ctx = engine.ctx();
    ctx.eval(
        "globalThis.spin = function spin(n) { let s = 0; for (let i = 0; i < n; i++) s += i % 7; return s; }; \
         spin(10); spin(10);",
        "test.js",
    )
    .unwrap();

    armed.set(true);
    let started = std::time::Instant::now();
    assert!(ctx.eval("spin(2e9)", "test.js").is_err());
    assert!(ctx.catch().is_uncatchable());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

/// An interrupt stops a compiled loop after some of its writes: the fields it wrote are stored back with them, so the
/// count in `o.n` matches the elements that the loop marked.
#[test]
fn an_interrupt_keeps_the_fields_that_a_compiled_loop_wrote() {
    if let Some(log) = jit_log_of("engine::an_interrupt_keeps_the_fields_that_a_compiled_loop_wrote") {
        assert!(log.contains("kvik jit: compiled mark ("), "{log}");
        return;
    }
    let engine = Engine::new(STACK);
    let armed = Rc::new(Cell::new(false));
    let flag = Rc::clone(&armed);
    engine.set_interrupt(move || flag.get());
    let ctx = engine.ctx();
    ctx.eval(
        "globalThis.o = { n: 0 }; globalThis.a = new Uint8Array(1 << 20); \
         globalThis.mark = function mark(o, a, m) { for (let i = 0; i < m; i++) { a[o.n] = 1; o.n++; } return 0; }; \
         mark({ n: 0 }, new Uint8Array(4), 2); mark({ n: 0 }, new Uint8Array(4), 2);",
        "test.js",
    )
    .unwrap();

    armed.set(true);
    assert!(ctx.eval("mark(o, a, 1e12)", "test.js").is_err());
    assert!(ctx.catch().is_uncatchable());
    armed.set(false);
    let same = ctx
        .eval(
            "let ones = 0; for (const v of a) ones += v; o.n > 0 && ones === Math.min(o.n, a.length)",
            "test.js",
        )
        .unwrap();
    assert_eq!(same.as_bool(), Some(true));
}

/// A global `let Math` of a later script hides the Math that a compiled function saw, and the function then sees the
/// new binding, as it does in the interpreter.
#[test]
fn a_global_let_math_after_the_jit_compiled_a_function_is_seen_by_it() {
    if let Some(log) = jit_log_of("engine::a_global_let_math_after_the_jit_compiled_a_function_is_seen_by_it") {
        assert!(log.contains("kvik jit: compiled wave ("), "{log}");
        return;
    }
    let engine = Engine::new(STACK);
    let ctx = engine.ctx();
    ctx.eval(
        "function wave(n) { let s = 0; for (let i = 0; i < n; i++) s += Math.sin(i); return s; } \
         wave(3); wave(3);",
        "first.js",
    )
    .unwrap();
    let hidden = ctx.eval("let Math = { sin: () => 1 }; wave(3)", "second.js").unwrap();
    assert_eq!(hidden.as_number(), Some(3.0));
}
