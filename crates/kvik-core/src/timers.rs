//! The timer globals `setTimeout`, `setInterval`, `clearTimeout`, `clearInterval`, `setImmediate`, `clearImmediate`,
//! and `queueMicrotask`, on the event loop. A timer callback runs as a macrotask in the timers phase, in the order of
//! the due times, then of the sets. An immediate runs in the immediates phase of the next turn, after the completions.
//! Each callback runs in the async context of its set.

use std::time::Duration;

use kvik_engine::{Args, Ctx, FromJs, Function, ImmediateId, IntoJs, Object, Persistent, Thrown, TimerId, Value};

/// The longest delay. A longer delay is 1 ms, as in Node.
const LONGEST_DELAY: f64 = i32::MAX as f64;

/// The delay of the argument `value`, as Node converts it: `Number(value)` in milliseconds, and 1 ms when it is below
/// 1, past 2^31 - 1, or no number. A fraction rounds down.
fn delay_of<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Result<Duration, Thrown> {
    let milliseconds = match value.as_number() {
        Some(number) => number,
        None if value.is_undefined() => 1.0,
        None => {
            let number = ctx
                .globals()
                .get::<Function<'_>>("Number")?
                .call(std::slice::from_ref(value))?;
            number.as_number().unwrap_or(f64::NAN)
        }
    };
    let milliseconds = if (1.0..=LONGEST_DELAY).contains(&milliseconds) {
        milliseconds
    } else {
        1.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is in 1..=2^31-1"
    )]
    Ok(Duration::from_millis(milliseconds.floor() as u64))
}

/// The callback of a timer: the function of the first argument, bound to the arguments from the index `first`.
pub(crate) fn callback_of<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>, first: usize) -> Result<Function<'js>, Thrown> {
    let callback: Function<'js> = args.get(0)?;
    let extra: Vec<Value<'js>> = (first..args.len()).map(|index| args.value(index)).collect();
    if extra.is_empty() {
        return Ok(callback);
    }
    let bind: Function<'js> = callback.as_object().get("bind")?;
    let bound = bind.call_with_this(callback.as_value(), &[[ctx.undefined()].as_slice(), &extra].concat())?;
    Function::from_js(&bound)
}

/// Add the timer globals to `ctx`.
pub(crate) fn install(ctx: Ctx<'_>) -> Result<(), Thrown> {
    let globals = ctx.globals();
    let set_timeout = Function::new(ctx, "setTimeout", 2, |ctx, args| {
        let delay = delay_of(ctx, &args.value(1))?;
        ctx.start_timer(&callback_of(ctx, args, 2)?, delay).into_js(ctx)
    })?;
    globals.set("setTimeout", set_timeout)?;
    let set_interval = Function::new(ctx, "setInterval", 2, |ctx, args| {
        let delay = delay_of(ctx, &args.value(1))?;
        ctx.start_interval(&callback_of(ctx, args, 2)?, delay).into_js(ctx)
    })?;
    globals.set("setInterval", set_interval)?;
    for name in ["clearTimeout", "clearInterval"] {
        let clear = Function::new(ctx, name, 1, |ctx, args| {
            let id = args.value(0);
            if id.as_number().is_some() {
                match TimerId::from_js(&id) {
                    Ok(id) => ctx.clear_timer(id),
                    Err(Thrown { .. }) => drop(ctx.catch()),
                }
            }
            Ok(ctx.undefined())
        })?;
        globals.set(name, clear)?;
    }
    let set_immediate = Function::new(ctx, "setImmediate", 1, |ctx, args| {
        ctx.set_immediate(&callback_of(ctx, args, 1)?).into_js(ctx)
    })?;
    globals.set("setImmediate", set_immediate)?;
    let clear_immediate = Function::new(ctx, "clearImmediate", 1, |ctx, args| {
        let id = args.value(0);
        if id.as_number().is_some() {
            match ImmediateId::from_js(&id) {
                Ok(id) => ctx.clear_immediate(id),
                Err(Thrown { .. }) => drop(ctx.catch()),
            }
        }
        Ok(ctx.undefined())
    })?;
    globals.set("clearImmediate", clear_immediate)?;
    globals.set(
        "queueMicrotask",
        Function::new(ctx, "queueMicrotask", 1, queue_microtask)?,
    )
}

/// Add the natives of the event loop to `object`, the export object of the general native module: `nextTick(callback,
/// ...args)` for `process.nextTick`, `asyncContext()` and `setAsyncContext(context)` for `node:async_hooks`, and
/// `referenceTimer(id, referenced)` and `referenceImmediate(id, referenced)` for `ref` and `unref` of the timers of
/// Node.
pub(crate) fn add_loop<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    let next_tick = Function::new(ctx, "nextTick", 1, |ctx, args| {
        ctx.next_tick(&callback_of(ctx, args, 1)?);
        Ok(ctx.undefined())
    })?;
    object.set("nextTick", next_tick)?;
    let async_context = Function::new(ctx, "asyncContext", 0, |ctx, _args| {
        Ok(ctx.async_context().unwrap_or_else(|| ctx.undefined()))
    })?;
    object.set("asyncContext", async_context)?;
    let set_async_context = Function::new(ctx, "setAsyncContext", 1, |ctx, args| {
        let context = args.value(0);
        ctx.set_async_context((!context.is_undefined()).then_some(&context));
        Ok(ctx.undefined())
    })?;
    object.set("setAsyncContext", set_async_context)?;
    let reference_timer = Function::new(ctx, "referenceTimer", 2, |ctx, args| {
        ctx.reference_timer(TimerId::from_js(&args.value(0))?, args.get::<bool>(1)?);
        Ok(ctx.undefined())
    })?;
    object.set("referenceTimer", reference_timer)?;
    let reference_immediate = Function::new(ctx, "referenceImmediate", 2, |ctx, args| {
        ctx.reference_immediate(ImmediateId::from_js(&args.value(0))?, args.get::<bool>(1)?);
        Ok(ctx.undefined())
    })?;
    object.set("referenceImmediate", reference_immediate)
}

/// `queueMicrotask(callback)`: a job that runs `callback` in the async context of now.
fn queue_microtask<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>) -> Result<Value<'js>, Thrown> {
    let callback: Function<'js> = args.get(0)?;
    let Some(context) = ctx.async_context() else {
        ctx.enqueue_job(&callback)?;
        return Ok(ctx.undefined());
    };
    let (callback, context) = (Persistent::save(&callback), Persistent::save(&context));
    let job = Function::new(ctx, "queueMicrotask", 0, move |ctx, _args| {
        let callback = Function::from_js(&callback.restore(ctx))?;
        let previous = ctx.async_context();
        ctx.set_async_context(Some(&context.restore(ctx)));
        let result = callback.call(&[]);
        ctx.set_async_context(previous.as_ref());
        result
    })?;
    ctx.enqueue_job(&job)?;
    Ok(ctx.undefined())
}
