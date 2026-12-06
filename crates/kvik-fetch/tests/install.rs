//! The install of `fetch`: its native module exports what it declares, and the globals exist only after it.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::Arc;

/// A client with the user agent of the tests.
fn client() -> Arc<kvik_http::Client> {
    Arc::new(kvik_http::Client::new(kvik_http::http::HeaderValue::from_static(
        "kvik-fetch-tests",
    )))
}

/// The `typeof` of each global of `fetch` in `runtime`.
fn types(runtime: &kvik_core::Runtime) -> String {
    let code = "[typeof fetch, typeof Headers, typeof Request, typeof Response].join(' ')";
    runtime
        .with(|ctx| {
            let value = kvik_core::error::caught(ctx, ctx.eval(code, "kvik:fetch/test"))?;
            kvik_core::error::caught(ctx, kvik_core::engine::FromJs::from_js(&value))
        })
        .unwrap()
}

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-fetch-natives");
    kvik_web::install(&runtime).await.unwrap();
    kvik_fetch::install(&runtime, client()).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_fetch::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}

#[tokio::test(flavor = "local")]
async fn the_install_adds_the_globals_of_fetch() {
    let runtime = kvik_core::testing::runtime("kvik-fetch-globals");
    kvik_web::install(&runtime).await.unwrap();
    assert_eq!(types(&runtime), "undefined undefined undefined undefined");

    kvik_fetch::install(&runtime, client()).await.unwrap();
    assert_eq!(types(&runtime), "function function function function");
}
