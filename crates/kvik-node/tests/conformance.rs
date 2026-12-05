//! `node:buffer`, `node:path`, and `node:url` give what Node gives for each case of `tests/conformance/cases.ts`.
//! `tests/conformance/generate.ts` writes the outcomes of Node to `expected.json`.

#[tokio::test(flavor = "local")]
async fn the_modules_give_what_node_gives() {
    let runtime = kvik_core::Runtime::new_with(kvik_core::Options {
        cache: Some(kvik_core::testing::folder("kvik-node-conformance")),
        internal_imports: true,
        ..kvik_core::Options::default()
    })
    .await
    .unwrap();
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();

    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/conformance/cases.ts");
    let source = format!(
        r#"
        import {{ inspect }} from "kvik:internal/web/inspect";
        import {{ cases, hooks, outcome, summary }} from "{cases}";
        hooks.inspect = inspect;
        const expected = {expected};
        const differences = [];
        if (expected.length !== cases.length) differences.push(`${{cases.length}} cases, ${{expected.length}} expected`);
        for (const [index, entry] of cases.entries()) {{
          const wanted = expected[index];
          const text = outcome(entry[1]);
          const got = summary(text);
          if (wanted?.name !== entry[0] || got !== wanted.result) {{
            differences.push(`${{entry[0]}}\n  got:    ${{text.length > 600 ? text.slice(0, 600) + "…" : text}}\n  wanted: ${{wanted?.result}}`);
          }}
        }}
        globalThis.result = differences.join("\n");
        "#,
        expected = include_str!("conformance/expected.json"),
    );
    let differences = kvik_core::testing::run_module(&runtime, "kvik-node-conformance", &source).await;
    assert!(
        differences.is_empty(),
        "{} differences:\n{differences}",
        differences.lines().filter(|line| !line.starts_with("  ")).count()
    );
}
