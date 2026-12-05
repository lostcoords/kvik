//! Compile QuickJS-NG from `quickjs/` into a static library. A release build defines `NDEBUG`, which turns off the
//! `assert` checks of the engine; a debug build keeps them.

fn main() {
    let sources = ["quickjs.c", "libregexp.c", "libunicode.c", "dtoa.c"];
    println!("cargo:rerun-if-changed=quickjs");

    let mut build = cc::Build::new();
    build
        .include("quickjs")
        .define("_GNU_SOURCE", None)
        .flag_if_supported("-funsigned-char")
        .flag_if_supported("-fwrapv")
        .flag_if_supported("-Wno-implicit-const-int-float-conversion")
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-sign-compare")
        .flag_if_supported("-Wno-missing-field-initializers")
        .extra_warnings(false);
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        build.define("NDEBUG", None);
    }
    if std::env::var("CARGO_CFG_SANITIZE").as_deref() == Ok("address") {
        build.flag("-fsanitize=address").flag("-fno-omit-frame-pointer");
    }
    for source in sources {
        build.file(format!("quickjs/{source}"));
    }
    build.compile("quickjs");
}
