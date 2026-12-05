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
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kvik_engine::{
    Args, ArrayBuffer, Class, Ctx, Engine, Function, Instance, Int32Array, IntoJs, JobResult, Object, Persistent,
    Promise, PromiseState, Result, Str, Tracer, Uint8Array, Value,
};

const STACK: usize = 1 << 20;

/// The sizes of allocation whose frees the test allocator counts: one size for each test that reads the count.
const COUNTED: [usize; 4] = [12_345, 12_346, 12_347, 1 << 31];

/// How many allocations of each size of [`COUNTED`] were freed.
static FREED: [AtomicUsize; 4] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];

/// The system allocator, which counts the frees of the sizes of [`COUNTED`]: it shows when Rust frees the allocation
/// of a `Vec` that JavaScript holds.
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
        if let Some(index) = COUNTED.iter().position(|&size| size == layout.size()) {
            FREED[index].fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: the caller gives a block of this allocator with its layout.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// How many allocations of `size` were freed. `size` is in [`COUNTED`].
fn freed(size: usize) -> usize {
    let index = COUNTED.iter().position(|&counted| counted == size).unwrap();
    FREED[index].load(Ordering::SeqCst)
}

/// The text of the string `value`.
fn text(value: &Value<'_>) -> String {
    Str::of(value).unwrap().to_string_lossy()
}

/// The message of the exception that waits in `ctx`.
fn caught_message(ctx: Ctx<'_>) -> String {
    Object::from_value(ctx.catch())
        .unwrap()
        .get::<String>("message")
        .unwrap()
}

/// Make `promise` the global `name`, and log how it settles.
fn watch<'js>(ctx: Ctx<'js>, name: &str, promise: &Promise<'js>) {
    ctx.globals().set(name, promise.clone()).unwrap();
    ctx.eval(
        &format!(
            "{name}.then((value) => log.push('{name} fulfilled ' + value), (reason) => log.push('{name} rejected ' + reason))"
        ),
        "test.js",
    )
    .unwrap();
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

#[test]
fn a_vec_lives_inside_the_array_until_the_array_dies() {
    const SIZE: usize = 12_345;
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let mut bytes = vec![0_u8; SIZE];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::try_from(index % 251).unwrap();
    }

    let array = Uint8Array::from_vec(ctx, bytes).unwrap();
    ctx.globals().set("bytes", array.clone()).unwrap();
    let right = ctx
        .eval(
            "bytes.length === 12345 && bytes[0] === 0 && bytes[250] === 250 && bytes[251] === 0 && bytes[12344] === 12344 % 251",
            "test.js",
        )
        .unwrap();
    assert_eq!(right.as_bool(), Some(true));
    assert_eq!(freed(SIZE), 0);

    drop(array);
    assert_eq!(freed(SIZE), 0);
    ctx.eval("delete globalThis.bytes", "test.js").unwrap();
    assert_eq!(freed(SIZE), 1);
}

#[test]
fn a_moved_buffer_keeps_one_owner_and_a_resize_is_refused() {
    const SIZE: usize = 12_346;
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    let buffer = ArrayBuffer::from_vec(ctx, vec![7; SIZE]).unwrap();
    ctx.globals().set("buffer", buffer.clone()).unwrap();
    let moved = ctx
        .eval(
            "globalThis.moved = buffer.transfer(); buffer.detached && moved.byteLength === 12346",
            "test.js",
        )
        .unwrap();
    assert_eq!(moved.as_bool(), Some(true));
    assert!(buffer.len().is_err());
    assert_eq!(caught_message(ctx), "ArrayBuffer is detached");
    assert_eq!(freed(SIZE), 0);

    assert!(ctx.eval("moved.transfer(10)", "test.js").is_err());
    assert_eq!(caught_message(ctx), "out of memory");
    let intact = ctx
        .eval("new Uint8Array(moved).every((byte) => byte === 7)", "test.js")
        .unwrap();
    assert_eq!(intact.as_bool(), Some(true));
    assert_eq!(freed(SIZE), 0);

    drop(buffer);
    ctx.eval("delete globalThis.buffer; delete globalThis.moved", "test.js")
        .unwrap();
    assert_eq!(freed(SIZE), 1);
}

