//! The values that Rust and JavaScript share: bytes, promises, persistents, and classes. A debug build of QuickJS
//! asserts at the drop of the engine that no object is left, so each test here also fails on a leak or a double free.

#![expect(
    unsafe_code,
    reason = "the counting allocator of the test binary implements an unsafe trait"
)]
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "the helpers of a test check by panicking, as the tests do"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kvik_engine::{
    Args, Class, Ctx, Engine, EngineError, Function, Instance, Int32Array, IntoJs, JobResult, Object, Persistent,
    Promise, PromiseState, Result, Str, Tracer, Uint8Array, Value,
};

/// The size of the vec that the test of the lifetime of a vec gives to JavaScript.
const LIVE: usize = 12_345;

/// The size of a vec that no buffer can hold.
const TOO_LONG: usize = 1 << 31;

/// How many allocations of [`LIVE`] and [`TOO_LONG`] bytes were freed.
static FREED: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

/// The system allocator, which counts the frees of the sizes [`LIVE`] and [`TOO_LONG`]: it shows when Rust frees the
/// allocation of a `Vec` that JavaScript holds.
struct Counting;

// SAFETY: each method gives its work to the system allocator, and only reads the layout.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller gives a valid layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller gives a valid layout.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        match layout.size() {
            LIVE => FREED[0].fetch_add(1, Ordering::SeqCst),
            TOO_LONG => FREED[1].fetch_add(1, Ordering::SeqCst),
            _ => 0,
        };
        // SAFETY: the caller gives a block of this allocator with its layout.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The engine of a test.
fn engine() -> Engine {
    Engine::new(1 << 20).unwrap()
}

/// The text of the string `value`.
fn text(value: &Value<'_>) -> String {
    Str::of(value).unwrap().to_string_lossy().into_owned()
}

/// The message of the exception that waits in `ctx`.
fn caught_message(ctx: Ctx<'_>) -> String {
    Object::from_value(ctx.catch())
        .unwrap()
        .get::<String>("message")
        .unwrap()
}

/// Run the jobs of the engine until none waits.
fn run_jobs(engine: &Engine) {
    loop {
        match engine.run_job() {
            JobResult::Idle => break,
            JobResult::Ran => {}
            JobResult::Threw(_) => panic!("a job threw"),
        }
    }
}

/// Whether `kept.restore(ctx)` panics.
fn restore_panics(kept: &Persistent, ctx: Ctx<'_>) -> bool {
    catch_unwind(AssertUnwindSafe(|| kept.restore(ctx).type_of())).is_err()
}

#[test]
fn a_vec_lives_inside_the_array_until_the_last_owner_dies() {
    let engine = engine();
    let ctx = engine.ctx();
    let bytes = (0..LIVE).map(|index| u8::try_from(index % 251).unwrap()).collect();

    let array = Uint8Array::from_vec(ctx, bytes).unwrap();
    ctx.globals().set("bytes", array.clone()).unwrap();
    let right = ctx
        .eval(
            "bytes.length === 12345 && bytes[0] === 0 && bytes[250] === 250 && bytes[251] === 0 && bytes[12344] === 12344 % 251",
            "test.js",
        )
        .unwrap();
    assert_eq!(right.as_bool(), Some(true));

    let moved = ctx
        .eval(
            "globalThis.moved = bytes.buffer.transfer(); bytes.buffer.detached",
            "test.js",
        )
        .unwrap();
    assert_eq!(moved.as_bool(), Some(true));
    assert!(array.to_vec().is_err());
    assert!(caught_message(ctx).contains("detached"));

    assert!(ctx.eval("moved.transfer(10)", "test.js").is_err());
    assert_eq!(caught_message(ctx), "out of memory");
    let intact = ctx
        .eval(
            "moved.byteLength === 12345 && new Uint8Array(moved)[251] === 0",
            "test.js",
        )
        .unwrap();
    assert_eq!(intact.as_bool(), Some(true));

    drop(array);
    ctx.eval("delete globalThis.bytes", "test.js").unwrap();
    assert_eq!(FREED[0].load(Ordering::SeqCst), 0);
    ctx.eval("delete globalThis.moved", "test.js").unwrap();
    assert_eq!(FREED[0].load(Ordering::SeqCst), 1);
}

