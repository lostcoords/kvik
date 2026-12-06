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
    let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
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
        let engine = Engine::new(STACK).unwrap();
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
fn a_panic_of_a_native_throws_an_error_to_the_script() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let boom = Function::new(ctx, "boom", 0, |_ctx, _args| panic!("broken invariant")).unwrap();
    ctx.globals().set("boom", boom).unwrap();

    let message = ctx.eval("try { boom() } catch (e) { e.message }", "test.js").unwrap();
    assert_eq!(
        Str::of(&message).unwrap().to_string_lossy(),
        "a native function panicked: broken invariant"
    );
}

#[test]
fn a_call_of_a_script_function_gives_its_result_or_its_throw() {
    let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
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
        let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
    assert_eq!(engine.ctx().catch().type_of(), Type::Undefined);
}

#[test]
fn a_thrown_message_keeps_all_its_text_and_a_key_keeps_its_zero_byte() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let long = "é".repeat(300);
    ctx.throw_type_error(&long);
    assert_eq!(caught_message(ctx).as_deref(), Some(long.as_str()));

    let object = Object::new(ctx).unwrap();
    object.set("a", 1).unwrap();
    assert_eq!(object.get::<Option<u32>>("a\0b").unwrap(), None);
}

#[test]
fn json_crosses_both_ways_and_a_value_without_json_gives_none() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    let value = ctx.parse_json(r#"{"a":[1,"é"],"b":null}"#).unwrap();
    assert_eq!(
        ctx.stringify_json(&value).unwrap().as_deref(),
        Some(r#"{"a":[1,"é"],"b":null}"#)
    );
    assert_eq!(ctx.stringify_json(&ctx.undefined()).unwrap(), None);

    assert!(ctx.parse_json("{").is_err());
    assert!(caught_message(ctx).is_some());
    let cycle = ctx.eval("const o = {}; o.o = o; o", "test.js").unwrap();
    assert!(ctx.stringify_json(&cycle).is_err());
    drop(ctx.catch());
}

/// Host data that holds a JavaScript object.
struct Held(kvik_engine::Persistent<Object<'static>>);

#[test]
fn userdata_is_found_by_its_type_and_drops_before_the_runtime() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    assert!(ctx.userdata::<u32>().is_none());

    ctx.set_userdata(7_u32);
    ctx.set_userdata(8_u32);
    ctx.set_userdata(Held(kvik_engine::Persistent::save(&Object::new(ctx).unwrap())));

    assert_eq!(ctx.userdata::<u32>().as_deref(), Some(&8));
    assert!(ctx.userdata::<Held>().unwrap().0.restore(ctx).as_value().is_object());
}

#[test]
fn an_interrupt_throws_an_uncatchable_error() {
    let engine = Engine::new(STACK).unwrap();
    engine.set_interrupt(|| true);
    let ctx = engine.ctx();

    assert!(ctx.eval("try { for (;;) {} } catch { 'caught' }", "test.js").is_err());
    let error = ctx.catch();
    assert!(error.is_uncatchable());
    assert!(!ctx.eval("new Error('plain')", "test.js").unwrap().is_uncatchable());
}
