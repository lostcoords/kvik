//! The general native module exports what it declares.
#![cfg(feature = "testing")]

#[tokio::test(flavor = "local")]
async fn the_general_native_module_exports_what_it_declares() {
    let runtime = kvik::testing::runtime("kvik-natives").await;
    kvik::testing::assert_native_declaration(&runtime, kvik::native::GENERAL, include_str!("../types/native.d.ts"))
        .await;
}
