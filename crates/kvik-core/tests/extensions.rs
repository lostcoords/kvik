//! The install of an extension: it needs its dependencies first, and a runtime takes it once.
#![cfg(feature = "testing")]

use kvik_core::{BakedModules, Extension};

/// An extension with no baked modules and an empty native module `native`.
fn extension(name: &'static str, native: &'static str, dependencies: &'static [&'static str]) -> Extension {
    Extension {
        name,
        dependencies,
        modules: BakedModules::default(),
        native,
        groups: &[],
        globals: None,
    }
}

#[tokio::test(flavor = "local")]
async fn an_extension_installs_after_its_dependencies() {
    let runtime = kvik_core::testing::runtime("extensions-in-order").await;
    runtime.install(&extension("base", "test:base", &[])).await.unwrap();
    runtime.install(&extension("top", "test:top", &["base"])).await.unwrap();

    runtime.import("test:top").await.unwrap();
}

#[tokio::test(flavor = "local")]
#[should_panic(expected = "the extension top needs the extension base: install it first")]
async fn an_extension_without_its_dependencies_panics() {
    let runtime = kvik_core::testing::runtime("extensions-without-dependencies").await;
    runtime.install(&extension("top", "test:top", &["base"])).await.unwrap();
}

#[tokio::test(flavor = "local")]
#[should_panic(expected = "two tables give the built-in module test:base")]
async fn a_second_install_of_an_extension_panics() {
    let runtime = kvik_core::testing::runtime("extensions-twice").await;
    runtime.install(&extension("base", "test:base", &[])).await.unwrap();
    runtime.install(&extension("base", "test:base", &[])).await.unwrap();
}
