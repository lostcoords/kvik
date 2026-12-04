//! The state of a promise for `inspect`: `promiseState(promise)` gives `{ state, value }`. The read of a rejected
//! promise leaves it unhandled, as in Deno, so its fault still comes.

use rquickjs::promise::PromiseState;
use rquickjs::{Ctx, Function, Object, Promise, Value, qjs};

/// Add `promiseState` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    object.set(
        "promiseState",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, promise: Promise<'js>| {
            let state = Object::new(ctx.clone())?;
            let name = match promise.state() {
                PromiseState::Pending => return state.set("state", "pending").map(|()| state),
                PromiseState::Resolved => "fulfilled",
                PromiseState::Rejected => "rejected",
            };
            #[expect(
                unsafe_code,
                reason = "Promise::result of rquickjs marks a rejected promise as handled"
            )]
            // SAFETY: the promise is settled and belongs to `ctx`. `JS_PromiseResult` gives a new reference to its
            // value, and `from_raw` takes that reference.
            let value = unsafe {
                Value::from_raw(
                    ctx.clone(),
                    qjs::JS_PromiseResult(ctx.as_raw().as_ptr(), promise.as_value().as_raw()),
                )
            };
            state.set("state", name)?;
            state.set("value", value)?;
            Ok(state)
        })?,
    )
}
