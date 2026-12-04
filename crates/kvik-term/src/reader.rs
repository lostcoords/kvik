//! The thread that reads the terminal and parses its bytes, and the poll, read, and size steps that the terminal
//! shares.

use std::fs::File;
use std::io::{self, PipeReader, PipeWriter, Read as _};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::termios;

use crate::event::{Event, Input};
use crate::parser::{Parsed, Parser};
use crate::screen::Size;
use crate::terminal::{Pixels, WindowSize};

/// The longest wait for the rest of a cut sequence, from its first byte. A legacy escape key waits this long, and a
/// kitty escape key does not wait.
const ASSEMBLY_TIMEOUT: Duration = Duration::from_millis(50);

/// The thread that passes each event of the terminal to a callback. It ends at a stop, at the end of the input, or
/// at a read error. [`Terminal`](crate::Terminal) owns it and stops it.
#[derive(Debug)]
pub(crate) struct Reader {
    /// The write end of a pipe that the thread polls. Its close stops the thread.
    stop: PipeWriter,
    thread: JoinHandle<()>,
}

impl Reader {
    /// Start a thread that reads `input` with `parser`, and calls `callback` first with the available size of `input`,
    /// then with `early`, and then with each event. A byte on `signals` gives the size again. An end of the input or a
    /// read error gives a last call with [`Input::Ended`]. A stop gives none.
    pub(crate) fn spawn(
        input: File,
        signals: PipeReader,
        parser: Parser,
        early: Vec<Event>,
        mut callback: impl FnMut(Input) + Send + 'static,
    ) -> io::Result<Self> {
        let (stopped, stop) = io::pipe()?;
        let thread = thread::Builder::new()
            .name("kvik-term input".to_owned())
            .spawn(move || {
                if let Err(error) = read_events(&input, &signals, &stopped, parser, early, &mut callback) {
                    callback(Input::Ended(error));
                }
            })?;
        Ok(Self { stop, thread })
    }

    /// Stop the thread and wait for it.
    pub(crate) fn stop(self) {
        drop(self.stop);
        _ = self.thread.join();
    }
}

/// Give the size of `input` and `early`, then read and parse `input` until a stop, which gives `Ok`. The end of the
/// input is an error of kind [`io::ErrorKind::UnexpectedEof`].
fn read_events(
    input: &File,
    signals: &PipeReader,
    stopped: &PipeReader,
    mut parser: Parser,
    early: Vec<Event>,
    callback: &mut impl FnMut(Input),
) -> io::Result<()> {
    if let Ok(size) = window_size(input) {
        callback(Input::Event(Event::Resize(size)));
    }
    for event in early {
        callback(Input::Event(event));
    }
    let mut buffer = [0; 4096];
    let mut assembly_deadline = None;
    let mut parsed = Vec::new();
    loop {
        if parser.waits() {
            let now = Instant::now();
            match assembly_deadline {
                None => assembly_deadline = Some(now + ASSEMBLY_TIMEOUT),
                Some(at) if at <= now => {
                    parsed.extend(parser.flush());
                    assembly_deadline = None;
                }
                Some(_) => {}
            }
        } else {
            assembly_deadline = None;
        }
        for result in parsed.drain(..) {
            if let Parsed::Event(event) = result {
                callback(Input::Event(event));
            }
        }
        let mut fds = [
            PollFd::new(&input, PollFlags::IN),
            PollFd::new(stopped, PollFlags::IN),
            PollFd::new(signals, PollFlags::IN),
        ];
        wait(
            &mut fds,
            assembly_deadline.map(|deadline| deadline.saturating_duration_since(Instant::now())),
        )?;
        if !fds[1].revents().is_empty() {
            return Ok(());
        }
        if !fds[2].revents().is_empty() {
            let _drained_signal_bytes = (&*signals).read(&mut [0; 64])?;
            if let Ok(size) = window_size(input) {
                callback(Input::Event(Event::Resize(size)));
            }
        }
        if fds[0].revents().is_empty() {
            continue;
        }
        let Some(read) = read_input(input, &mut buffer)? else {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the terminal input ended"));
        };
        let kept = parser.kept();
        parsed = parser.feed(&buffer[..read]);
        if parser.kept() != kept + read {
            assembly_deadline = None;
        }
    }
}

/// Wait until a file of `fds` is ready, or until `timeout` ends. A signal ends the wait early, so the caller checks
/// the ready flags again.
pub(crate) fn wait(fds: &mut [PollFd<'_>], timeout: Option<Duration>) -> io::Result<()> {
    let timeout = timeout.map(|timeout| Timespec {
        tv_sec: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(timeout.subsec_nanos()),
    });
    match poll(fds, timeout.as_ref()) {
        Ok(_) | Err(Errno::INTR) => {}
        Err(error) => return Err(error.into()),
    }
    if fds.iter().any(|fd| fd.revents().contains(PollFlags::NVAL)) {
        return Err(io::Error::other("the terminal device refuses poll"));
    }
    Ok(())
}

/// The size of the terminal device `device`. The size of a cell is the floor of the pixels of the device over its
/// cells.
pub(crate) fn window_size(device: &File) -> io::Result<WindowSize> {
    let size = termios::tcgetwinsize(device)?;
    let width = size.ws_xpixel.checked_div(size.ws_col).unwrap_or(0);
    let height = size.ws_ypixel.checked_div(size.ws_row).unwrap_or(0);
    Ok(WindowSize {
        cells: Size {
            columns: size.ws_col,
            rows: size.ws_row,
        },
        cell_pixels: (width > 0 && height > 0).then_some(Pixels { width, height }),
    })
}

/// Read once from the ready `input`. `None` is the end of the input.
pub(crate) fn read_input(mut input: &File, buffer: &mut [u8]) -> io::Result<Option<usize>> {
    loop {
        match input.read(buffer) {
            Ok(0) => return Ok(None),
            Ok(read) => return Ok(Some(read)),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            // External: Linux gives EIO, not an end of file, to a read of a terminal that hung up.
            Err(error) if error.raw_os_error() == Some(Errno::IO.raw_os_error()) => return Ok(None),
            Err(error) => return Err(error),
        }
    }
}
