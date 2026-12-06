//! An extension: the built-in modules and the native module that one crate adds to a runtime, as a Deno extension
//! does. [`crate::Runtime::install`] adds it.

use crate::loader::BakedModules;
use crate::runtime::NativeGroup;

/// The built-in modules of one crate, its native module, and the module that installs its globals.
#[derive(Debug, Clone, Copy)]
pub struct Extension {
    /// The modules that `kvik_build::build` baked.
    pub modules: BakedModules,
    /// The name of the native module, such as `kvik:internal/web/native`.
    pub native: &'static str,
    /// The groups that put the functions of the native module on its object, at its first import. A group reads its
    /// state from the app data.
    pub groups: &'static [NativeGroup],
    /// The module that the install imports, which adds its globals.
    pub globals: Option<&'static str>,
}
