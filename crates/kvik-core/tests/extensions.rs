//! The install of an extension: its native module loads at its first import, and a runtime takes it once.
#![cfg(feature = "testing")]

use kvik_core::engine::{Ctx, Function, Object, Thrown};
use kvik_core::{BakedModules, Extension};

/// Add `answer()` to `object`.
fn answer<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "answer",
        Function::new(ctx, "answer", 0, |ctx, _args| {
            kvik_core::engine::IntoJs::into_js(42, ctx)
        })?,
    )
}

/// An extension with no baked modules and the native module `native` of `answer`.
fn extension(native: &'static str) -> Extension {
    Extension {
        modules: BakedModules::default(),
        native,
        groups: &[answer],
        globals: None,
    }
}

#[tokio::test(flavor = "local")]
async fn a_native_module_loads_at_its_import() {
    let runtime = kvik_core::testing::runtime("extensions-import");
    runtime.install(&extension("test:native")).await.unwrap();

    let answer = runtime
        .settle(
            |ctx| ctx.import("test:native"),
            |ctx, namespace| {
                let namespace = namespace.as_object().ok_or(kvik_core::Error::Stopped)?;
                let answer: Function<'_> = kvik_core::error::caught(ctx, namespace.get("answer"))?;
                kvik_core::error::caught(ctx, answer.call(&[])).map(|value| value.as_number())
            },
        )
        .await
        .unwrap();

    assert_eq!(answer, Some(42.0));
}

#[tokio::test(flavor = "local")]
#[should_panic(expected = "two tables give the built-in module test:base")]
async fn a_second_install_of_an_extension_panics() {
    let runtime = kvik_core::testing::runtime("extensions-twice");
    runtime.install(&extension("test:base")).await.unwrap();
    runtime.install(&extension("test:base")).await.unwrap();
}
