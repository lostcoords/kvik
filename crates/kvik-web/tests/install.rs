//! The install of the web globals: its native module exports what it declares, and the globals exist only after it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

/// The `typeof` of some web globals in `runtime`.
async fn types(runtime: &kvik_core::Runtime) -> String {
    let code = "[typeof console, typeof AbortController, typeof TextEncoder, typeof URL].join(' ')";
    runtime
        .with(async move |ctx: rquickjs::Ctx<'_>| kvik_core::error::caught(&ctx, ctx.eval::<String, _>(code)))
        .await
        .unwrap()
}

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-web-natives").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_web::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}

#[tokio::test(flavor = "local")]
async fn the_install_adds_the_web_globals() {
    let runtime = kvik_core::testing::runtime("kvik-web-globals").await;
    assert_eq!(types(&runtime).await, "undefined undefined undefined undefined");

    kvik_web::install(&runtime).await.unwrap();
    assert_eq!(types(&runtime).await, "object function function function");
}
