//! The native module of the process modules exports what it declares.

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik_core::testing::runtime("kvik-process-natives");
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();
    kvik_core::testing::assert_native_declaration(&runtime, kvik_process::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}