#[test]
fn a_vec_too_long_for_a_buffer_throws_and_is_freed_once() {
    const SIZE: usize = 1 << 31;
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    assert!(Uint8Array::from_vec(ctx, vec![0; SIZE]).is_err());
    assert_eq!(caught_message(ctx), "invalid array buffer length");
    assert_eq!(freed(SIZE), 1);
}

#[test]
fn reading_bytes_copies_them_and_a_detached_buffer_fails() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    let view = Uint8Array::from_value(
        ctx.eval("new Uint8Array([1, 2, 3, 4, 5]).subarray(1, 4)", "test.js")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(view.len().unwrap(), 3);
    assert_eq!(view.to_vec().unwrap(), [2, 3, 4]);

    let copy = Uint8Array::copy_from(ctx, &[1, 2, 3]).unwrap();
    ctx.globals().set("copy", copy.clone()).unwrap();
    ctx.eval("copy[0] = 9", "test.js").unwrap();
    assert_eq!(copy.to_vec().unwrap(), [9, 2, 3]);

    let empty = Uint8Array::from_vec(ctx, Vec::new()).unwrap();
    assert!(empty.is_empty().unwrap());
    assert_eq!(empty.to_vec().unwrap(), []);

    ctx.eval("copy.buffer.transfer()", "test.js").unwrap();
    assert!(copy.to_vec().is_err());
    assert!(caught_message(ctx).contains("detached"));
    assert!(copy.len().is_err());
    ctx.catch();

    let buffer = ArrayBuffer::copy_from(ctx, &[1, 2, 3]).unwrap();
    assert_eq!(buffer.len().unwrap(), 3);
    assert_eq!(buffer.to_vec().unwrap(), [1, 2, 3]);
    buffer.detach();
    assert!(buffer.to_vec().is_err());
    assert_eq!(caught_message(ctx), "ArrayBuffer is detached");
}

