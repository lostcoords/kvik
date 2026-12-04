//! Bake the built-in TypeScript modules of `modules/` to QuickJS bytecode with the names `kvik:…`, and give the
//! version of rquickjs in `Cargo.lock` to the stamp of a compiled program as `KVIK_RQUICKJS_VERSION`.

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let lock = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?).join("../../Cargo.lock");
    println!("cargo::rerun-if-changed={}", lock.display());
    let text = std::fs::read_to_string(&lock)?;
    let version = text
        .split("[[package]]")
        .find(|package| package.contains("\nname = \"rquickjs\"\n"))
        .and_then(|package| package.lines().find_map(|line| line.strip_prefix("version = \"")))
        .and_then(|version| version.strip_suffix('"'))
        .ok_or("Cargo.lock has no version of rquickjs")?;
    println!("cargo::rustc-env=KVIK_RQUICKJS_VERSION={version}");
    kvik_build::build("kvik")
}
