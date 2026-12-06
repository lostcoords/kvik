//! The terminal of a runtime with [`Terminal::Auto`](crate::Terminal::Auto): `Terminal.open` opens the terminal of
//! the process, and this module answers quit and suspend in place of a host. One runtime of the process holds the
//! terminal at a time. [`restore`] gives it back on each way out: a quit, the end of the input, a panic, and SIGHUP,
//! SIGINT, SIGQUIT, or SIGTERM here; an exit of the process through the host, which runs no drop.

use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};

use kvik_core::engine::Ctx;
use kvik_term::Input;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;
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

/// The thread of [`watch_signals`] runs.
static WATCHING: AtomicBool = AtomicBool::new(false);

/// The signals that end the process by default. Raw mode sends no SIGINT for ctrl+c, so these come from `kill` or from a
/// closed terminal window.
const ENDING_SIGNALS: [i32; 4] = [SIGHUP, SIGINT, SIGQUIT, SIGTERM];

/// Start a thread that restores the terminal at each signal of [`ENDING_SIGNALS`], then ends the process as the signal
/// does by default, so the shell sees the signal in the exit status. The thread needs no JavaScript, so a script in a
/// busy loop still ends. A second call does nothing.
fn watch_signals() -> io::Result<()> {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let mut signals = Signals::new(ENDING_SIGNALS).inspect_err(|_| WATCHING.store(false, Ordering::SeqCst))?;
    std::thread::Builder::new()
        .name("kvik-signals".to_owned())
        .spawn(move || {
            for signal in signals.forever() {
                restore();
                _ = signal_hook::low_level::emulate_default_handler(signal);
            }
        })?;
    Ok(())
}

/// A terminal that [`open_device`] opened, before the engine takes it.
pub(crate) struct Opened {
    display: Arc<Display>,
    requests: mpsc::UnboundedReceiver<DisplayRequest>,
    input_end: mpsc::UnboundedReceiver<io::Error>,
}

/// Open the terminal of the process: raw mode, the alternate screen, the probe, and the input reader. The probe waits up
/// to 1 s for the answers of the terminal, so an async caller runs this on a blocking thread.
pub(crate) fn open_device() -> io::Result<Opened> {
    let mut slot = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_some() {
        return Err(io::Error::other("another runtime has the terminal"));
    }
    watch_signals()?;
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
    Ok(Opened {
        display,
        requests,
        input_end,
    })
}

/// Give the display of `opened` to `frames`, and start the frame loop and the answers to the requests of the
/// JavaScript of `ctx`.
pub(crate) fn start(ctx: Ctx<'_>, frames: &Rc<Frames>, opened: Opened) {
    let Ok(handle) = kvik_core::native::state(ctx) else {
        return;
    };
    frames.set_display(Arc::clone(&opened.display));
    let (show, shown) = oneshot::channel();
    _ = show.send(());
    tokio::task::spawn_local(term::drive(
        handle,
        Rc::clone(frames),
        Arc::clone(&opened.display),
        shown,
        Some(ctx.hold()),
    ));
    tokio::task::spawn_local(serve(
        Rc::clone(frames),
        opened.display,
        opened.requests,
        opened.input_end,
    ));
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
