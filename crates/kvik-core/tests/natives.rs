//! The general native module exports what it declares.
#![cfg(feature = "testing")]

#[tokio::test(flavor = "local")]
async fn the_general_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-natives").await;
    kvik_core::testing::assert_native_declaration(
        &runtime,
        kvik_core::native::GENERAL,
        include_str!("../types/native.d.ts"),
    )
    .await;
}
