//! The timer globals `setTimeout`, `setInterval`, `clearTimeout`, and `clearInterval`, on the timers of the event
//! loop. A timer callback runs as a macrotask in the timers phase, in the order of the due times, then of the sets.

use std::time::Duration;

use kvik_engine::{Args, Ctx, FromJs, Function, IntoJs, Thrown, TimerId, Value};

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

/// The callback of a timer: the function of the first argument, bound to the arguments after the delay.
fn callback_of<'js>(ctx: Ctx<'js>, args: &Args<'_, 'js>) -> Result<Function<'js>, Thrown> {
    let callback: Function<'js> = args.get(0)?;
    let extra: Vec<Value<'js>> = (2..args.len()).map(|index| args.value(index)).collect();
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
        ctx.start_timer(&callback_of(ctx, args)?, delay).into_js(ctx)
    })?;
    globals.set("setTimeout", set_timeout)?;
    let set_interval = Function::new(ctx, "setInterval", 2, |ctx, args| {
        let delay = delay_of(ctx, &args.value(1))?;
        ctx.start_interval(&callback_of(ctx, args)?, delay).into_js(ctx)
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
    Ok(())
}
