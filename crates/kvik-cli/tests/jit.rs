//! The JIT (KVIK-61): a numeric function runs as machine code after its second call, and every result must be
//! the one of the interpreter. Each script of `tests/jit` has an `.expected` file with the text that Node 26 gives
//! for it. A script runs with the JIT on and off, and both outputs must be that text. `KVIK_JIT_LOG=1` makes the
//! binary say which function it compiled and which it dropped: a guard test checks the log, so the guard it names
//! was reached, and was not skipped by a function that never compiled.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The output of `command`, which fails the test when it runs for more than a minute: a JIT bug can loop forever.
fn output(mut command: Command) -> Output {
    let child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let id = child.id();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(child.wait_with_output()));
    let output = receiver.recv_timeout(Duration::from_secs(60));
    if output.is_err() {
        Command::new("kill").args(["-9", &id.to_string()]).status().unwrap();
    }
    assert!(output.is_ok(), "{command:?} ran for more than a minute");
    output.unwrap().unwrap()
}

/// The end of one run of a script of `tests/jit`.
struct Run {
    stdout: String,
    stderr: String,
}

/// Run the script `name` with the JIT on or off, the log on, and the extra environment `env`.
fn run(name: &str, jit: bool, env: &[(&str, &str)]) -> Run {
    let root = format!("{}/tests/jit/{name}", env!("CARGO_MANIFEST_DIR"));
    let folder = kvik_core::testing::folder(&format!("kvik-cli-jit-{name}"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
    command
        .args(if jit { None } else { Some("--jitless") })
        .arg(format!("{root}.mjs"))
        .current_dir(&folder)
        .env("XDG_CACHE_HOME", folder.join("cache"))
        .env("KVIK_JIT_LOG", "1")
        .env_remove("KVIK_JIT_MIN_OPS");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = output(command);
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Run {
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Run the script `name` with the JIT on and off (`--jitless`). Both outputs are the expected text, and with the JIT off
/// each decision of the log is that it is off. Returns the run with the JIT on.
fn on_and_off(name: &str, env: &[(&str, &str)]) -> Run {
    let expected =
        std::fs::read_to_string(format!("{}/tests/jit/{name}.expected", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let on = run(name, true, env);
    let off = run(name, false, env);
    assert_eq!(off.stdout, expected, "{name}, JIT off");
    assert_eq!(on.stdout, expected, "{name}, JIT on");
    assert!(
        off.stderr
            .lines()
            .filter(|line| line.starts_with("kvik jit:"))
            .all(|line| line.ends_with(": the JIT is off")),
        "{name}: --jitless compiled a function:\n{}",
        off.stderr
    );
    on
}

/// Whether the log has a line of `what` for the code of the function `function`, not of one of its loops: `kvik jit:
/// compiled f (`.
fn logged(run: &Run, what: &str, function: &str) -> bool {
    lines(run, what, function, false) > 0
}

/// The lines of the log of `what` for the code of the function `function`, or with `of_loop` for the code of its loops.
fn lines(run: &Run, what: &str, function: &str, of_loop: bool) -> usize {
    let prefix = format!("kvik jit: {what} {function} (");
    run.stderr
        .lines()
        .filter(|line| line.starts_with(&prefix) && line.contains("): the loop at line ") == of_loop)
        .count()
}

/// Each function of `functions` has compiled code, and after the script changed what that code assumed, its guards failed
/// until the code was dropped: the guards ran, and the interpreter gave the (expected) results.
fn guarded(name: &str, functions: &[&str]) {
    let on = on_and_off(name, &[]);
    for function in functions {
        assert!(
            logged(&on, "compiled", function),
            "{name}: {function} never compiled:\n{}",
            on.stderr
        );
        assert!(
            logged(&on, "dropped", function),
            "{name}: no guard of {function} failed:\n{}",
            on.stderr
        );
    }
}

/// The bits of each result of the inline operations, on the edge values that they treat apart: `ToInt32` below 2^31, from
/// 2^31 to 2^63, from 2^63 with either sign, and for NaN and the infinities; min and max with -0 and NaN; the
/// comparisons. Node gives the same lines, so compiled code is no more wrong than the interpreter is.
#[test]
fn compiled_code_gives_the_bits_of_the_interpreter_and_of_node_on_the_edge_values() {
    let on = on_and_off("edge", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "toInt32", "and", "or", "xor", "shl", "sar", "shr", "imul", "min", "max", "min3", "max3", "mod", "div", "pow",
        "round", "floor", "compare",
    ] {
        assert!(
            logged(&on, "compiled", function),
            "{function} never compiled:\n{}",
            on.stderr
        );
    }
}

/// The kind of an argument is a guard: a string, a boolean, null, undefined, an object, and a typed array of another
/// class go to the interpreter, which adds strings and calls `valueOf`.
#[test]
fn an_argument_of_another_kind_than_the_compiled_one_runs_in_the_interpreter() {
    guarded("arguments", &["f", "g"]);
}

/// A captured number is read again at each entry, and it is a guard when it is not a number. A fraction where the
/// compiled code saw an integer, and a captured function, which the JIT inlines, are read again too, also through a local
/// that a function argument was written to.
#[test]
fn a_captured_variable_that_changed_is_read_again_and_one_that_left_the_subset_fails_the_guard() {
    guarded("capture_number", &["f"]);
    guarded("capture_function", &["useh", "viaLocal"]);
}

/// A captured typed array that becomes another class (the stores of a `Float32Array` round, those of a `Float64Array` do
/// not) or another kind of object fails the guard; the same class with another length does not.
#[test]
fn a_captured_typed_array_of_another_class_fails_the_guard() {
    guarded("capture_array", &["sumta"]);
}

/// Compiled code calls the C function that Math held when it compiled, so a replaced `Math.sin`, and a replaced `Math`,
/// fail a guard. A condition on Math itself, which no guard checks, is a test in the code: it sees Math set to 0.
#[test]
fn a_replaced_math_function_fails_the_guard() {
    guarded("math", &["f", "g", "h"]);
}

/// `.fill` in compiled code is the built-in method: a `fill` that the prototype, or the array, replaced fails a guard.
#[test]
fn a_replaced_fill_fails_the_guard() {
    guarded("fill", &["f", "g"]);
}

/// Two parameters, or two captured variables, that hold the same array when the function compiles may hold two arrays
/// later: each one has its own slot.
#[test]
fn two_variables_that_held_one_array_when_the_function_compiled_are_two_arrays_later() {
    let on = on_and_off("aliases", &[]);
    assert!(logged(&on, "compiled", "copy"), "{}", on.stderr);
    assert!(logged(&on, "compiled", "copyCaptured"), "{}", on.stderr);
    assert!(!logged(&on, "dropped", "copy"), "{}", on.stderr);
}

/// Compiled code is dropped when its guards failed more than 256 times in a row, or more than 256 times and more often
/// than they held: 325 failures, one call in four, between 975 hits keep it.
#[test]
fn compiled_code_whose_guards_mostly_hold_is_kept() {
    let on = on_and_off("kept", &[]);
    assert!(logged(&on, "compiled", "f"), "{}", on.stderr);
    assert!(!logged(&on, "dropped", "f"), "{}", on.stderr);
}

/// A function whose calls change kind for good, after 1999 hits (it compiles at its second call), is dropped after 256
/// misses in a row, not after its misses outnumber its hits, and compiles again for the new kind. A phase of runs that
/// leave early, after a phase of hits, does not keep a function in the interpreter for good: it compiles again.
#[test]
fn compiled_code_whose_calls_changed_kind_is_dropped_and_compiles_again() {
    let on = on_and_off("phase", &[]);
    for function in ["mix", "walk"] {
        assert_eq!(lines(&on, "compiled", function, false), 2, "{function}:\n{}", on.stderr);
    }
    assert!(
        on.stderr.lines().any(|line| line.starts_with("kvik jit: dropped mix (")
            && line.contains("missed 257 times")
            && line.contains("held 1999 times")),
        "{}",
        on.stderr
    );
}

/// A function that builds a string is outside the subset: it stays in the interpreter and follows the object it reads.
#[test]
fn a_function_outside_the_subset_is_not_compiled_and_runs_in_the_interpreter() {
    let on = on_and_off("outside_subset", &[]);
    assert!(logged(&on, "not compiled", "f"), "{}", on.stderr);
}

/// A write to a local that a value on the stack still reads, a comparison that meets another value at a join, and two
/// sources of one array: the compiled code gives the values of the interpreter.
#[test]
fn compiled_code_keeps_the_values_that_the_stack_and_the_joins_hold() {
    let on = on_and_off("values", &[]);
    for function in [
        "postInc",
        "assignInside",
        "store",
        "or",
        "copy",
        "knownArg",
        "knownLoop",
        "knownJoin",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// A local that holds a boolean is returned as a boolean, and a `var` that holds undefined until a loop writes a number
/// compiles: a read of it while it holds undefined leaves, and the interpreter returns undefined.
#[test]
fn a_boolean_local_is_returned_and_a_read_of_a_local_that_holds_undefined_leaves() {
    let on = on_and_off("unassigned", &[]);
    assert!(logged(&on, "compiled", "flag"), "{}", on.stderr);
    assert!(logged(&on, "compiled", "last"), "{}", on.stderr);
    assert!(logged(&on, "left", "last"), "{}", on.stderr);
}

/// A captured function that another closure replaced, even one that took the address of the old one, runs its own
/// body: the guard compares the bytecode.
#[test]
fn a_replaced_captured_function_runs_its_own_body() {
    let on = on_and_off("rebound", &[]);
    assert!(logged(&on, "compiled", "sum"), "{}", on.stderr);
}

/// A value that a helper call must not overwrite: one read after a call at the start of its range, and a loop counter
/// after a call; and min, which returns the first NaN with all its bits.
#[test]
fn a_helper_call_keeps_the_values_that_live_across_it() {
    let on = on_and_off("calls", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["callKeep", "callLoop", "minNaN"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// A loop with calls and many constants that runs long enough to reach the interrupt poll many times: the poll saves
/// the scratch registers in its own area, not over the slot of a constant that the next call reads. (Whether it
/// restores them is not seen here: the C poll leaves those registers alone.)
#[test]
fn the_interrupt_poll_keeps_the_values_of_the_compiled_code() {
    let on = on_and_off("poll", &[]);
    assert!(logged(&on, "compiled", "torus"), "{}", on.stderr);
}

/// 2000 random functions of the subset (`tests/jit/fuzz.mjs`, seed 1) give the same bits with the JIT on and off, and
/// most of them compile, so the comparison reaches the JIT. `mise run fuzz-jit` runs more seeds.
#[test]
fn random_functions_give_the_same_bits_with_the_jit_on_and_off() {
    let folder = kvik_core::testing::folder("kvik-cli-jit-fuzz");
    let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
    command
        .args([
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/jit/fuzz.mjs"),
            "run",
            "1",
            "10",
            "200",
        ])
        .current_dir(&folder)
        .env("KVIK", env!("CARGO_BIN_EXE_kvik"))
        .env("XDG_CACHE_HOME", folder.join("cache"));
    let output = output(command);
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `NaN` is a canonical numeric index: a store to it leaves a typed array as it was, in the interpreter and in the
/// compiled code, and an ordinary object still gets the key.
#[test]
fn a_typed_array_ignores_the_index_nan() {
    let on = on_and_off("nan_index", &[]);
    assert!(logged(&on, "compiled", "store"), "{}", on.stderr);
}

/// A boolean index, `fill` under two names, and a function with more registers than an op can name each compiled to
/// wrong code once: each reaches its own refusal now and runs in the interpreter.
#[test]
fn a_function_that_compiled_to_wrong_code_is_refused() {
    let on = on_and_off("refused", &[]);
    for (function, reason) in [
        ("readTrue", "an element read outside the subset"),
        ("writeTrue", "an element write outside the subset"),
        ("twoFills", "fill under two names"),
        ("anonymous", "a function too large to compile"),
    ] {
        let prefix = format!("kvik jit: not compiled {function} (");
        assert!(
            on.stderr
                .lines()
                .any(|line| line.starts_with(&prefix) && line.contains(reason)),
            "{function}: {}",
            on.stderr
        );
    }
}

/// A function past a limit of the translation (captures, arrays, Math guards, inlining depth, locals) or with two
/// kinds of values at a join reaches its own refusal and runs in the interpreter.
#[test]
fn a_function_past_a_limit_is_refused_for_its_own_reason() {
    let on = on_and_off("limits", &[]);
    for (function, reason) in [
        ("tooManyCaptures", "too many captured variables"),
        ("tooManyArrays", "too many arrays"),
        ("tooManyMath", "too many guarded properties"),
        ("tooDeep", "inlining deeper than 4"),
        ("tooManyLocals", "too many locals"),
        ("boolMeetsNumber", "a boolean and a number meet"),
        ("arraysMeet", "two different values meet"),
    ] {
        let prefix = format!("kvik jit: not compiled {function} (");
        assert!(
            on.stderr
                .lines()
                .any(|line| line.starts_with(&prefix) && line.contains(reason)),
            "{function}: {}",
            on.stderr
        );
    }
}

/// A closure that a function makes and only calls is inlined (KVIK-98): it reads and writes the variables of its maker,
/// a value read before its write keeps the old value, also when the write is on one path of the closure only, and in a
/// parameter of an inlined function that holds the variable,
/// a parameter that only a closure writes does not write the variable that the caller gave, and nested closures read the variables of the outer function. At an exit, the frame of the maker makes the closure
/// again, with its name and the variables that the code wrote, one object for the variables that held it. A closure
/// that escapes (returned, in a field, given to native code) keeps its maker in the interpreter. A variable of the maker
/// that a closure writes, also through a closure that it makes, is a number that the code does not know on each of its
/// paths: a read before the write in a loop of the closure, or of a frame that calls a sibling closure that writes
/// it, sees the last write, and a write of another kind leaves. A
/// closure that writes another kind of value there, an object or a closure, keeps its maker in the interpreter.
#[test]
fn a_closure_that_the_code_makes_and_calls_is_inlined() {
    let on = on_and_off("closures", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "noise", "count", "order", "branch", "assigned", "passed", "caller", "nested", "deep", "exits", "flag",
        "unset", "loopy", "inner", "sibling", "handed",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(left_at(&on, "exits", false), "{}", on.stderr);
    for (function, reason) in [
        ("escapes", "a return of a value that is not a number"),
        ("field", "a field of an object literal outside the subset"),
        ("native", "a property read outside the subset"),
        (
            "swap",
            "a closure that writes a variable of its maker that holds no number",
        ),
        (
            "stored",
            "a closure that writes a variable of its maker that holds no number",
        ),
    ] {
        assert!(refused(&on, function, reason), "{function}: {}", on.stderr);
    }
}

/// A function with no name in the source takes the one that its field or method gives it, as `Function.prototype.name`
/// does: the log names a shorthand method, a function and an arrow function in a field, a method of a class, and a
/// method whose name is not ASCII, and a refusal in an inlined method names that method.
#[test]
fn the_log_names_a_method_by_its_field() {
    let on = on_and_off("names", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["area", "scale", "shift", "cells", "größe"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(
        on.stderr
            .lines()
            .any(|line| line.starts_with("kvik jit: not compiled framed (") && line.contains(", in label (line 14)")),
        "{}",
        on.stderr
    );
    assert!(
        !on.stderr
            .lines()
            .any(|line| line.contains("<anonymous>") && line.contains("/names.mjs:")),
        "{}",
        on.stderr
    );
}

/// A default parameter or a missing argument is undefined until its default: compiled code takes the branch that runs.
/// Calls with and without the argument of a number default share one code, which is never dropped: `mixed` compiles on a
/// call without the argument, `wide` (a default past the fourth parameter) on one with it. Null, NaN, and a
/// string default keep the results of the interpreter. A missing parameter written inside a branch and read after it
/// stays in the interpreter: the paths into the read disagree on its value.
#[test]
fn default_parameters_compile_and_a_parameter_written_after_a_branch_does_not() {
    let on = on_and_off("defaults", &[]);
    for function in ["plot", "orOne", "box", "sum", "mixed", "glue"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["mixed", "wide"] {
        let prefix = format!("kvik jit: compiled {function} (");
        let compiled = on.stderr.lines().filter(|line| line.starts_with(&prefix)).count();
        assert_eq!(compiled, 1, "{function}:\n{}", on.stderr);
        assert!(!logged(&on, "dropped", function), "{function}:\n{}", on.stderr);
    }
    assert!(
        on.stderr
            .lines()
            .any(|line| line.starts_with("kvik jit: not compiled late (")
                && line.contains("another value on another path")),
        "{}",
        on.stderr
    );
}

/// Compiled code that stores to or fills an array does not take one on an immutable buffer: the interpreter ignores the
/// store, and fill throws.
#[test]
fn compiled_code_that_writes_an_array_does_not_take_an_immutable_one() {
    let on = on_and_off("immutable", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["store", "fill"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// Each typed-array class through compiled stores, loads, and fill gives what Node gives on the edge values: `ToUint8Clamp`
/// rounds ties to even, the integer classes wrap, `Uint32Array` elements above 2^31 stay positive. The functions are fresh
/// for each class, so each class runs its own compiled code.
#[test]
fn every_typed_array_class_converts_as_the_interpreter_does() {
    let on = on_and_off("classes", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["put", "get", "fill", "putAt"] {
        let compiled = on
            .stderr
            .lines()
            .filter(|line| line.starts_with(&format!("kvik jit: compiled {function} (")))
            .count();
        assert_eq!(compiled, 9, "{function}:\n{}", on.stderr);
    }
}

/// A plain array is read in compiled code while its elements are numbers; an element of another kind, an index past
/// the end (where the prototype chain answers), a fraction, or an array that left its fast form sends the call to the
/// interpreter. A read that leaves after a write to an array goes on in the interpreter from the read, so it writes once.
#[test]
fn a_plain_array_is_read_by_compiled_code_and_anything_else_runs_in_the_interpreter() {
    let on = on_and_off("plain", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["land", "bare", "overMixed", "writes"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// `!` of a comparison keeps NaN apart (!(a < b) is not a >= b), `!x` is true for 0, -0, and NaN, and `== null` and
/// `=== null` fold, in branches and in values.
#[test]
fn logical_not_and_null_checks_give_the_values_of_the_interpreter() {
    let on = on_and_off("logic", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["branch", "value", "nullish", "kinds"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// `a.length` in compiled code is the count of the elements; a plain array whose length passed its elements, a typed
/// array with its own length, or a replaced getter fails a guard and the interpreter reads the length.
#[test]
fn the_length_of_an_array_is_read_by_compiled_code_while_it_is_the_count_of_its_elements() {
    let on = on_and_off("length", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["sum", "count"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// A function whose code was dropped compiles again for the kinds that later calls give, and so does a function that a
/// kind of its early calls stopped: warm-up calls do not keep it in the interpreter. Code dropped because its runs left
/// for the interpreter stays dropped.
#[test]
fn a_dropped_or_refused_function_compiles_again_for_later_calls() {
    let on = on_and_off("retry", &[]);
    let lines = |what: &str, function: &str| lines(&on, what, function, false);
    assert_eq!(
        (lines("compiled", "sum"), lines("dropped", "sum")),
        (2, 1),
        "{}",
        on.stderr
    );
    assert_eq!(
        (lines("not compiled", "delta"), lines("compiled", "delta")),
        (1, 1),
        "{}",
        on.stderr
    );
    assert_eq!(
        (lines("compiled", "boxed"), lines("dropped", "boxed")),
        (1, 1),
        "{}",
        on.stderr
    );
}

/// Objects as arguments, captured variables, and fields: number and boolean fields are read and written in registers
/// and written back as the interpreter stores them (-0, NaN, 2^31, a float 1.0). An object of another shape, a frozen
/// one, a field turned into a getter, a field of another kind, or one object passed as two writes in the interpreter.
#[test]
fn objects_are_read_and_written_by_compiled_code_while_their_shape_holds() {
    let on = on_and_off("objects", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["writeNumber", "edges", "move", "bump", "viaCallee", "swapAdd", "inc"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// An operation outside the subset on a path that may not run becomes an exit: the renderer's `writeNumber` compiles
/// with the `new Uint8Array` of `room` inlined, and an exit after a store goes on from there, so it stores once. An
/// exit that must start the call again after a store, or one on every path, keeps the function in the interpreter.
#[test]
fn an_operation_outside_the_subset_on_a_rare_path_bails_to_the_interpreter() {
    let on = on_and_off("leave", &[]);
    for function in ["writeNumber", "storeThenLeave"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for (function, reason) in [
        ("mixedThenLeave", "a bail after a write to an array"),
        ("always", "a bail on every path"),
    ] {
        assert!(refused(&on, function, reason), "{function}: {}", on.stderr);
    }
}

/// Captured numbers and booleans that the code writes are written back as the interpreter stores them (-0, NaN, 2^31,
/// a float 1.0), and not after a bail. A value read before a write keeps the old value. One variable through two closures is one register, and the entry checks that
/// two closures still hold one variable, or two. A boolean written to a captured number stays in the interpreter.
#[test]
fn captured_variables_are_written_back_as_the_interpreter_writes_them() {
    let on = on_and_off("capture_write", &[]);
    for function in [
        "bump", "find", "shade", "step", "merged", "use", "stack", "grow", "edge",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(!logged(&on, "dropped", "shade"), "{}", on.stderr);
    assert!(
        on.stderr
            .lines()
            .any(|line| line.starts_with("kvik jit: not compiled flip (")
                && line.contains("a write to a captured variable of another kind")),
        "{}",
        on.stderr
    );
}

/// A flat string is read by compiled code: its length, `charCodeAt` with the index truncated, 0 for NaN, and NaN past
/// either end, and its truth (not empty), for 8-bit and 16-bit code units and a slice of a long string. A string of the
/// other width, a rope, a number, or a replaced `charCodeAt` fails a guard. The renderer's `writeAscii` compiles.
#[test]
fn strings_are_read_by_compiled_code_while_they_are_flat() {
    let on = on_and_off("strings", &[]);
    for function in [
        "writeAscii",
        "at",
        "first",
        "sum",
        "wide",
        "slices",
        "codes",
        "fieldCodes",
        "plain",
        "truthy",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(logged(&on, "dropped", "sum"), "{}", on.stderr);
}

/// Whether the log says that `function` was not compiled, for a reason that contains `reason`.
fn refused(run: &Run, function: &str, reason: &str) -> bool {
    let prefix = format!("kvik jit: not compiled {function} (");
    run.stderr
        .lines()
        .any(|line| line.starts_with(&prefix) && line.contains(reason))
}

/// A typed-array read without a ?? default reads the element, and leaves for the interpreter at a place that is not one
/// (past either end, a fraction, NaN, the end of a shrunk or detached buffer): two reads past the end are equal there,
/// as undefined. A read after a write, also in an inlined function, goes on in the interpreter from the read, so the
/// write happens once. The renderer's `same` and `unchanged` compile.
#[test]
fn a_typed_array_read_without_a_default_leaves_for_the_interpreter_past_the_end() {
    let on = on_and_off("bounds", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["same", "unchanged", "missing", "swap", "copy", "poke"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
}

/// A function returns a boolean as one, alone or inlined (tui's `isControl`), and a boolean argument is guarded at
/// each entry: a number, undefined, or a string fails the guard until the code is dropped. A boolean is negated to -0
/// and indexes charCodeAt as 0 or 1. A function that returns a boolean and a number stays in the interpreter, and so
/// does a boolean where a number is wanted: === with a number, ++, a write to a captured number.
#[test]
fn booleans_are_returned_and_passed_as_booleans() {
    let on = on_and_off("booleans", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "isControl",
        "controls",
        "below",
        "never",
        "isTrue",
        "negated",
        "code",
        "packedColor",
        "echo",
        "flip",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(logged(&on, "dropped", "packedColor"), "{}", on.stderr);
    for (function, reason) in [
        ("mixed", "two kinds"),
        ("strictOne", "a strict comparison of a boolean and a number"),
        ("bump", "++ or --"),
    ] {
        assert!(refused(&on, function, reason), "{function}: {}", on.stderr);
    }
    assert!(logged(&on, "compiled", "store"), "{}", on.stderr);
}

/// Compiled code leaves for the interpreter in the middle of a call, and the interpreter goes on with the frames that
/// the code had, one for each inlined function: their variables, written parameters, fields and captured variables
/// written before the exit, a let in its dead zone, comparisons, strings, and Math functions on the stack, a tail call,
/// and an error that names the inlined callers. A var that a loop wrote, which compiled code never read, and a var of
/// another kind on each path, which `x++` reads after the exit, make the call start again instead.
#[test]
fn an_exit_gives_the_interpreter_the_frames_of_the_inlined_functions() {
    let on = on_and_off("exits", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "top", "run", "tdz", "outer", "stacked", "maxed", "tail", "again", "doubled",
    ] {
        assert!(left_at(&on, function, false), "{function}:\n{}", on.stderr);
    }
    for function in ["carry", "bump"] {
        assert!(left_at(&on, function, true), "{function}:\n{}", on.stderr);
    }
}

/// Whether the log says that `function` left its compiled code at exit 0 (the call starts again) or at another exit
/// (the interpreter goes on from there).
fn left_at(run: &Run, function: &str, zero: bool) -> bool {
    let prefix = format!("kvik jit: left {function} (");
    run.stderr.lines().any(|line| {
        line.starts_with(&prefix) && !line.contains("): the loop at line ") && line.contains("at exit 0,") == zero
    })
}

/// Exits from the review of the side exits: outer frames that hold objects, strings, and arrays, an exit in a loop of
/// an inlined function, four levels of inlining, a captured function on the stack, a parameter that aliases a local of
/// the caller, a comparison as an argument, fewer and more arguments than parameters, an error in the outer frame after
/// the inner one returned, and a function whose code is dropped in its own resumed call. An exit at the end of a long
/// loop keeps the code; one before any loop iteration, or in the first iteration of a loop, is a miss, and such code is
/// dropped.
#[test]
fn exits_rebuild_every_frame_and_only_an_early_one_is_a_miss() {
    let on = on_and_off("frames", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "top1", "top2", "top3", "top4", "top5", "top6", "top7", "sum", "out", "f",
    ] {
        assert!(left_at(&on, function, false), "{function}:\n{}", on.stderr);
    }
    assert!(!logged(&on, "dropped", "sum"), "{}", on.stderr);
    for function in ["early", "first"] {
        assert!(logged(&on, "dropped", function), "{function}:\n{}", on.stderr);
    }
}

/// The report of `--jit-report` names the functions that ran most in the interpreter, a method by the name that its
/// object gives it, each with the reason that it did not compile and the decision about each of its loops, and leaves
/// out a hot function that compiled. With `--jitless`, that function is in it too.
#[test]
fn the_report_names_the_hot_functions_of_the_interpreter_and_why() {
    let report = |flags: &[&str]| {
        let folder = kvik_core::testing::folder("kvik-cli-jit-report");
        let mut command = Command::new(env!("CARGO_BIN_EXE_kvik"));
        command
            .args(flags)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/jit/report.mjs"))
            .current_dir(&folder)
            .env("XDG_CACHE_HOME", folder.join("cache"))
            .env_remove("KVIK_JIT_LOG");
        let output = output(command);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let line = |stderr: &str, name: &str| {
        stderr
            .lines()
            .find(|line| line.contains(&format!("%  {name} (")))
            .map(|line| line[line.rfind("): ").unwrap() + 3..].to_owned())
    };

    let (stdout, on) = report(&["--jit-report"]);
    assert!(stdout.ends_with("[ '--jit-report' ]\n"), "{stdout}");
    assert!(on.starts_with("kvik jit report: "), "{on}");
    let compiled_share: u32 = on[..on.find("% in compiled code").unwrap()]
        .rsplit(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        compiled_share > 0,
        "the samples of compiled code count as compiled: {on}"
    );
    let compiles = on
        .lines()
        .find(|line| line.starts_with("kvik jit compiles: "))
        .unwrap_or_default();
    let count = |what: &str| -> u32 {
        let at = compiles.find(what).unwrap_or_else(|| panic!("{what}: {on}"));
        compiles[..at].rsplit(' ').next().unwrap().parse().unwrap()
    };
    assert!(
        count(" compiled,") >= 1 && count(" tried,") > count(" compiled,"),
        "{on}"
    );
    assert!(!compiles.contains(" at most 0.0 KB"), "{on}");
    let top = line(&on, "<top level>").unwrap_or_default();
    assert!(
        top.starts_with("not compiled: the top level of a module runs once, and only its loops compile; ")
            && top.contains("; the loop at line 16: compiled: "),
        "{on}"
    );
    assert_eq!(
        line(&on, "numbers").as_deref(),
        Some(
            "not compiled: a generator or an async function, whose loops alone compile; the loop at line 9: not \
             compiled: a bail on every path: the opcode yield is outside the subset"
        ),
        "{on}"
    );
    assert_eq!(line(&on, "add"), None, "{on}");
    assert_eq!(on.matches("%  <anonymous> (").count(), 2, "{on}");
    assert!(
        line(&on, "corners").is_some_and(|verdict| verdict.starts_with("not compiled: a generator")),
        "{on}"
    );

    let (_, off) = report(&["--jitless", "--jit-report"]);
    assert_eq!(
        line(&off, "add").as_deref(),
        Some("not compiled: the JIT is off"),
        "{off}"
    );
}

/// Functions passed as arguments and read from fields are inlined, with a guard on their code at each entry; a method
/// gets its receiver as `this`, also after an exit. A variable whose value differs between the paths may have no value
/// at an exit only where no path from there reads it: else no exit after a store can give it, and the function stays
/// in the interpreter.
#[test]
fn passed_functions_and_methods_are_inlined_with_a_guard_on_their_code() {
    let on = on_and_off("passed", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["sum", "through", "draw", "picks", "picksRare", "picksTail", "block"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["picksRare", "picksTail", "block"] {
        assert!(logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    assert!(
        refused(&on, "live", "a bail after a write to an array"),
        "{}",
        on.stderr
    );
}

/// What tui's renderer does: string constants are values of the code, an equality of strings is known at compile time
/// with the strings that are not constants pinned at entry, the length of a string from a plain array and a string
/// written to a captured variable leave on their rare path, a small bounds check is inlined past the depth of large
/// functions, a callee that leaves on each path ends the path of its caller, and one function holds more than 32
/// strings.
#[test]
fn string_constants_and_equalities_compile_as_a_terminal_renderer_needs() {
    let on = on_and_off("texts", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "line", "mode", "same", "kinds", "cells", "deep", "rare", "many", "spaced",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(!logged(&on, "left", "deep"), "{}", on.stderr);
    assert!(!logged(&on, "dropped", "spaced"), "{}", on.stderr);
}

/// An object literal that compiled code makes and never lets go is values, not an object: an inlined function returns
/// one, destructuring reads it (QuickJS puts the pattern before the initializer, behind a jump back), and a field keeps
/// the value that it was given. A missing field or a literal held at an exit leaves for the interpreter, and a literal
/// that leaves the code (a return, a store) keeps the function in the interpreter.
#[test]
fn object_literals_that_stay_in_compiled_code_are_values() {
    let on = on_and_off("literals", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["area", "walk", "missing", "spread", "held"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["area", "walk", "spread"] {
        assert!(!logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    for function in ["made", "store"] {
        assert!(!logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(left_with_frames(&on, "held"), "{}", on.stderr);
}

/// The exit of `function` gave the interpreter its frames: it did not run the call again from the start.
fn left_with_frames(run: &Run, function: &str) -> bool {
    run.stderr
        .lines()
        .any(|line| line.starts_with(&format!("kvik jit: left {function} (")) && !line.contains("with 0 frames"))
}

/// A number written into a plain array where it holds a number stays in compiled code; a write past the end or over
/// another value leaves before it writes, and a frozen array is no longer in its fast form.
#[test]
fn numbers_are_written_into_plain_arrays() {
    let on = on_and_off("stores", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in ["brighten", "run", "put", "g", "m", "w"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["run", "put"] {
        assert!(!logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    for function in ["g", "m"] {
        assert!(left_with_frames(&on, function), "{function}:\n{}", on.stderr);
    }
}

/// An element of a plain array that is an array or a string takes a slot, with the checks of an entry: another class, an index past
/// the end, and a value that is no array leave for the interpreter. A variable that an inlined function captures too
/// is one slot, so the entry holds. Destructuring a plain array reads its elements, and leaves in the middle of the
/// pattern with an iterator at its index.
#[test]
fn elements_that_are_arrays_or_strings_are_read_into_slots() {
    let on = on_and_off("elements", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "sum", "grid", "poke", "flipAll", "arc", "short", "pairs", "widths", "pickLit",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["sum", "grid", "poke", "short", "pairs", "widths", "pickLit"] {
        assert!(left_with_frames(&on, function), "{function}:\n{}", on.stderr);
    }
    assert!(!logged(&on, "left", "arc"), "{}", on.stderr);
    assert!(
        !logged(&on, "missed", "flipAll") && !logged(&on, "left", "flipAll"),
        "{}",
        on.stderr
    );
}

/// Array literals that stay in compiled code are values: swaps of numbers and of captured arrays, destructuring with
/// defaults and holes, constant indexes. An exit makes the literal it holds; a for-of loop, and destructuring that
/// would run JS (a `return` to close the iterator, another iterator or next), stay in the interpreter.
#[test]
fn array_literals_that_stay_in_compiled_code_are_values() {
    let on = on_and_off("arrays", &[("KVIK_JIT_MIN_OPS", "0")]);
    for function in [
        "fib",
        "flip",
        "swap",
        "rotate",
        "swapThenLeave",
        "parts",
        "made",
        "loop",
        "two",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["fib", "flip", "swap", "rotate", "parts", "two"] {
        assert!(!logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    for function in ["swapThenLeave", "made", "loop"] {
        assert!(left_with_frames(&on, function), "{function}:\n{}", on.stderr);
    }
}

/// A hot loop of code that the interpreter runs compiles by itself, and runs from its head in the frame of the
/// interpreter (OSR): at the top level, in a function outside the subset, in a generator and an async function. Its
/// exits go on in that frame, with the frames of the functions that it inlined. A local that a closure captures is
/// read and written through its cell; a variable outside the subset that the loop leaves alone stays as it was. Nested
/// loops compile inner first, then outer. A frame with another count of arguments misses until the code is dropped,
/// then the loop compiles for it. A loop in a try block has the catch offset on its stack, and stays in the
/// interpreter.
#[test]
fn a_hot_loop_compiles_by_itself_and_leaves_in_the_frame_of_the_interpreter() {
    let on = on_and_off("loops", &[]);
    let says = |text: &str| on.stderr.lines().any(|line| line.contains(text));
    assert!(says("compiled <top level> ("), "{}", on.stderr);
    assert!(says("loops.mjs:1:1): the loop at line 7: "), "{}", on.stderr);
    for function in [
        "main",
        "shared",
        "found",
        "firstAbove",
        "hasSquare",
        "sumAt",
        "temps",
        "evens",
        "waits",
    ] {
        assert_eq!(lines(&on, "compiled", function, true), 1, "{function}:\n{}", on.stderr);
    }
    assert_eq!(lines(&on, "compiled", "grid", true), 2, "{}", on.stderr);
    assert!(
        says("left sumAt (") && says("at exit 2, with 2 frames: an element read"),
        "{}",
        on.stderr
    );
    assert!(
        says("left waits (") && says("the opcode await is outside the subset"),
        "{}",
        on.stderr
    );
    assert_eq!(lines(&on, "dropped", "kinds", true), 1, "{}", on.stderr);
    assert_eq!(
        (
            lines(&on, "compiled", "extra", true),
            lines(&on, "dropped", "extra", true)
        ),
        (2, 1),
        "{}",
        on.stderr
    );
    assert!(
        says("an exit with a value that the interpreter cannot take"),
        "{}",
        on.stderr
    );
    assert!(logged(&on, "compiled", "doubling"), "{}", on.stderr);
    assert_eq!(lines(&on, "compiled", "shifted", true), 2, "{}", on.stderr);
    assert_eq!(lines(&on, "compiled", "swapped", true), 1, "{}", on.stderr);
    assert!(
        lines(&on, "compiled", "keep", true) == 1 && lines(&on, "left", "keep", true) == 1,
        "{}",
        on.stderr
    );
    assert_eq!(lines(&on, "compiled", "guarded", true), 0, "{}", on.stderr);
}

/// A for-of loop over a plain array or an array literal compiles: its iterator is an index in a register, the length of
/// the array is read again at each step, and break, continue, and destructuring work as the interpreter does. An exit
/// gives the interpreter an array iterator at that index. An array with its own `Symbol.iterator`, or a changed
/// `Array.prototype[Symbol.iterator]`, keeps the code out.
#[test]
fn a_for_of_loop_over_an_array_compiles_with_its_index_in_a_register() {
    let on = on_and_off("forof", &[]);
    for function in ["sum", "pairs", "nested", "mixed", "grow", "count", "sides", "empty"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["mixed", "grow", "sides"] {
        assert!(logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    assert!(
        on.stderr
            .lines()
            .any(|line| line.contains("compiled <top level> (")
                && line.contains("forof.mjs:1:1): the loop at line 63: ")),
        "{}",
        on.stderr
    );
}

/// A for-of loop over `a.entries()` compiles, and an element that is a plain object of one shape is a record whose fields
/// the code reads where the shape puts them. The code leaves at a field that holds no number, an object of another shape,
/// and an object whose fields it writes in registers, and the interpreter goes on there. An array with its own `entries`,
/// a changed `Array.prototype.entries`, or a `Symbol.iterator` on the prototype of array iterators keeps the code out.
#[test]
fn a_for_of_loop_over_entries_compiles_and_reads_the_fields_of_records() {
    let on = on_and_off("entries", &[]);
    for function in ["weigh", "scan", "byIndex", "plain", "bump", "keys"] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    for function in ["scan", "byIndex", "plain", "bump"] {
        assert!(logged(&on, "left", function), "{function}:\n{}", on.stderr);
    }
    assert!(
        on.stderr
            .lines()
            .any(|line| line.contains("compiled <top level> (")
                && line.contains("entries.mjs:1:1): the loop at line 92: ")),
        "{}",
        on.stderr
    );
}

/// A local that holds undefined at the head of a loop and a number at its jump back compiles as a number or undefined: a
/// test for undefined or null (`=== undefined`, `== null`, `??`) reads its flag, and another read leaves for the
/// interpreter while it holds undefined. An exit gives the interpreter undefined or the number, and a function that has
/// one inlines it. Its read that meets another value at a join (`(c ? 5 : m) ?? 7`) would lose its flag: refused.
#[test]
fn a_local_that_holds_a_number_or_undefined_compiles() {
    let on = on_and_off("maybe", &[]);
    for function in [
        "last",
        "best",
        "late",
        "strictNull",
        "clear",
        "chain",
        "first",
        "pick",
        "total",
    ] {
        assert!(logged(&on, "compiled", function), "{function}:\n{}", on.stderr);
    }
    assert!(logged(&on, "left", "first"), "{}", on.stderr);
    assert!(
        refused(&on, "joined", "a number or undefined that meets another value"),
        "{}",
        on.stderr
    );
}