#[test]
fn only_a_uint8_array_converts_to_one() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let object = Object::from_value(
        ctx.eval(
            "({ plain: new Uint8Array(1), sub: new (class Bytes extends Uint8Array {})(1), clamped: new Uint8ClampedArray(1), \
             signed: new Int8Array(1), buffer: new ArrayBuffer(1), shared: new SharedArrayBuffer(1), list: [1] })",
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
    assert!(object.get::<ArrayBuffer<'_>>("buffer").is_ok());
    for key in ["plain", "shared"] {
        assert!(object.get::<ArrayBuffer<'_>>(key).is_err(), "{key}");
        assert!(
            caught_message(ctx).starts_with("expected an ArrayBuffer, got "),
            "{key}"
        );
    }
}

#[test]
fn numbers_copy_into_an_int32_array() {
    let engine = Engine::new(STACK).unwrap();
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
fn a_promise_settles_for_the_script_and_for_rust() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    ctx.eval("globalThis.log = []", "test.js").unwrap();

    let (fulfilled, resolvers) = Promise::new(ctx).unwrap();
    watch(ctx, "fulfilled", &fulfilled);
    assert_eq!(fulfilled.state(), PromiseState::Pending);
    assert!(fulfilled.result().is_undefined());
    resolvers.resolve("done").unwrap();
    assert_eq!(fulfilled.state(), PromiseState::Fulfilled);
    assert_eq!(text(&fulfilled.result()), "done");

    let (rejected, resolvers) = Promise::new(ctx).unwrap();
    watch(ctx, "rejected", &rejected);
    resolvers.reject("broken").unwrap();
    assert_eq!(rejected.state(), PromiseState::Rejected);
    assert_eq!(text(&rejected.result()), "broken");

    run_jobs(&engine);
    let log = ctx.eval("log.join(', ')", "test.js").unwrap();
    assert_eq!(text(&log), "fulfilled fulfilled done, rejected rejected broken");
}

#[test]
fn the_first_settle_wins_and_a_later_one_is_harmless() {
    let engine = Engine::new(STACK).unwrap();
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
    let engine = Engine::new(STACK).unwrap();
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
fn a_persistent_gives_back_the_same_value_and_keeps_it_alive() {
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();
    let function = Function::from_value(
        ctx.eval("(() => { let calls = 0; return () => ++calls })()", "test.js")
            .unwrap(),
    )
    .unwrap();
    let kept = Persistent::save(&function);
    let cloned = kept.clone();
    drop(function);
    engine.run_gc();

    let again = Function::from_value(kept.restore(ctx)).unwrap();
    assert_eq!(again.call(&[]).unwrap().as_number(), Some(1.0));
    let other = Function::from_value(cloned.restore(ctx)).unwrap();
    assert_eq!(other.call(&[]).unwrap().as_number(), Some(2.0));
    assert!(again.is_same(&other));
}

#[test]
fn a_persistent_holds_an_object_until_it_drops() {
    let drops = Rc::new(Cell::new(0));
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    let instance = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    let kept = Persistent::save(&instance);
    let cloned = kept.clone();
    drop(instance);
    engine.run_gc();
    assert_eq!(drops.get(), 0);
    drop(kept);
    engine.run_gc();
    assert_eq!(drops.get(), 0);
    drop(cloned);
    assert_eq!(drops.get(), 1);
}

#[test]
fn a_persistent_restores_only_in_its_own_engine() {
    let first = Engine::new(STACK).unwrap();
    let second = Engine::new(STACK).unwrap();
    let kept = Persistent::save(&first.ctx().eval("({})", "test.js").unwrap());

    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| kept.restore(second.ctx()).type_of()));
    assert!(restored.is_err());
    assert!(kept.restore(first.ctx()).is_object());
}

#[test]
fn a_persistent_that_outlives_its_engine_frees_nothing() {
    let first = Engine::new(STACK).unwrap();
    let kept = Persistent::save(&first.ctx().eval("'a' + 'b'.repeat(100)", "test.js").unwrap());
    let cloned = kept.clone();
    assert!(format!("{kept:?}").contains("alive: true"));
    drop(first);
    assert!(format!("{kept:?}").contains("alive: false"));

    let second = Engine::new(STACK).unwrap();
    let live = Persistent::save(&second.ctx().eval("({})", "test.js").unwrap());
    let copy = kept.clone();
    assert!(format!("{live:?}").contains("alive: true"));
    assert!(format!("{copy:?}").contains("alive: false"));
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| copy.restore(second.ctx()).type_of())).is_err());
    drop((kept, cloned, copy));
    drop(live);
}

/// Run the test `name` again in a child process with `KVIK_CHILD` set, and check how the child ends. A debug build of
/// QuickJS aborts at a leak with the failed assert in its message, and a release build does not check, so the child
/// ends well there.
fn run_child(name: &str) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env("KVIK_CHILD", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if cfg!(debug_assertions) {
        assert!(!output.status.success(), "the child must abort: {stderr}");
        assert!(stderr.contains("gc_obj_list"), "the abort is no leak report: {stderr}");
    } else {
        assert!(output.status.success(), "{stderr}");
    }
}

/// Whether this process is the child of [`run_child`].
fn is_child() -> bool {
    std::env::var_os("KVIK_CHILD").is_some()
}

#[test]
fn a_persistent_object_that_outlives_the_engine_is_reported_as_a_leak() {
    if !is_child() {
        return run_child("a_persistent_object_that_outlives_the_engine_is_reported_as_a_leak");
    }
    let engine = Engine::new(STACK).unwrap();
    let kept = Persistent::save(&engine.ctx().eval("({})", "test.js").unwrap());
    drop(engine);
    drop(kept);
}

