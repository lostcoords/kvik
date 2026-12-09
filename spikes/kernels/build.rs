fn main() {
    println!("cargo:rerun-if-changed=csrc/jit.c");
    println!("cargo:rerun-if-changed=csrc/jit2.c");
    cc::Build::new()
        .include("sljit/sljit_src")
        .define("NDEBUG", None)
        .file("sljit/sljit_src/sljitLir.c")
        .file("csrc/jit.c")
        .file("csrc/jit2.c")
        .warnings(false)
        .compile("kjit");
}
