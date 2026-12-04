//! The terminal of a runtime with [`Terminal::Auto`](crate::Terminal::Auto): the first `term.run` opens the terminal of
//! the process, and this module answers quit and suspend in place of a host. One runtime of the process holds the
//! terminal at a time. [`restore`] gives it back on each way out: a quit, the end of the input, and a panic here; an
//! exit of the process through the host, which runs no drop.

use std::io::{self, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, Once, PoisonError};

use kvik_term::Input;
use rquickjs::Ctx;
use tokio::sync::{mpsc, oneshot};

use crate::display::{Display, DisplayInput, DisplayRequest};
use crate::term::{self, Frames};

/// The open terminal and its display.
struct Open {
    terminal: kvik_term::Terminal,
    display: Arc<Display>,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

static PANIC_HOOK: Once = Once::new();

/// Open the terminal for the runtime of `ctx`, give its display to `frames`, and start the frame loop and the answers
/// to the requests of the JavaScript.
pub(crate) fn open(ctx: &Ctx<'_>, frames: &Rc<Frames>) -> io::Result<()> {
    let mut slot = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_some() {
        return Err(io::Error::other("another runtime has the terminal"));
    }
    let mut terminal = kvik_term::Terminal::open()?;
    let (display, requests) = Display::new(
        terminal.size()?.cells,
        Box::new(terminal.writer()?),
        terminal.capabilities(),
    )?;
    let (end, input_end) = mpsc::unbounded_channel();
    let events = Arc::clone(&display);
    terminal.start_reader(move |input| match input {
        Input::Event(event) => events.send(DisplayInput::Event(event)),
        Input::Ended(error) => _ = end.send(error),
    })?;
    *slot = Some(Open {
        terminal,
        display: Arc::clone(&display),
    });
    drop(slot);

    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(open) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take() {
                drop(open.terminal);
            }
            previous(info);
        }));
    });

    frames.set_display(Arc::clone(&display));
    let (show, shown) = oneshot::channel();
    _ = show.send(None);
    ctx.spawn(term::drive(ctx.clone(), Rc::clone(frames), Arc::clone(&display), shown));
    ctx.spawn(serve(Rc::clone(frames), display, requests, input_end));
    Ok(())
}

/// Give back the terminal that [`Terminal::Auto`](crate::Terminal::Auto) opened: wait for the frames that the writer
/// still writes, then leave the alternate screen and raw mode. Gives whether a terminal was open. A host calls it before
/// `std::process::exit`, which runs no drop. A quit and a panic call it too.
pub fn restore() -> bool {
    let Some(Open { terminal, display }) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return false;
    };
    display.hold(|| drop(terminal));
    true
}

/// Answer quit and suspend until a quit or the end of the input. Both end the frame loop and restore the terminal.
async fn serve(
    frames: Rc<Frames>,
    display: Arc<Display>,
    mut requests: mpsc::UnboundedReceiver<DisplayRequest>,
    mut input_end: mpsc::UnboundedReceiver<io::Error>,
) {
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                Some(DisplayRequest::Quit(text)) => {
                    close(&frames);
                    if let Some(text) = text {
                        _ = writeln!(io::stdout(), "{text}");
                    }
                    return;
                }
                Some(DisplayRequest::Suspend) => {
                    if let Some(open) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                        _ = display.hold(|| open.terminal.suspend());
                        display.forget_kitty_images();
                    }
                }
                Some(DisplayRequest::Host(_)) => {}
                None => return,
            },
            Some(_) = input_end.recv() => {
                close(&frames);
                return;
            }
        }
    }
}

/// End the frame loop of `frames`, then restore the terminal, so no later frame reaches the shell.
fn close(frames: &Frames) {
    frames.close();
    restore();
}
