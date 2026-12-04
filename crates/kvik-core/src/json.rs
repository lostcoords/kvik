//! Values that cross between Rust and JavaScript as JSON.

use rquickjs::{Ctx, FromJs, IntoJs, Value};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A value that crosses to JavaScript and back as its serde JSON.
#[derive(Debug)]
pub struct Json<T>(pub T);

impl<'js, T: Serialize> IntoJs<'js> for Json<T> {
    fn into_js(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let text = serde_json::to_string(&self.0)
            .map_err(|error| rquickjs::Error::new_into_js_message("value", "JSON", error.to_string()))?;
        ctx.json_parse(text)
    }
}

impl<'js, T: DeserializeOwned> FromJs<'js> for Json<T> {
    fn from_js(ctx: &Ctx<'js>, value: Value<'js>) -> rquickjs::Result<Self> {
        let text = ctx
            .json_stringify(value)?
            .ok_or_else(|| rquickjs::Error::new_from_js("undefined", "JSON"))?
            .to_string()?;
        serde_json::from_str(&text)
            .map(Json)
            .map_err(|error| rquickjs::Error::new_from_js_message("JSON", "value", error.to_string()))
    }
}
