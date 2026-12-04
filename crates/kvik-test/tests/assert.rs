//! `kvik:assert` copies `@std/assert` 1.0.19: each case of `tests/assert/cases.ts` gives the outcome that std gives on
//! Deno without colors, its returned value or its failure text with the diff. `tests/assert/generate.ts` writes the
//! outcomes of Deno to `expected.json`.

#[tokio::test(flavor = "local")]
async fn each_assertion_gives_the_outcome_of_std() {
    let runtime = kvik_core::testing::runtime("kvik-assert").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_test::install(&runtime).await.unwrap();

    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/assert/cases.ts");
    let source = format!(
        r#"
        import * as assert from "kvik:assert";
        import {{ outcomes }} from "{cases}";
        const expected = {expected};
        const differences = [];
        for (const [index, result] of (await outcomes(assert)).entries()) {{
          const wanted = expected[index];
          if (result.name !== wanted.name || result.outcome !== wanted.outcome) {{
            differences.push(`${{result.name}}:\n${{result.outcome}}\n--- std:\n${{wanted.outcome}}`);
          }}
        }}
        globalThis.result = differences.join("\n\n");
        "#,
        expected = include_str!("assert/expected.json"),
    );
    let differences = kvik_core::testing::run_module(&runtime, "kvik-assert", &source).await;
    assert!(differences.is_empty(), "{differences}");
}
