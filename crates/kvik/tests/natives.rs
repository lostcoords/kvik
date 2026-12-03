//! The general native module declares the names that it exports. The declaration names the natives of each feature,
//! so the test needs each one.
#![cfg(all(feature = "fetch", feature = "fs", feature = "net", feature = "process"))]

use kvik::{Options, Runtime};

#[tokio::test(flavor = "local")]
async fn the_general_native_module_declares_the_names_that_it_exports() {
    let runtime = Runtime::new_with(Options {
        cache: Some(std::env::temp_dir().join(format!("kvik-natives-{}", std::process::id()))),
        ..Options::default()
    })
    .await
    .unwrap();

    let exported = runtime
        .with(async |ctx: rquickjs::Ctx<'_>| {
            let mut names = kvik::native::names(&ctx, kvik::native::GENERAL).unwrap();
            names.sort_unstable();
            Ok(names)
        })
        .await
        .unwrap();

    let declared = kvik_build::declared_names(include_str!("../types/native.d.ts"), kvik::native::GENERAL);
    assert_ne!(declared, Vec::<String>::new());
    assert_eq!(exported, declared);
}
