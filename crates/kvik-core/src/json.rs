//! Values that cross between Rust and JavaScript as JSON.

use kvik_engine::{Ctx, FromJs, IntoJs, Thrown, Value};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A value that crosses to JavaScript and back as its serde JSON.
#[derive(Debug)]
pub struct Json<T>(pub T);

impl<'js, T: Serialize> IntoJs<'js> for Json<T> {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let text = serde_json::to_string(&self.0).map_err(|error| ctx.throw_type_error(&error.to_string()))?;
        ctx.parse_json(&text)
    }
}

impl<'js, T: DeserializeOwned> FromJs<'js> for Json<T> {
    fn from_js(value: &Value<'js>) -> Result<Self, Thrown> {
        let ctx = value.ctx();
        let text = ctx
            .stringify_json(value)?
            .ok_or_else(|| ctx.throw_type_error("expected a value with JSON, got undefined"))?;
        serde_json::from_str(&text)
            .map(Json)
            .map_err(|error| ctx.throw_type_error(&error.to_string()))
    }
}
