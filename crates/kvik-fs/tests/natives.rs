//! The native module of `node:fs` exports what it declares.

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-fs-natives").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_fs::install(&runtime).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_fs::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}