#[test]
fn a_vec_too_long_for_a_buffer_throws_and_is_freed_once() {
    let engine = engine();
    let ctx = engine.ctx();

    assert!(Uint8Array::from_vec(ctx, vec![0; TOO_LONG]).is_err());
    assert_eq!(caught_message(ctx), "invalid array buffer length");
    assert_eq!(FREED[1].load(Ordering::SeqCst), 1);
}

#[test]
fn reading_bytes_copies_them_and_a_detached_buffer_fails() {
    let engine = engine();
    let ctx = engine.ctx();

    let view = Uint8Array::from_value(
        ctx.eval("new Uint8Array([1, 2, 3, 4, 5]).subarray(1, 4)", "test.js")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(view.to_vec().unwrap(), [2, 3, 4]);

    let copy = Uint8Array::copy_from(ctx, &[1, 2, 3]).unwrap();
    ctx.globals().set("copy", copy.clone()).unwrap();
    ctx.eval("copy[0] = 9", "test.js").unwrap();
    assert_eq!(copy.to_vec().unwrap(), [9, 2, 3]);

    assert_eq!(Uint8Array::from_vec(ctx, Vec::new()).unwrap().to_vec().unwrap(), []);

    ctx.eval("copy.buffer.transfer()", "test.js").unwrap();
    assert!(copy.to_vec().is_err());
    assert!(caught_message(ctx).contains("detached"));
}

#[test]
fn only_a_uint8_array_converts_to_one() {
    let engine = engine();
    let ctx = engine.ctx();
    let object = Object::from_value(
        ctx.eval(
            "({ plain: new Uint8Array(1), sub: new (class Bytes extends Uint8Array {})(1), clamped: new Uint8ClampedArray(1), \
             signed: new Int8Array(1), buffer: new ArrayBuffer(1), list: [1] })",
            "test.js",
        )
        .unwrap(),
    )
    .unwrap();

    assert!(object.get::<Uint8Array<'_>>("plain").is_ok());
    assert!(object.get::<Uint8Array<'_>>("sub").is_ok());
    for key in ["clamped", "signed", "buffer", "list"] {
        assert!(object.get::<Uint8Array<'_>>(key).is_err(), "{key}");
        assert!(caught_message(ctx).starts_with("expected a Uint8Array, got "), "{key}");
    }
}

#[test]
fn numbers_copy_into_an_int32_array() {
    let engine = engine();
    let ctx = engine.ctx();
    ctx.globals()
        .set("numbers", Int32Array::copy_from(ctx, &[1, -2, 300_000]).unwrap())
        .unwrap();
    let right = ctx
        .eval(
            "numbers instanceof Int32Array && numbers.length === 3 && numbers[1] === -2 && numbers[2] === 300000",
            "test.js",
        )
        .unwrap();
    assert_eq!(right.as_bool(), Some(true));
}

#[test]
fn a_promise_settles_for_rust() {
    let engine = engine();

    let (fulfilled, resolvers) = Promise::new(engine.ctx()).unwrap();
    assert_eq!(fulfilled.state(), PromiseState::Pending);
    assert!(fulfilled.result().is_undefined());
    resolvers.resolve("done").unwrap();
    assert_eq!(fulfilled.state(), PromiseState::Fulfilled);
    assert_eq!(text(&fulfilled.result()), "done");

    let (rejected, resolvers) = Promise::new(engine.ctx()).unwrap();
    resolvers.reject("broken").unwrap();
    assert_eq!(rejected.state(), PromiseState::Rejected);
    assert_eq!(text(&rejected.result()), "broken");
}

#[test]
fn the_first_settle_wins_and_the_script_sees_it() {
    let engine = engine();
    let ctx = engine.ctx();
    let (promise, resolvers) = Promise::new(ctx).unwrap();
    ctx.globals().set("promise", promise.clone()).unwrap();
    ctx.eval(
        "globalThis.count = 0; promise.then(() => count++, () => count += 100)",
        "test.js",
    )
    .unwrap();

    resolvers.resolve(1).unwrap();
    resolvers.resolve(2).unwrap();
    resolvers.reject("late").unwrap();
    run_jobs(&engine);

    assert_eq!(promise.state(), PromiseState::Fulfilled);
    assert_eq!(promise.result().as_number(), Some(1.0));
    assert_eq!(ctx.eval("count", "test.js").unwrap().as_number(), Some(1.0));
}

#[test]
fn resolving_with_a_promise_follows_it() {
    let engine = engine();
    let ctx = engine.ctx();
    let (outer, outer_resolvers) = Promise::new(ctx).unwrap();
    let (inner, inner_resolvers) = Promise::new(ctx).unwrap();

    outer_resolvers.resolve(inner).unwrap();
    run_jobs(&engine);
    assert_eq!(outer.state(), PromiseState::Pending);

    inner_resolvers.resolve("inner").unwrap();
    run_jobs(&engine);
    assert_eq!(outer.state(), PromiseState::Fulfilled);
    assert_eq!(text(&outer.result()), "inner");

    assert!(Promise::from_value(ctx.eval("({ then() {} })", "test.js").unwrap()).is_none());
    assert!(Promise::from_value(ctx.eval("Promise.resolve(1)", "test.js").unwrap()).is_some());
}

#[test]
fn a_persistent_keeps_its_object_alive_until_the_last_one_drops() {
    let drops = Rc::new(Cell::new(0));
    let engine = engine();
    let ctx = engine.ctx();

    let instance = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    let kept = Persistent::save(&instance);
    let cloned = kept.clone();
    drop(instance);
    drop(kept.clone());
    engine.run_gc();
    assert_eq!(drops.get(), 0);
    assert!(kept.restore(ctx).as_value().is_same(cloned.restore(ctx).as_value()));
    assert!(Instance::<Counted>::from_value(cloned.restore(ctx).into_value()).is_some());

    drop(kept);
    engine.run_gc();
    assert_eq!(drops.get(), 0);
    drop(cloned);
    assert_eq!(drops.get(), 1);
}

#[test]
fn a_thread_has_one_live_engine_at_a_time() {
    let first = engine();
    assert_eq!(Engine::new(1 << 20).unwrap_err(), EngineError::ThreadTaken);
    std::thread::spawn(|| drop(engine())).join().unwrap();
    drop(first);
    drop(engine());
}

#[test]
fn a_persistent_that_outlives_its_engine_frees_nothing() {
    let first = engine();
    let kept = Persistent::save(&first.ctx().eval("'a' + 'b'.repeat(100)", "test.js").unwrap());
    assert!(format!("{kept:?}").contains("alive: true"));
    drop(first);
    assert!(format!("{kept:?}").contains("alive: false"));

    let second = engine();
    let live = Persistent::save(&second.ctx().eval("({})", "test.js").unwrap());
    let copy = kept.clone();
    assert!(format!("{live:?}").contains("alive: true"));
    assert!(format!("{copy:?}").contains("alive: false"));
    assert!(restore_panics(&copy, second.ctx()));
    drop((kept, copy));
}

/// The slot of the persistent that a [`Holder`] keeps.
type Target = Rc<RefCell<Option<Persistent<Object<'static>>>>>;

/// Holds the persistent of an object, and traces it or not.
struct Holder {
    target: Target,
    traced: bool,
    _counted: Counted,
}

impl Class for Holder {
    const NAME: &'static str = "Holder";

    fn trace(&self, tracer: &mut Tracer) {
        if self.traced
            && let Ok(target) = self.target.try_borrow()
            && let Some(target) = target.as_ref()
        {
            #[expect(unsafe_code, reason = "a class marks the persistent that it owns")]
            // SAFETY: the holder owns its target, and marks it once.
            unsafe {
                target.trace(tracer);
            }
        }
    }
}

/// Make a cycle: an object that holds an instance of `Holder`, which holds the object in a persistent. Forget both
/// handles, and give the count of the drops of the holder and the persistent that the holder keeps.
fn forget_a_cycle(engine: &Engine, traced: bool) -> (Rc<Cell<u32>>, Target) {
    let drops = Rc::new(Cell::new(0));
    let target = Rc::new(RefCell::new(None));
    let ctx = engine.ctx();
    let holder = Instance::new(
        ctx,
        Holder {
            target: Rc::clone(&target),
            traced,
            _counted: Counted(Rc::clone(&drops)),
        },
    )
    .unwrap();
    let object = Object::new(ctx).unwrap();
    object.set("holder", holder).unwrap();
    *target.borrow_mut() = Some(Persistent::save(&object));
    (drops, target)
}

#[test]
fn a_cycle_through_a_traced_persistent_is_collected() {
    let engine = engine();
    let (drops, target) = forget_a_cycle(&engine, true);
    drop(target);
    engine.run_gc();
    assert_eq!(drops.get(), 1);
}

#[test]
fn a_cycle_through_an_untraced_persistent_leaks_until_the_persistent_drops() {
    let engine = engine();
    let (drops, target) = forget_a_cycle(&engine, false);
    engine.run_gc();
    assert_eq!(drops.get(), 0);
    drop(target.borrow_mut().take());
    assert_eq!(drops.get(), 1);
}

/// Counts its drops.
struct Counted(Rc<Cell<u32>>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

impl Class for Counted {
    const NAME: &'static str = "Counted";
}

#[test]
fn a_class_finalizer_drops_its_data_with_the_object() {
    let drops = Rc::new(Cell::new(0));
    let engine = engine();
    let ctx = engine.ctx();

    let instance = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    ctx.globals().set("counted", instance.clone()).unwrap();
    assert!(Rc::ptr_eq(&instance.data().0, &drops));
    drop(instance);
    assert_eq!(drops.get(), 0);
    ctx.eval("delete globalThis.counted", "test.js").unwrap();
    assert_eq!(drops.get(), 1);

    let cyclic = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    ctx.globals().set("cyclic", cyclic).unwrap();
    ctx.eval(
        "globalThis.loop = { self: null, held: cyclic }; loop.self = loop; delete globalThis.cyclic; delete globalThis.loop",
        "test.js",
    )
    .unwrap();
    assert_eq!(drops.get(), 1);
    engine.run_gc();
    assert_eq!(drops.get(), 2);
}

/// A counter that a native bumps.
struct Counter(Cell<u32>);

impl Class for Counter {
    const NAME: &'static str = "Counter";
}

/// A class that is no [`Counter`].
struct Other;

impl Class for Other {
    const NAME: &'static str = "Other";
}

/// Add one to the counter in the first argument, and give its count.
fn bump<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>) -> Result<Value<'js>> {
    let counter = args.get::<Instance<'js, Counter>>(0)?;
    counter.data().0.set(counter.data().0.get() + 1);
    counter.data().0.get().into_js(ctx)
}

#[test]
fn a_native_takes_an_instance_and_refuses_another_class() {
    let engine = engine();
    let ctx = engine.ctx();
    ctx.globals()
        .set("bump", Function::new(ctx, "bump", 1, bump).unwrap())
        .unwrap();
    ctx.globals()
        .set("counter", Instance::new(ctx, Counter(Cell::new(0))).unwrap())
        .unwrap();
    ctx.globals().set("other", Instance::new(ctx, Other).unwrap()).unwrap();

    let counts = ctx
        .eval("bump(counter); bump(counter); bump(counter)", "test.js")
        .unwrap();
    assert_eq!(counts.as_number(), Some(3.0));
    let refused = ctx
        .eval(
            "const take = (value) => { try { bump(value); return 'taken' } catch (error) { return error.message } }; \
             [take(other), take({}), take(1)].join('|')",
            "test.js",
        )
        .unwrap();
    assert_eq!(
        text(&refused),
        "expected a Counter, got object|expected a Counter, got object|expected a Counter, got number"
    );
}

#[test]
fn each_engine_registers_the_class_it_uses() {
    let drops = Rc::new(Cell::new(0));
    let first = engine();
    drop(Instance::new(first.ctx(), Other).unwrap());
    let in_first = Instance::new(first.ctx(), Counted(Rc::clone(&drops))).unwrap();
    assert!(Instance::<Counted>::from_value(in_first.clone().into_value()).is_some());
    drop(in_first);
    drop(first);
    assert_eq!(drops.get(), 1);

    let second = engine();
    let plain = Object::new(second.ctx()).unwrap().into_value();
    assert!(
        Instance::<Counted>::from_value(plain).is_none(),
        "a class that the engine has not registered yet has no instance"
    );
    let in_second = Instance::new(second.ctx(), Counted(Rc::clone(&drops))).unwrap();
    assert!(Instance::<Other>::from_value(in_second.clone().into_value()).is_none());
    assert!(Instance::<Counted>::from_value(in_second.into_value()).is_some());
    drop(second);
    assert_eq!(drops.get(), 2);
}

#[test]
fn an_instance_has_the_methods_of_an_object() {
    let engine = engine();
    let ctx = engine.ctx();
    let instance = Instance::new(ctx, Counter(Cell::new(0))).unwrap();
    ctx.globals().set("instance", instance).unwrap();
    let text = ctx.eval("String(instance)", "test.js").unwrap();
    assert_eq!(Str::of(&text).unwrap().to_string_lossy(), "[object Object]");
}
