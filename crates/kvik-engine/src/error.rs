//! The failure of a call: an exception that waits in the context.

use std::fmt;

/// A call threw: its exception waits in the context until [`Ctx::catch`](crate::Ctx::catch) takes it, or until a
/// native function returns it to JavaScript.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thrown;

impl fmt::Display for Thrown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JavaScript exception was thrown")
    }
}

impl std::error::Error for Thrown {}

/// The result of a call of the engine.
pub type Result<T, E = Thrown> = std::result::Result<T, E>;
