//! The terminal interface of kvik: the display, the terminal natives of `kvik:internal/tui/native`, and the modules
//! `kvik:tui`, `kvik:internal/term`, and `kvik:internal/tui/*`. A host adds them to a runtime with [`install`].
//!
//! The terminal interface draws on a [`Display`] that the host owns, so a display outlives a reload: each new runtime
//! draws on the same display. A runtime draws nothing and takes no input until [`Tui::show`]. The display and the
//! host talk through [`DisplayInput::Host`] and [`DisplayRequest::Host`], whose values the host and its own
//! JavaScript define.

// `MODULES`: the built-in modules that `build.rs` baked from `modules/`.
mod baked {
    include!(concat!(env!("OUT_DIR"), "/baked.rs"));
}
mod auto;
mod display;
mod term;

use std::rc::Rc;
use std::sync::Arc;

use kvik_core::{Error, Extension, Runtime};
use rquickjs::Ctx;
use tokio::sync::oneshot;

pub use auto::restore;
pub use display::{Display, DisplayInput, DisplayRequest, FrameTiming};

/// The name of the native module of the terminal interface.
const NATIVE: &str = "kvik:internal/tui/native";

/// The terminal interface. Its modules need no other extension.
const EXTENSION: Extension = Extension {
    name: "tui",
    dependencies: &[],
    modules: baked::MODULES,
    native: NATIVE,
    groups: &[term::add],
    globals: None,
};

/// Starts the frame loop of one runtime. [`install`] gives it.
#[derive(Debug)]
pub struct Tui {
    show: Option<oneshot::Sender<Option<String>>>,
}

impl Tui {
    /// Start the frame loop on the display. Its start event has `snapshot` when the argument is `Some`. The inputs and
    /// the frames follow. Until this call, the runtime draws nothing and takes no input, so a reload can load a new
    /// runtime while the old one draws. A second call, or a call without a display, does nothing.
    pub fn show(&mut self, snapshot: Option<String>) {
        if let Some(show) = self.show.take() {
            // The frame loop has ended: the runtime has no display, or it stopped.
            _ = show.send(snapshot);
        }
    }
}

/// Where the terminal interface of a runtime draws.
#[derive(Debug)]
pub enum Terminal {
    /// No terminal: only the text helpers of `kvik:tui` work, and the drawing functions and `term.run` throw.
    None,
    /// The terminal of the process. The first `term.run` opens it, and kvik answers quit and suspend. A quit, the end
    /// of the input, and a panic restore it. A host that ends the process with `std::process::exit` calls [`restore`]
    /// first.
    Auto,
    /// The display of the host. The host answers the requests of the display, and [`Tui::show`] starts the frame loop.
    Host(Arc<Display>),
}

/// Add the terminal interface to `runtime`, before the first import of one of its modules. `terminal` says where it
/// draws.
///
/// # Errors
///
/// Returns [`Error::Stopped`] when the engine has ended, and [`Error::Script`] when the natives do not start.
///
/// # Panics
///
/// Panics when `runtime` has the terminal interface already.
pub async fn install(runtime: &Runtime, terminal: Terminal) -> Result<Tui, Error> {
    let (display, auto) = match terminal {
        Terminal::None => (None, false),
        Terminal::Auto => (None, true),
        Terminal::Host(display) => (Some(display), false),
    };
    let frames = Rc::new(term::Frames::new(display.clone(), auto));
    runtime.set_app_data(Rc::clone(&frames));
    runtime.set_app_data(term::Handler::default());
    runtime.install(&EXTENSION).await?;
    let Some(display) = display else {
        return Ok(Tui { show: None });
    };
    let (show, shown) = oneshot::channel();
    runtime
        .handle()
        .post(async move |ctx: Ctx<'_>| term::drive(ctx, frames, display, shown).await)
        .await?;
    Ok(Tui { show: Some(show) })
}
