//! The native module of `kvik:process` exports what it declares.

#[tokio::test(flavor = "local")]
async fn the_native_module_exports_what_it_declares() {
    let runtime = kvik::testing::runtime("kvik-process-natives").await;
    kvik_process::install(&runtime).await.unwrap();
    kvik::testing::assert_native_declaration(&runtime, kvik_process::NATIVE, include_str!("../types/native.d.ts"))
        .await;
}
