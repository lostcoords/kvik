//! The optional parts of kvik: a runtime installs the globals of `fetch` only when the build has the feature.

#[tokio::test(flavor = "local")]
async fn the_fetch_globals_exist_only_in_a_build_with_the_feature() {
    let runtime = kvik::Runtime::new_with(kvik::Options {
        cache: Some(std::env::temp_dir().join(format!("kvik-features-{}", std::process::id()))),
        ..kvik::Options::default()
    })
    .await
    .unwrap();

    let globals = runtime
        .with(async |ctx: rquickjs::Ctx<'_>| {
            kvik::error::caught(
                &ctx,
                ctx.eval::<String, _>("[typeof fetch, typeof Headers, typeof URL].join(' ')"),
            )
        })
        .await
        .unwrap();
    let fetch = if cfg!(feature = "fetch") {
        "function"
    } else {
        "undefined"
    };
    assert_eq!(globals, format!("{fetch} {fetch} function"));
}
