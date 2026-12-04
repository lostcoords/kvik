//! `inspect` gives the text of `Deno.inspect` for each value of `tests/inspect/cases.ts`, with the default options and
//! with the options of `@std/assert`. `tests/inspect/generate.ts` writes the texts of Deno to `expected.json`.

#[tokio::test(flavor = "local")]
async fn inspect_gives_the_text_of_deno_inspect() {
    let runtime = kvik_core::Runtime::new_with(kvik_core::Options {
        cache: Some(kvik_core::testing::folder("kvik-web-inspect-cache")),
        internal_imports: true,
        ..kvik_core::Options::default()
    })
    .await
    .unwrap();
    kvik_web::install(&runtime).await.unwrap();

    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/inspect/cases.ts");
    let source = format!(
        r#"
        import {{ inspect }} from "kvik:internal/web/inspect";
        import {{ cases }} from "{cases}";
        const expected = {expected};
        const std = {{
          depth: Infinity, sorted: true, trailingComma: true, compact: false,
          iterableLimit: Infinity, getters: true, strAbbreviateSize: Infinity,
        }};
        const differences = [];
        for (const [index, entry] of cases.entries()) {{
          const value = entry[1]();
          const wanted = expected[index];
          for (const [label, options] of [["default", {{}}], ["std", std]]) {{
            const got = inspect(value, options);
            if (got !== wanted[label]) differences.push(`${{entry[0]}} (${{label}}):\n${{got}}\n--- Deno:\n${{wanted[label]}}`);
          }}
        }}
        globalThis.result = differences.join("\n\n");
        "#,
        expected = include_str!("inspect/expected.json"),
    );
    let differences = kvik_core::testing::run_module(&runtime, "kvik-web-inspect", &source).await;
    assert!(differences.is_empty(), "{differences}");
}
