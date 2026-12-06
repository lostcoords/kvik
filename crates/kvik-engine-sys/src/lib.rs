//! The raw C API of QuickJS-NG for kvik-engine: the bindings that bindgen makes from `quickjs.h`, and the
//! `static inline` functions of the header, which bindgen cannot translate, written in Rust for a 64-bit target.
//!
//! - `quickjs/` holds the C source of QuickJS-NG, unchanged, at the commit that `quickjs/VERSION` names.
//! - `src/bindings.rs` holds the output of `mise run bindgen` for `quickjs.bind.h`. bindgen reads the stub C headers of
//!   `bindgen-libc/` in place of a C library, so the output is the same for each 64-bit Unix target.
//! - `src/inlines.rs` holds the inline functions. Each one that reads a field of the union of a `JSValue` is safe: a
//!   value of QuickJS has all 8 bytes of the union set, and each bit pattern is valid for each field.
//!
//! The inline functions and the bindgen options come from rquickjs-sys 0.15 (MIT); `NOTICE` holds its license.

#![no_std]

#[cfg(not(all(unix, target_pointer_width = "64")))]
compile_error!("kvik-engine-sys supports only 64-bit Unix targets");

/// The release of QuickJS-NG in `quickjs/`: its commit, with the release that it follows.
pub const VERSION: &str = include_str!("../quickjs/VERSION");

include!("bindings.rs");

include!("inlines.rs");
