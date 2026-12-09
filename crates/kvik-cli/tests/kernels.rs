//! Kernels (KVIK-61): a function compiled to machine code gives what the interpreter gives, and a guard sends a call
//! that the code does not fit back to the interpreter.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::Command;

/// Run `source` with kernels on and the log of their decisions; return stdout and stderr.
fn run(name: &str, source: &str) -> (String, String) {
    let folder = kvik_core::testing::folder(&format!("kvik-cli-kernels-{name}"));
    std::fs::write(folder.join("main.mjs"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kvik"))
        .args(["run", "main.mjs"])
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .env("KVIK_KERNEL_LOG", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// Each function runs twice to compile, then once with the input that the reproducer needs.
#[test]
fn a_kernel_gives_the_values_of_the_interpreter() {
    let (stdout, stderr) = run(
        "values",
        r"
        function postInc(n) { let s = 0, x = 0; for (let i = 0; i < n; i++) s += x++; return s; }
        postInc(4); postInc(4); console.log(postInc(4));
        function assignInside(n) { let s = 0, x = 1; for (let i = 0; i < n; i++) s += x + (x = 5); return s; }
        assignInside(1); assignInside(1); console.log(assignInside(1));
        function store(a, n) { let k = 0; for (let i = 0; i < n; i++) a[k++] = i + 10; return k; }
        const s = new Float64Array(4); store(s, 2); store(s, 2); s.fill(0); store(s, 2); console.log(s.join());
        function or(a, b, c, d) { let s = 0; for (let i = 0; i < 1; i++) if (a < b || c < d) s = 1; return s; }
        or(0, 1, 0, 1); or(0, 1, 0, 1); console.log(or(1, 0, 0, 1));
        const buf = new Float64Array(2);
        function copy(a) { for (let i = 0; i < 2; i++) a[i] = (buf[i] ?? 0) + 1; return 0; }
        copy(buf); copy(buf); buf.fill(0); const other = new Float64Array(2); copy(other);
        console.log(buf.join(), other.join());
        ",
    );
    assert_eq!(stdout, "6\n6\n10,11,0,0\n1\n0,0 1,1\n");
    for name in ["postInc", "assignInside", "store", "or", "copy"] {
        assert!(stderr.contains(&format!("compiled {name} ")), "{name}: {stderr}");
    }
}

#[test]
fn a_value_that_the_kernel_cannot_give_stays_in_the_interpreter() {
    let (stdout, stderr) = run(
        "interpreter",
        r"
        function flag(n) { let b = true; for (let i = 0; i < n; i++) {} return b; }
        flag(1); flag(1); console.log(flag(1));
        function last(a, n) { var x; for (let i = 0; i < n; i++) x = a[i] ?? 0; return x; }
        const a = new Float64Array(2).fill(7); last(a, 2); last(a, 2); console.log(last(a, 0));
        ",
    );
    assert_eq!(stdout, "true\nundefined\n");
    assert!(stderr.contains("not compiled flag "), "{stderr}");
    assert!(stderr.contains("not compiled last "), "{stderr}");
}

#[test]
fn a_guard_sends_a_changed_binding_to_the_interpreter() {
    let (stdout, stderr) = run(
        "guards",
        r"
        let h = (x) => x + 1;
        function sum(n) { let s = 0; for (let i = 0; i < n; i++) s += h(i); return s; }
        sum(3); sum(3);
        h = null; h = (x) => x * 100;
        console.log(sum(3));
        function fill(a) { for (let i = 0; i < 1; i++) a.fill(3); return 0; }
        const f = new Float64Array(2); fill(f); fill(f);
        Object.getPrototypeOf(Float64Array.prototype).fill = function () { return this; };
        f[0] = 0; fill(f); console.log(f[0]);
        ",
    );
    assert_eq!(stdout, "300\n0\n");
    assert!(
        stderr.contains("compiled sum ") && stderr.contains("compiled fill "),
        "{stderr}"
    );
}
