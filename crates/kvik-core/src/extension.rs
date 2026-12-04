//! An extension: the built-in modules and the native module that one crate adds to a runtime, as a Deno extension
//! does. [`crate::Runtime::install`] adds it.

use crate::loader::BakedModules;
use crate::runtime::NativeGroup;

/// The built-in modules of one crate, its native module, and the module that installs its globals.
#[derive(Debug, Clone, Copy)]
pub struct Extension {
    /// The name that the `dependencies` of another extension give, such as `web`.
    pub name: &'static str,
    /// The extensions that a runtime must have first, because the modules of this one import theirs.
    pub dependencies: &'static [&'static str],
    /// The modules that `kvik_build::build` baked.
    pub modules: BakedModules,
    /// The name of the native module, such as `kvik:internal/web/native`.
    pub native: &'static str,
    /// The groups that put the functions of the native module on its object. A group reads its state from the app
    /// data, so a host stores the state before the install.
    pub groups: &'static [NativeGroup],
    /// The module that the install imports, so that it adds its globals.
    pub globals: Option<&'static str>,
}
