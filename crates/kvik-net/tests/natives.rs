//! The native module of `kvik:net` exports what it declares.

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-net-natives").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_net::install(&runtime).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_net::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}
