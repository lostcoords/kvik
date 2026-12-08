//! Compile QuickJS-NG from `quickjs/`, through `kvik.c`, which adds the helpers of kvik, into a static library. A release build defines `NDEBUG`, which turns off the
//! `assert` checks of the engine; a debug build keeps them.

fn main() {
    println!("cargo:rerun-if-changed=quickjs");
    println!("cargo:rerun-if-changed=kvik.c");

    let mut build = cc::Build::new();
    build
        .include("quickjs")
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
    build.compile("quickjs");
}
