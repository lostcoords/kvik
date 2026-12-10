//! Compile QuickJS-NG from `quickjs/`, through `kvik.c`, which adds the JIT of `jit/` and the helpers of
//! kvik, into a static library, with SLJIT from `sljit/`. A release build turns off the `assert` checks of the engine
//! (`NDEBUG`) and the argument checks of SLJIT (`SLJIT_DEBUG`); a debug build keeps them. SLJIT never prints the code
//! it makes (`SLJIT_VERBOSE`).
//!
//! It also names the engine build for `ENGINE`: a hash of what decides the bytecode format, the C files of `quickjs/`,
//! `kvik.c`, this file with its flags, and the byte order and pointer width of the target. The JIT reads bytecode and
//! writes none, so `jit/` and `sljit/` stay out of it.

use std::path::Path;

fn main() {
    for path in ["quickjs", "jit", "sljit", "kvik.c"] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rustc-env=KVIK_ENGINE={:016x}", engine_hash());

    let mut build = cc::Build::new();
    build
        .include("quickjs")
        .include("jit")
        .include("sljit")
        .define("_GNU_SOURCE", None)
        .flag("-funsigned-char")
        .flag("-fwrapv")
        .warnings(false);
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    if release {
        build.define("NDEBUG", None);
    }
    build
        .define("SLJIT_DEBUG", if release { "0" } else { "1" })
        .define("SLJIT_VERBOSE", "0");
    build.file("kvik.c");
    for source in ["libregexp.c", "libunicode.c", "dtoa.c"] {
        build.file(format!("quickjs/{source}"));
    }
    build.file("jit/codegen.c");
    build.file("sljit/sljitLir.c");
    build.compile("quickjs");
}

/// The FNV-1a hash of each file that decides the bytecode format, with its name, and of the target layout.
fn engine_hash() -> u64 {
    let mut files: Vec<_> = std::fs::read_dir("quickjs")
        .expect("quickjs/ is readable")
        .map(|entry| entry.expect("quickjs/ is readable").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "c" || extension == "h")
        })
        .collect();
    files.sort();
    files.extend(["kvik.c", "build.rs"].map(|file| Path::new(file).to_path_buf()));

    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |bytes: &[u8]| {
        for byte in bytes.iter().chain(&[0]) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for file in &files {
        add(file.to_string_lossy().as_bytes());
        add(&std::fs::read(file).expect("the engine sources are readable"));
    }
    for key in ["CARGO_CFG_TARGET_ENDIAN", "CARGO_CFG_TARGET_POINTER_WIDTH"] {
        add(std::env::var(key).unwrap_or_default().as_bytes());
    }
    hash
}