/// Holds the persistent of an object, and does or does not trace it.
struct Holder<const TRACED: bool> {
    target: RefCell<Option<Persistent>>,
    _counted: Counted,
}

impl Class for Holder<true> {
    const NAME: &'static str = "TracedHolder";

    fn trace(&self, tracer: &mut Tracer) {
        if let Ok(target) = self.target.try_borrow()
            && let Some(target) = target.as_ref()
        {
            target.trace(tracer);
        }
    }
}

impl Class for Holder<false> {
    const NAME: &'static str = "UntracedHolder";
}

/// Make a cycle: an object that holds an instance of `Holder`, which holds the object in a persistent. Then forget
/// both handles, and give the count of the drops of the holder after a collection.
fn collect_a_cycle<const TRACED: bool>(engine: &Engine) -> u32
where
    Holder<TRACED>: Class,
{
    let drops = Rc::new(Cell::new(0));
    let ctx = engine.ctx();
    let holder = Instance::new(
        ctx,
        Holder::<TRACED> {
            target: RefCell::new(None),
            _counted: Counted(Rc::clone(&drops)),
        },
    )
    .unwrap();
    let object = Object::new(ctx).unwrap();
    object.set("holder", holder.clone()).unwrap();
    *holder.get().target.borrow_mut() = Some(Persistent::save(&object));
    drop(holder);
    drop(object);
    engine.run_gc();
    drops.get()
}

#[test]
fn a_cycle_through_a_traced_persistent_is_collected() {
    let engine = Engine::new(STACK).unwrap();
    assert_eq!(collect_a_cycle::<true>(&engine), 1);
}

#[test]
fn a_cycle_through_an_untraced_persistent_is_reported_as_a_leak() {
    if !is_child() {
        return run_child("a_cycle_through_an_untraced_persistent_is_reported_as_a_leak");
    }
    let engine = Engine::new(STACK).unwrap();
    assert_eq!(collect_a_cycle::<false>(&engine), 0);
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
    let engine = Engine::new(STACK).unwrap();
    let ctx = engine.ctx();

    let instance = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    ctx.globals().set("counted", instance.clone()).unwrap();
    assert!(Rc::ptr_eq(&instance.get().0, &drops));
    drop(instance);
    assert_eq!(drops.get(), 0);
    ctx.eval("delete globalThis.counted", "test.js").unwrap();
    assert_eq!(drops.get(), 1);

    let cyclic = Instance::new(ctx, Counted(Rc::clone(&drops))).unwrap();
    ctx.globals().set("cyclic", cyclic.clone()).unwrap();
    drop(cyclic);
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
    counter.get().0.set(counter.get().0.get() + 1);
    counter.get().0.get().into_js(ctx)
}

#[test]
fn a_native_takes_an_instance_and_refuses_another_class() {
    let engine = Engine::new(STACK).unwrap();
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
        "expected a Counter, got Object|expected a Counter, got Object|expected a Counter, got Number"
    );
}

#[test]
fn each_engine_registers_the_class_it_uses() {
    let drops = Rc::new(Cell::new(0));
    let first = Engine::new(STACK).unwrap();
    let second = Engine::new(STACK).unwrap();
    let in_first = Instance::new(first.ctx(), Counted(Rc::clone(&drops))).unwrap();
    let in_second = Instance::new(second.ctx(), Counted(Rc::clone(&drops))).unwrap();
    assert!(Instance::<Counted>::from_value(in_second.clone().into_object().into_value()).is_some());
    drop((in_first, in_second));
    assert_eq!(drops.get(), 2);

    std::thread::spawn(|| {
        let engine = Engine::new(STACK).unwrap();
        let instance = Instance::new(engine.ctx(), Other).unwrap();
        assert!(Instance::<Other>::from_value(instance.into_object().into_value()).is_some());
    })
    .join()
    .unwrap();
}
