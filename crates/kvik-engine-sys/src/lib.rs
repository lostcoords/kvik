//! The raw C API of QuickJS-NG for kvik-engine: the bindings that bindgen makes from `quickjs.h`, and the
//! `static inline` functions of the header, which bindgen cannot translate, written in Rust for a 64-bit target.
//!
//! - `quickjs/` holds the C source of QuickJS-NG, unchanged, at the commit that `quickjs/VERSION` names.
//! - `src/bindings/` holds the output of bindgen 0.72 for `quickjs.bind.h`: one file for macOS and one for Linux.
//! - `src/inlines.rs` holds the inline functions.
//!
//! The bindings and the inline functions come from rquickjs-sys 0.15 (MIT); `NOTICE` holds its license.

#![no_std]

#[cfg(not(target_pointer_width = "64"))]
compile_error!("kvik-engine-sys supports only 64-bit targets");

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
compile_error!("kvik-engine-sys has bindings only for macOS and Linux");

#[cfg(target_os = "macos")]
include!("bindings/macos.rs");

#[cfg(target_os = "linux")]
include!("bindings/linux.rs");

include!("inlines.rs");
