//! The install of the web globals: its native module exports what it declares, and the globals exist only after it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

/// The `typeof` of some web globals in `runtime`.
fn types(runtime: &kvik_core::Runtime) -> String {
    let code = "[typeof console, typeof AbortController, typeof TextEncoder, typeof URL].join(' ')";
    runtime
        .with(|ctx| {
            let value = kvik_core::error::caught(ctx, ctx.eval(code, "test.js"))?;
            kvik_core::error::caught(ctx, kvik_core::engine::FromJs::from_js(&value))
        })
        .unwrap()
}

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-web-natives");
    kvik_web::install(&runtime).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_web::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}

#[tokio::test(flavor = "local")]
async fn the_install_adds_the_web_globals() {
    let runtime = kvik_core::testing::runtime("kvik-web-globals");
    assert_eq!(types(&runtime), "undefined undefined undefined undefined");

    kvik_web::install(&runtime).await.unwrap();
    assert_eq!(types(&runtime), "object function function function");
}
