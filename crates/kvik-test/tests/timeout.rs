//! `test` of `kvik:test` checks the `timeout` of a test at its registration, because the runner reads it as a `u32` of
//! milliseconds.

#[tokio::test(flavor = "local")]
async fn a_timeout_that_the_runner_cannot_read_throws_at_the_registration() {
    let runtime = kvik_core::testing::runtime("kvik-test-timeout").await;
    kvik_web::install(&runtime).await.unwrap();
    kvik_test::install(&runtime).await.unwrap();

    let source = r#"
        import { test } from "kvik:test";
        const lines = [];
        const values = [-5, Infinity, NaN, 0.5, 2 ** 32, "5", null, 0, 1, 2 ** 32 - 1, undefined];
        const forms = [
          ["test", (timeout) => test("a", { timeout }, () => {})],
          ["test.only", (timeout) => test.only("a", { timeout }, () => {})],
          ["definition", (timeout) => test({ name: "a", fn: () => {}, timeout })],
        ];
        for (const [form, register] of forms) {
          for (const value of values) {
            try {
              register(value);
              lines.push(`${form} ${String(value)} registered`);
            } catch (error) {
              lines.push(`${form} ${String(value)} ${error.name}`);
            }
          }
        }
        globalThis.result = lines.join("\n");
    "#;
    let result = kvik_core::testing::run_module(&runtime, "kvik-test-timeout", source).await;

    let mut expected = Vec::new();
    for form in ["test", "test.only", "definition"] {
        for (value, outcome) in [
            ("-5", "RangeError"),
            ("Infinity", "RangeError"),
            ("NaN", "RangeError"),
            ("0.5", "RangeError"),
            ("4294967296", "RangeError"),
            ("5", "TypeError"),
            ("null", "TypeError"),
            ("0", "registered"),
            ("1", "registered"),
            ("4294967295", "registered"),
            ("undefined", "registered"),
        ] {
            expected.push(format!("{form} {value} {outcome}"));
        }
    }
    assert_eq!(result.lines().map(str::to_owned).collect::<Vec<_>>(), expected);
}
