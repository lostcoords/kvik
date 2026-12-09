//! Compile QuickJS-NG from `quickjs/`, through `kvik.c`, which adds the kernel tier of `kernel/` and the helpers of
//! kvik, into a static library, with SLJIT from `sljit/`. A release build defines `NDEBUG`, which turns off the
//! `assert` checks of the engine; a debug build keeps them.

fn main() {
    for path in ["quickjs", "kernel", "sljit", "kvik.c"] {
        println!("cargo:rerun-if-changed={path}");
    }

    let mut build = cc::Build::new();
    build
        .include("quickjs")
        .include("kernel")
        .include("sljit")
        .define("_GNU_SOURCE", None)
        .flag("-funsigned-char")
        .flag("-fwrapv")
        .warnings(false);
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        build.define("NDEBUG", None);
    }
    build.file("kvik.c");
    for source in ["libregexp.c", "libunicode.c", "dtoa.c"] {
        build.file(format!("quickjs/{source}"));
    }
    build.file("kernel/jit.c");
    build.file("sljit/sljitLir.c");
    build.compile("quickjs");
}
