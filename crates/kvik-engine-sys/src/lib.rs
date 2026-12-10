//! The raw C API of QuickJS-NG for kvik-engine: the bindings that bindgen makes from `quickjs.h`, and the
//! `static inline` functions of the header, which bindgen cannot translate, written in Rust for a 64-bit target.
//!
//! - `quickjs/` holds the C source of QuickJS-NG at the commit that `quickjs/VERSION` names, with the patches of
//!   `patches/` applied.
//! - `src/bindings.rs` holds the output of `mise run bindgen` for `quickjs.bind.h`. bindgen reads the stub C headers of
//!   `bindgen-libc/` in place of a C library, so the output is the same for each 64-bit Unix target.
//! - `src/inlines.rs` holds the inline functions. Each one that reads a field of the union of a `JSValue` is safe: a
//!   value of QuickJS has all 8 bytes of the union set, and each bit pattern is valid for each field.
//!
//! - `kvik.c` compiles `quickjs/quickjs.c` with the helpers of kvik, which read its module records:
//!   [`kvik_module_sync_check`], and with the JIT of `jit/`: [`kvik_jit_configure`].
//!
//! The inline functions and the bindgen options come from rquickjs-sys 0.15 (MIT); `NOTICE` holds its license.

#![no_std]

#[cfg(not(all(unix, target_pointer_width = "64")))]
compile_error!("kvik-engine-sys supports only 64-bit Unix targets");

/// The engine build: 16 hex digits of a hash of what decides the bytecode format (see `build.rs`). QuickJS reads only
/// bytecode of its own build, so two binaries with the same `ENGINE` read each other's bytecode.
pub const ENGINE: &str = env!("KVIK_ENGINE");

include!("bindings.rs");

include!("inlines.rs");

/// [`kvik_module_sync_check`]: the graph links and evaluates in one call.
pub const KVIK_SYNC_OK: core::ffi::c_int = 0;
/// [`kvik_module_sync_check`]: the graph reaches a module that links or evaluates now.
pub const KVIK_SYNC_CYCLE: core::ffi::c_int = 1;
/// [`kvik_module_sync_check`]: a module of the graph that has not run has a top-level `await`.
pub const KVIK_SYNC_ASYNC: core::ffi::c_int = 2;

unsafe extern "C" {
    /// Whether the graph of the compiled module `m`, the root left out, can link and evaluate in one call: one of
    /// [`KVIK_SYNC_OK`], [`KVIK_SYNC_CYCLE`], and [`KVIK_SYNC_ASYNC`]. A link that reaches a module that evaluates now
    /// breaks the engine.
    pub fn kvik_module_sync_check(m: *mut JSModuleDef) -> core::ffi::c_int;

    /// Turn the JIT of the process on or off, and its report on when `report` is not 0: at exit, the functions that
    /// ran most in the interpreter go to stderr with the reason that each one did not compile. Call it before the
    /// first call of a JavaScript function.
    pub fn kvik_jit_configure(enabled: core::ffi::c_int, report: core::ffi::c_int);
}
