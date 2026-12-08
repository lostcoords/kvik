//! The state of a promise for `inspect`: `promiseState(promise)` gives `{ state, value }`. The read of a rejected
//! promise leaves it unhandled, as in Node, so its fault still comes.

use kvik_core::engine::{Ctx, Function, Object, Promise, PromiseState, Thrown};

/// Add `promiseState` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "promiseState",
        Function::new(ctx, "promiseState", 1, |ctx, args| {
            let promise = args.get::<Promise<'_>>(0)?;
            let state = Object::new(ctx)?;
            let name = match promise.state() {
                PromiseState::Pending => "pending",
                PromiseState::Fulfilled => "fulfilled",
                PromiseState::Rejected => "rejected",
            };
            state.set("state", name)?;
            if promise.state() != PromiseState::Pending {
                state.set("value", promise.result())?;
            }
            Ok(state.into_value())
        })?,
    )
}
