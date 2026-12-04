//! The general native module exports what it declares. The declaration names the natives of each feature, so the test
//! needs each one.
#![cfg(all(feature = "fetch", feature = "net", feature = "process", feature = "testing"))]

#[tokio::test(flavor = "local")]
async fn the_general_native_module_exports_what_it_declares() {
    let runtime = kvik::testing::runtime("kvik-natives").await;
    kvik::testing::assert_native_declaration(&runtime, kvik::native::GENERAL, include_str!("../types/native.d.ts"))
        .await;
}
