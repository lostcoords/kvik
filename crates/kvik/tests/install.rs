//! The install of the umbrella crate: a runtime serves the modules and the globals of a feature only when the build has
//! it.

#[tokio::test(flavor = "local")]
async fn each_feature_gives_its_modules_and_its_globals_only_in_a_build_with_it() {
    let runtime = kvik_core::testing::runtime("kvik-install");
    kvik::install(&runtime).await.unwrap();

    for (name, built) in [
        ("node:fs", cfg!(feature = "fs")),
        ("node:fs/promises", cfg!(feature = "fs")),
        ("node:path", true),
        ("node:net", cfg!(feature = "net")),
        ("node:child_process", cfg!(feature = "process")),
    ] {
        let imported = runtime.import(name).await;
        if built {
            assert!(imported.is_ok(), "{name}: {imported:?}");
        } else {
            let text = imported.unwrap_err().to_string();
            assert!(text.contains(&format!("No such built-in module: {name}")), "{text}");
        }
    }
    let globals = runtime
        .with(|ctx| {
            let value = kvik::error::caught(
                ctx,
                ctx.eval("[typeof fetch, typeof Headers, typeof URL].join(' ')", "test.js"),
            )?;
            kvik::error::caught(ctx, kvik::engine::FromJs::from_js(&value))
        })
        .unwrap();
    let globals: String = globals;
    let fetch = if cfg!(feature = "fetch") {
        "function"
    } else {
        "undefined"
    };
    assert_eq!(globals, format!("{fetch} {fetch} function"));
}
