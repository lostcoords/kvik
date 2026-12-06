//! The terminal interface on a test display: the natives of the frame loop, and `Terminal` of `kvik:tui`.
#![expect(clippy::unwrap_used, clippy::expect_used, reason = "a test fails by panicking")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use base64::Engine;
use kvik_core::engine::{Ctx, FromJs, Value};
use kvik_term::{
    Button, Capabilities, Code, Direction, Event, Key, Modifiers, Mouse, MouseKind, Pixels, Rgb, Size, WindowSize,
};
use tokio::sync::mpsc;

/// The size of a terminal of `columns` × `rows` cells that reports no pixels.
fn window(columns: u16, rows: u16) -> WindowSize {
    WindowSize {
        cells: Size { columns, rows },
        cell_pixels: None,
    }
}

/// A terminal with 24-bit color and no kitty images, outside tmux, that gave no background.
const TRUECOLOR: Capabilities = Capabilities {
    background: None,
    truecolor: true,
    tmux: false,
    kitty_images: false,
};

use kvik_core::{Options, Runtime, ScriptError};
use kvik_tui::{Display, DisplayInput, DisplayRequest, Tui};

/// A new empty folder for the test `name`, below the temporary folder.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir()
        .join(format!("kvik-tui-tests-{}", std::process::id()))
        .join(name);
    match std::fs::remove_dir_all(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        result => result.unwrap(),
    }
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// A runtime with the web globals and its cache in `folder`, which sends its faults to `faults`.
async fn runtime(folder: &Path, faults: mpsc::UnboundedSender<ScriptError>) -> Runtime {
    let runtime = Runtime::new(Options {
        cache: Some(folder.join("cache")),
        internal_imports: true,
        ..Options::default()
    })
    .unwrap();
    kvik_web::install(&runtime).await.unwrap();
    runtime.set_fault_function(move |fault| {
        _ = faults.send(fault);
    });
    runtime
}

/// Run the body of an async function, and return the value of its promise.
trait TestFromJs: Sized {
    fn read<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Result<Self, kvik_core::Error>;
}

impl TestFromJs for () {
    fn read<'js>(_ctx: Ctx<'js>, _value: &Value<'js>) -> Result<Self, kvik_core::Error> {
        Ok(())
    }
}
macro_rules! test_from_js { ($($type:ty),*) => { $(impl TestFromJs for $type { fn read<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Result<Self, kvik_core::Error> { kvik_core::error::caught(ctx, <$type as FromJs>::from_js(value)) } })* }; }
test_from_js!(bool, i32, u32, String);
impl TestFromJs for Vec<u32> {
    fn read<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Result<Self, kvik_core::Error> {
        let array = kvik_core::error::caught(ctx, kvik_core::engine::Array::from_js(value))?;
        (0..array.len())
            .map(|index| kvik_core::error::caught(ctx, array.get(index)))
            .collect()
    }
}
impl TestFromJs for Vec<Vec<u32>> {
    fn read<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Result<Self, kvik_core::Error> {
        let array = kvik_core::error::caught(ctx, kvik_core::engine::Array::from_js(value))?;
        (0..array.len())
            .map(|index| <Vec<u32> as TestFromJs>::read(ctx, &array.get(index).map_err(|_| kvik_core::Error::Stopped)?))
            .collect()
    }
}

async fn evaluate<T: TestFromJs + 'static>(runtime: &Runtime, body: &str) -> Result<T, kvik_core::Error> {
    let source = format!("globalThis.__kvik_test_value = undefined; globalThis.__kvik_test_error = undefined; Promise.resolve((async () => {{ {body} }})()).then(value => globalThis.__kvik_test_value = value, error => globalThis.__kvik_test_error = error);
");
    runtime.with(|ctx| kvik_core::error::caught(ctx, ctx.eval(&source, "test.js")).map(drop))?;
    kvik_core::wait_for_settled().await;
    runtime.with(|ctx| {
        let error: Value<'_> = kvik_core::error::caught(ctx, ctx.globals().get("__kvik_test_error"))?;
        if !error.is_undefined() {
            return Err(kvik_core::Error::Script(ScriptError::from_value(ctx, &error)));
        }
        let value: Value<'_> = kvik_core::error::caught(ctx, ctx.globals().get("__kvik_test_value"))?;
        T::read(ctx, &value)
    })
}

/// The next fault. A missing fault fails the test after five seconds.
async fn next_fault(faults: &mut mpsc::UnboundedReceiver<ScriptError>) -> ScriptError {
    tokio::time::timeout(Duration::from_secs(5), faults.recv())
        .await
        .unwrap()
        .unwrap()
}

/// A JavaScript function `names(calls)`: the name of the error that each call throws, or `none`.
const NAMES: &str = "const names = (calls) => calls.map((call) => {
       try { call(); return 'none'; } catch (error) { return error.name; }
     }).join(' ');";

/// An output that keeps what the frames write, and wakes a waiter at each flush. A closed gate holds each write, as a
/// slow terminal does, and a planned failure fails the next write.
#[derive(Clone, Default)]
struct Output {
    bytes: Arc<Mutex<Vec<u8>>>,
    flushed: Arc<tokio::sync::Notify>,
    gate: Arc<(Mutex<bool>, Condvar)>,
    fail: Arc<AtomicBool>,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let (closed, opened) = &*self.gate;
        drop(opened.wait_while(closed.lock().unwrap(), |closed| *closed).unwrap());
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.bytes.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.flushed.notify_one();
        Ok(())
    }
}

impl Output {
    /// The text that reached the output, after `display` wrote each frame.
    fn text(&self, display: &Display) -> String {
        display.hold(|| String::from_utf8_lossy(&self.bytes.lock().unwrap()).into_owned())
    }

    /// Forget the text that reached the output, after `display` wrote each frame.
    fn clear(&self, display: &Display) {
        display.hold(|| self.bytes.lock().unwrap().clear());
    }

    /// The text that reached the output so far, with no wait for the display.
    fn written(&self) -> String {
        String::from_utf8_lossy(&self.bytes.lock().unwrap()).into_owned()
    }

    /// Wait until the output holds `part` the `count`th time. A missing part fails the test after five seconds.
    async fn until(&self, part: &str, count: usize) {
        let seen = tokio::time::timeout(Duration::from_secs(5), async {
            while self.written().matches(part).count() < count {
                self.flushed.notified().await;
            }
        })
        .await;
        assert!(seen.is_ok(), "no {count} × {part:?} in {:?}", self.written());
    }

    /// Hold each later write until [`Output::open`].
    fn close(&self) {
        *self.gate.0.lock().unwrap() = true;
    }

    /// Let the writes go on.
    fn open(&self) {
        *self.gate.0.lock().unwrap() = false;
        self.gate.1.notify_all();
    }

    /// Wait until the runtime of `runtime` drew `count` frames.
    async fn frames(&self, runtime: &Runtime, count: i32) {
        let drawn = tokio::time::timeout(Duration::from_secs(5), async {
            while evaluate::<i32>(runtime, "return frames;").await.unwrap() < count {
                self.flushed.notified().await;
            }
        })
        .await;
        assert!(drawn.is_ok(), "the runtime did not draw {count} frames");
    }
}

/// Put the native module on the global object as `native`, and its frame loop as `term`, whose `run` takes an event and
/// a draw handler. Only the host imports an internal module.
async fn global_term(runtime: &Runtime) {
    evaluate::<()>(
        runtime,
        "globalThis.native = await import('kvik:internal/tui/native'); globalThis.term = {
           run: (handler) => native.termRun((event) => handler.event(event), () => handler.draw()),
           requestFrame: (delay = 0) => native.termRequestFrame(delay),
           text: native.termText,
           cursor: native.termCursor,
           copy: native.termCopy,
           quit: (text) => native.termQuit(text),
           suspend: native.termSuspend,
           get width() { return native.termSize()[0]; },
           get height() { return native.termSize()[1]; },
           get background() { return native.termBackground(); },
         };",
    )
    .await
    .unwrap();
}

/// Run `body` in a new runtime with no display and the global `term`, as the body of an async function.
async fn run_without_display(name: &str, body: &str) -> String {
    let (faults, _received) = mpsc::unbounded_channel();
    let runtime = runtime(&folder(name), faults).await;
    kvik_tui::install(&runtime, kvik_tui::Terminal::None).await.unwrap();
    global_term(&runtime).await;
    evaluate::<String>(&runtime, body).await.unwrap()
}

/// The runtime, its reports, its display, the output of the display, and the requests of the JavaScript.
type Started = (
    Runtime,
    mpsc::UnboundedReceiver<ScriptError>,
    Arc<Display>,
    Output,
    mpsc::UnboundedReceiver<DisplayRequest>,
);

/// Start a hidden runtime on a 20×3 display, with the global `term`, and run its frame loop. The handler keeps each event
/// in `seen` and counts the frames in `frames`. Each frame shows `globalThis.cursor`.
async fn hidden(name: &str) -> (Started, Tui) {
    let folder = folder(name);
    let output = Output::default();
    let size = Size { columns: 20, rows: 3 };
    let (display, requests) = Display::new(size, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (sender, reports) = mpsc::unbounded_channel();
    let (runtime, tui) = on_display(&folder, Arc::clone(&display), sender).await;
    global_term(&runtime).await;
    evaluate::<()>(
        &runtime,
        "globalThis.seen = [];
         globalThis.frames = 0;
         term.run({
           event: (event) => { seen.push(event); },
           draw: () => { frames += 1; term.text(0, 0, `frame ${frames}`, undefined, 0, term.width); term.cursor(globalThis.cursor); },
         });",
    )
    .await
    .unwrap();
    ((runtime, reports, display, output, requests), tui)
}

/// A runtime that sends its faults to `faults`, with a terminal interface on `display`.
async fn on_display(
    folder: &Path,
    display: Arc<Display>,
    faults: mpsc::UnboundedSender<ScriptError>,
) -> (Runtime, Tui) {
    let runtime = runtime(folder, faults).await;
    let tui = kvik_tui::install(&runtime, kvik_tui::Terminal::Host(display))
        .await
        .unwrap();
    (runtime, tui)
}

/// [`hidden`], shown with no snapshot. The call returns after the output wrote the start frame, so the next input draws
/// at once.
async fn started(name: &str) -> Started {
    let ((runtime, reports, display, output, requests), mut tui) = hidden(name).await;
    tui.show();
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return frames === 1;").await.unwrap());
    display.hold(|| ());
    (runtime, reports, display, output, requests)
}

fn key(character: char) -> DisplayInput {
    let mut key = Key::new(Code::Char(character));
    key.text = character.to_string();
    DisplayInput::Event(Event::Key(key))
}

fn wheel(direction: Direction, column: u16) -> DisplayInput {
    DisplayInput::Event(Event::Mouse(Mouse {
        column,
        row: 0,
        kind: MouseKind::Scroll(direction),
        modifiers: Modifiers::NONE,
    }))
}

#[tokio::test(flavor = "local")]
async fn a_cursor_shape_reaches_the_terminal_and_an_unknown_shape_throws() {
    let (runtime, _reports, display, output, _requests) = started("a_cursor_shape_reaches_the_terminal").await;
    output.clear(&display);
    evaluate::<()>(
        &runtime,
        "globalThis.cursor = { column: 2, row: 1, shape: 'bar' }; term.requestFrame();",
    )
    .await
    .unwrap();
    output.frames(&runtime, 2).await;
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 2);
    assert!(
        output.text(&display).contains("\x1b[2;3H\x1b[6 q\x1b[?25h"),
        "{:?}",
        output.text(&display)
    );
}

#[tokio::test(flavor = "local")]
async fn a_runtime_draws_and_takes_input_only_after_the_show() {
    let ((runtime, _reports, display, output, _requests), mut tui) =
        hidden("a_runtime_draws_and_takes_input_only_after_the_show").await;
    display.send(key('a'));
    kvik_core::wait_for_settled().await;
    assert_eq!(
        evaluate::<String>(&runtime, "return `${seen.length} ${frames}`;")
            .await
            .unwrap(),
        "0 0"
    );
    assert_eq!(output.text(&display), "");

    tui.show();
    kvik_core::wait_for_settled().await;
    assert!(
        evaluate::<bool>(&runtime, "return seen.length === 1 && frames === 1;")
            .await
            .unwrap()
    );
    let text = evaluate::<String>(&runtime, "return `${seen[0].type}:${seen[0].key}`;")
        .await
        .unwrap();
    assert_eq!(text, "key:a");
    assert!(output.text(&display).contains("frame 1"), "{:?}", output.text(&display));
}

#[tokio::test(flavor = "local")]
async fn a_batch_of_inputs_draws_one_frame() {
    let (runtime, _reports, display, _output, _requests) = started("a_batch_of_inputs_draws_one_frame").await;
    for character in ['a', 'b', 'c'] {
        display.send(key(character));
    }
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 3;").await.unwrap());
    let text = evaluate::<String>(
        &runtime,
        "return seen.map((event) => event.key).concat([frames]).join(' ');",
    )
    .await
    .unwrap();
    assert_eq!(text, "a b c 2");
}

#[tokio::test(flavor = "local")]
async fn the_frame_function_gets_each_frame_with_the_bytes_that_reach_the_output() {
    let (_runtime, _reports, display, output, _requests) =
        started("the_frame_function_gets_each_frame_with_the_bytes_that_reach_the_output").await;
    let timings = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&timings);
    display.set_frame_function(move |timing| kept.lock().unwrap().push(timing));
    output.clear(&display);

    for character in ['a', 'b'] {
        display.send(key(character));
        kvik_core::wait_for_settled().await;
        display.hold(|| ());
    }

    let timings = timings.lock().unwrap().clone();
    assert_eq!(timings.len(), 2, "{timings:?}");
    let reported: usize = timings.iter().map(|timing| timing.bytes).sum();
    assert_eq!(reported, display.hold(|| output.bytes.lock().unwrap().len()));
}

#[tokio::test(flavor = "local")]
async fn a_redraw_draws_a_frame_at_once_and_gives_the_handler_no_event() {
    let (runtime, _reports, display, _output, _requests) = started("a_redraw_draws_a_frame_at_once").await;
    display.send(DisplayInput::Redraw);
    kvik_core::wait_for_settled().await;
    let text = evaluate::<String>(&runtime, "return `${frames} ${seen.length}`;")
        .await
        .unwrap();
    assert_eq!(text, "2 0");
}

#[tokio::test(flavor = "local")]
async fn a_slow_output_skips_frames_but_not_events_and_its_end_draws_the_last_state() {
    let (runtime, _reports, display, output, _requests) = started("a_slow_output_skips_frames").await;
    display.hold(|| ());
    output.close();
    display.send(key('a'));
    kvik_core::wait_for_settled().await;
    display.send(key('b'));
    kvik_core::wait_for_settled().await;
    let text = evaluate::<String>(
        &runtime,
        "return `${seen.map((event) => event.key).join('')} ${frames}`;",
    )
    .await
    .unwrap();
    assert_eq!(text, "ab 2");

    output.open();
    display.hold(|| ());
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 3);
    let written = output.text(&display);
    assert!(written.ends_with("\x1b[1;7H3\x1b[0m\x1b[?2026l"), "{written:?}");
}

#[tokio::test(flavor = "local")]
async fn the_frame_after_a_failed_write_writes_every_cell() {
    let (runtime, _reports, display, output, _requests) = started("the_frame_after_a_failed_write").await;
    output.fail.store(true, Ordering::SeqCst);
    display.send(key('a'));
    kvik_core::wait_for_settled().await;
    output.clear(&display);
    display.send(key('b'));
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 3);
    let written = output.text(&display);
    assert!(
        written.contains("frame 3") && written.contains("\x1b[3;1H"),
        "{written:?}"
    );
}

#[tokio::test(flavor = "local")]
async fn a_copy_reaches_the_terminal() {
    let (runtime, _reports, display, output, _requests) = started("a_copy_reaches_the_terminal").await;
    output.clear(&display);
    evaluate::<()>(&runtime, "term.copy('hi');").await.unwrap();
    assert_eq!(output.text(&display), "\x1b]52;c;aGk=\x07");
}

#[tokio::test(flavor = "local")]
async fn a_hold_runs_after_the_waiting_frames_reach_the_output() {
    let (_runtime, _reports, display, output, _requests) = started("a_hold_runs_after_the_waiting_frames").await;
    display.hold(|| ());
    output.close();
    display.send(key('a'));
    kvik_core::wait_for_settled().await;
    assert!(!output.written().contains("\x1b[1;7H2"), "{:?}", output.written());
    let opener = output.clone();
    let opened = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        opener.open();
    });
    assert!(display.hold(|| output.written().contains("\x1b[1;7H2")));
    opened.join().unwrap();
}

#[tokio::test(flavor = "local")]
async fn asks_for_frames_give_one_frame() {
    let (runtime, _reports, _display, output, _requests) = started("asks_for_frames_give_one_frame").await;
    evaluate::<()>(&runtime, "term.requestFrame(); term.requestFrame(5);")
        .await
        .unwrap();
    output.frames(&runtime, 2).await;
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 2);
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(50)).await;
    tokio::time::resume();
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 2);
}

#[tokio::test(flavor = "local")]
async fn the_frame_of_an_input_answers_an_ask_of_its_handler() {
    let (runtime, _reports, display, _output, _requests) = started("the_frame_of_an_input_answers_an_ask").await;
    evaluate::<()>(
        &runtime,
        "const keep = seen.push.bind(seen); seen.push = (event) => { term.requestFrame(); return keep(event); };",
    )
    .await
    .unwrap();
    display.send(key('a'));
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 2);
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(50)).await;
    tokio::time::resume();
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 2);
}

#[tokio::test(flavor = "local")]
async fn an_ask_of_the_draw_gives_the_next_frame() {
    let (runtime, _reports, _display, output, _requests) = started("an_ask_of_the_draw_gives_the_next_frame").await;
    evaluate::<()>(
        &runtime,
        "globalThis.drawn = 0;
         const keep = term.text;
         term.text = (...args) => { drawn += 1; if (drawn < 3) term.requestFrame(); return keep(...args); };
         term.requestFrame();",
    )
    .await
    .unwrap();
    output.frames(&runtime, 4).await;
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 4);
}

#[tokio::test(flavor = "local")]
async fn a_focus_event_says_whether_the_window_has_the_focus() {
    let (runtime, _reports, display, _output, _requests) = started("a_focus_event_says_whether").await;
    display.send(DisplayInput::Event(Event::FocusLost));
    display.send(DisplayInput::Event(Event::FocusGained));
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 2;").await.unwrap());
    let text = evaluate::<String>(
        &runtime,
        "return seen.map((event) => `${event.type}:${event.focused}`).join(' ');",
    )
    .await
    .unwrap();
    assert_eq!(text, "focus:false focus:true");
}

#[tokio::test(flavor = "local")]
async fn a_motion_with_no_button_reaches_the_handler_and_draws_only_when_it_asks() {
    let (runtime, _reports, display, output, _requests) = started("a_motion_with_no_button").await;
    let motion = || {
        DisplayInput::Event(Event::Mouse(Mouse {
            column: 3,
            row: 1,
            kind: MouseKind::Motion,
            modifiers: Modifiers::NONE,
        }))
    };
    display.send(motion());
    kvik_core::wait_for_settled().await;
    assert_eq!(evaluate::<i32>(&runtime, "return seen.length;").await.unwrap(), 1);
    assert_eq!(evaluate::<i32>(&runtime, "return frames;").await.unwrap(), 1);

    evaluate::<()>(
        &runtime,
        "const keep = seen.push.bind(seen);
         seen.push = (event) => { term.requestFrame(); return keep(event); };",
    )
    .await
    .unwrap();
    display.send(motion());
    output.frames(&runtime, 2).await;

    evaluate::<()>(&runtime, "delete seen.push;").await.unwrap();
    display.send(motion());
    display.send(key('a'));
    output.frames(&runtime, 3).await;
}

#[tokio::test(flavor = "local")]
async fn a_throwing_handler_reports_and_the_next_event_runs() {
    let (runtime, mut reports, display, _output, _requests) =
        started("a_throwing_handler_reports_and_the_next_event_runs").await;
    evaluate::<()>(
        &runtime,
        "const keep = seen.push.bind(seen);
         let thrown = false;
         seen.push = (event) => { if (!thrown) { thrown = true; throw new Error('a broken handler'); } return keep(event); };",
    )
    .await
    .unwrap();
    display.send(key('a'));
    let fault = next_fault(&mut reports).await;
    assert!(fault.message.contains("a broken handler"), "{fault:?}");
    display.send(key('b'));
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 1;").await.unwrap());
    assert_eq!(evaluate::<String>(&runtime, "return seen[0].key;").await.unwrap(), "b");
}

#[tokio::test(flavor = "local")]
async fn each_event_of_a_batch_comes_alone_with_the_state_of_its_time() {
    let folder = folder("each_event_of_a_batch_comes_alone_with_the_state_of_its_time");
    let (display, _requests) =
        Display::new(Size { columns: 20, rows: 3 }, Box::new(Output::default()), TRUECOLOR).unwrap();
    let (sender, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), sender).await;
    tui.show();
    global_term(&runtime).await;
    for input in [
        wheel(Direction::Up, 1),
        wheel(Direction::Up, 1),
        DisplayInput::Event(Event::Resize(window(30, 4))),
        DisplayInput::Event(Event::Resize(window(40, 5))),
    ] {
        display.send(input);
    }
    evaluate::<()>(
        &runtime,
        "globalThis.seen = [];
         term.run({ event: (event) => { seen.push(`${event.type}@${term.width}`); }, draw() {} });",
    )
    .await
    .unwrap();
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 4;").await.unwrap());
    let text = evaluate::<String>(&runtime, "return seen.join(' ');").await.unwrap();
    assert_eq!(text, "wheel@20 wheel@20 resize@30 resize@40");
}

#[tokio::test(flavor = "local")]
async fn the_promise_reactions_of_an_event_run_before_the_next_event_and_the_frame() {
    let folder = folder("the_promise_reactions_of_an_event_run_before_the_next_event_and_the_frame");
    let (display, _requests) =
        Display::new(Size { columns: 20, rows: 3 }, Box::new(Output::default()), TRUECOLOR).unwrap();
    let (sender, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), sender).await;
    tui.show();
    global_term(&runtime).await;
    display.send(wheel(Direction::Up, 1));
    display.send(DisplayInput::Event(Event::Resize(window(30, 4))));
    evaluate::<()>(
        &runtime,
        "globalThis.seen = [];
         term.run({
           event: (event) => { seen.push(event.type); Promise.resolve().then(() => seen.push(`after ${event.type}`)); },
           draw() { seen.push('draw'); },
         });",
    )
    .await
    .unwrap();
    kvik_core::wait_for_settled().await;
    let text = evaluate::<String>(&runtime, "return seen.join(', ');").await.unwrap();
    assert_eq!(text, "wheel, after wheel, resize, after resize, draw");
}

#[tokio::test(flavor = "local")]
async fn a_resize_sets_the_size_before_its_event_and_writes_every_cell() {
    let (runtime, _reports, display, output, _requests) = started("a_resize_sets_the_size_before_its_event").await;
    evaluate::<()>(&runtime, "globalThis.widths = []; const keep = seen.push.bind(seen); seen.push = (event) => { widths.push(term.width); return keep(event); };")
        .await
        .unwrap();
    output.clear(&display);
    display.send(DisplayInput::Event(Event::Resize(window(30, 4))));
    kvik_core::wait_for_settled().await;
    assert!(
        evaluate::<bool>(&runtime, "return seen.length === 1 && frames === 2;")
            .await
            .unwrap()
    );
    let text = evaluate::<String>(
        &runtime,
        "return `${seen[0].w}x${seen[0].h} ${widths[0]} ${term.height}`;",
    )
    .await
    .unwrap();
    assert_eq!(text, "30x4 30 4");
    let written = output.text(&display);
    assert!(written.contains("frame 2"), "{written:?}");
    assert!(written.contains("\x1b[4;1H"), "{written:?}");
}

#[tokio::test(flavor = "local")]
async fn quit_and_suspend_reach_the_host_and_a_scheme_change_asks_for_the_background() {
    let (runtime, _reports, display, output, mut requests) = started("quit_and_suspend_reach_the_host").await;
    evaluate::<()>(&runtime, "term.quit(); term.quit('bye'); term.suspend();")
        .await
        .unwrap();
    assert_eq!(requests.recv().await, Some(DisplayRequest::Quit(None)));
    assert_eq!(
        requests.recv().await,
        Some(DisplayRequest::Quit(Some("bye".to_owned())))
    );
    assert_eq!(requests.recv().await, Some(DisplayRequest::Suspend));
    output.clear(&display);
    display.send(DisplayInput::Event(Event::SchemeChanged));
    display.send(key('x'));
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 1;").await.unwrap());
    assert!(
        output.text(&display).starts_with("\x1b]11;?\x1b\\"),
        "{:?}",
        output.text(&display)
    );
    assert_eq!(
        evaluate::<String>(&runtime, "return seen[0].type;").await.unwrap(),
        "key"
    );
}

#[tokio::test(flavor = "local")]
async fn a_background_event_comes_only_when_the_class_changes() {
    let (runtime, _reports, display, _output, _requests) =
        started("a_background_event_comes_only_when_the_class_changes").await;
    let black = Rgb {
        red: 0,
        green: 0,
        blue: 0,
    };
    let white = Rgb {
        red: 255,
        green: 255,
        blue: 255,
    };
    for color in [black, white, white] {
        display.send(DisplayInput::Event(Event::Background(color)));
    }
    display.send(key('x'));
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return seen.length === 2;").await.unwrap());
    let text = evaluate::<String>(
        &runtime,
        "return `${seen[0].background} ${term.background} ${seen[1].type}`;",
    )
    .await
    .unwrap();
    assert_eq!(text, "light light key");
}

#[tokio::test(flavor = "local")]
async fn a_frame_asked_before_the_run_waits_for_it() {
    let folder = folder("a_frame_asked_before_the_run_waits_for_it");
    let (display, _requests) =
        Display::new(Size { columns: 20, rows: 3 }, Box::new(Output::default()), TRUECOLOR).unwrap();
    let (sender, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, display, sender).await;
    tui.show();
    global_term(&runtime).await;
    evaluate::<()>(&runtime, "term.requestFrame();").await.unwrap();
    kvik_core::wait_for_settled().await;
    evaluate::<()>(
        &runtime,
        "globalThis.frames = 0; term.run({ event() {}, draw() { frames += 1; } });",
    )
    .await
    .unwrap();
    kvik_core::wait_for_settled().await;
    assert!(evaluate::<bool>(&runtime, "return frames === 1;").await.unwrap());
}

#[tokio::test(flavor = "local")]
async fn term_run_runs_once_and_draws_need_a_display() {
    let (runtime, _reports, _display, _output, _requests) = started("term_run_runs_once").await;
    let second = evaluate::<String>(
        &runtime,
        &format!("{NAMES} return names([() => term.run({{ event() {{}}, draw() {{}} }})]);"),
    )
    .await
    .unwrap();
    assert_eq!(second, "Error");
    drop(runtime);

    let without = run_without_display(
        "draws_need_a_display",
        &format!(
            "{NAMES}
             return names([() => term.text(0, 0, 'a', undefined, 0, 9), () => term.run({{ event() {{}}, draw() {{}} }}), () => term.width]);"
        ),
    )
    .await;
    assert_eq!(without, "Error Error Error");
}

#[tokio::test(flavor = "local")]
async fn styles_take_indices_hex_colors_and_reset() {
    let (runtime, _reports, _display, _output, _requests) = started("styles_take_indices_hex_colors_and_reset").await;
    let names = evaluate::<String>(
        &runtime,
        &format!(
            "{NAMES}
             return names([
               () => term.text(0, 0, 'a', {{ fg: 256 }}, 0, 9), () => term.text(0, 0, 'a', {{ fg: '#12345' }}, 0, 9),
               () => term.text(0, 0, 'a', {{ fg: '#12+456' }}, 0, 9), () => term.text(0, 0, 'a', {{ fg: 'red' }}, 0, 9),
               () => term.text(0, 0, 'a', {{ bold: 1 }}, 0, 9),
               () => term.text(0, 0, 'a', {{ fg: 3, bg: '#102030', underlineColor: 9, bold: true }}, 0, 9),
               () => term.text(0, 0, 'a', {{ bg: 'reset' }}, 0, 9), () => term.text(0, 0, 'a', null, 0, 9),
             ]);"
        ),
    )
    .await
    .unwrap();
    assert_eq!(names, "TypeError TypeError TypeError TypeError none none none none");
}

/// A PNG of 4 × 2 pixels.
const PNG: &str = "137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 2, 0, 0, 0, 240, \
    202, 234, 52, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 71, 12, 72, 236, 255, 0, 103, 178, 7, 249, \
    38, 56, 227, 143, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130";

/// A runtime on a display of 20 × 3 cells with `capabilities`, the globals of [`global_term`], and the
/// output of the display. Its folder is named `name`.
async fn image_runtime(name: &str, capabilities: Capabilities) -> (Runtime, Tui, Arc<Display>, Output) {
    let folder = folder(name);
    let output = Output::default();
    let size = Size { columns: 20, rows: 3 };
    let (display, _requests) = Display::new(size, Box::new(output.clone()), capabilities).unwrap();
    let (sender, _reports) = mpsc::unbounded_channel();
    let (runtime, tui) = on_display(&folder, Arc::clone(&display), sender).await;
    global_term(&runtime).await;
    (runtime, tui, display, output)
}

#[tokio::test(flavor = "local")]
async fn only_a_drawn_image_uploads_and_it_gets_a_placement_for_each_new_size_before_its_cells() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("only_a_drawn_image_uploads", images).await;
    evaluate::<()>(
        &runtime,
        &format!(
            "const image = await native.termCreateImage(Uint8Array.from([{PNG}]));
             globalThis.hidden = await native.termCreateImage(Uint8Array.from([{PNG}]));
             globalThis.image = image;
             globalThis.width = 4;
             globalThis.frames = 0;
             term.run({{
               event() {{}},
               draw: () => {{
                 frames += 1;
                 term.text(0, 2, String(frames), undefined, 0, 20);
                 native.termImage(0, 0, image.id, width, 1, [0, 0, 20, 3]);
               }},
             }});
             return [image.width, image.height];"
        ),
    )
    .await
    .unwrap();
    tui.show();
    output.until("\u{10eeee}", 1).await;
    evaluate::<()>(&runtime, "width = 6; term.requestFrame();")
        .await
        .unwrap();
    output.until("c=6,r=1", 1).await;
    evaluate::<()>(
        &runtime,
        "native.termDeleteImage(image.id); native.termDeleteImage(hidden.id);",
    )
    .await
    .unwrap();
    let written = output.text(&display);
    let count = |part: &str| written.matches(part).count();
    assert_eq!(
        [
            count("\x1b_Ga=t,f=100"),
            count("c=4,r=1"),
            count("c=6,r=1"),
            count("\x1b_Ga=d,d=I")
        ],
        [1, 1, 1, 1],
        "{written:?}"
    );
    let upload = written.find("\x1b_Ga=t").unwrap();
    let placement = written.find("\x1b_Ga=p,U=1").unwrap();
    assert!(
        upload < placement && placement < written.find('\u{10eeee}').unwrap(),
        "{written:?}"
    );
}

#[tokio::test(flavor = "local")]
async fn an_image_without_kitty_images_draws_half_blocks_of_two_pixels_for_each_cell() {
    let (runtime, mut tui, display, output) = image_runtime("an_image_draws_half_blocks", TRUECOLOR).await;
    evaluate::<()>(
        &runtime,
        &format!(
            "const image = await native.termCreateImage(Uint8Array.from([{PNG}]));
             globalThis.frames = 0;
             term.run({{
               event() {{}},
               draw: () => {{ frames += 1; native.termImage(1, 0, image.id, 4, 1, [0, 0, 3, 3]); }},
             }});"
        ),
    )
    .await
    .unwrap();
    tui.show();
    output.until("▀", 2).await;
    let written = output.text(&display);
    assert!(
        written.contains("\x1b[0;38;2;255;0;0;48;2;0;0;255m▀▀\x1b[0m"),
        "{written:?}"
    );
    assert!(!written.contains("\x1b_G"), "{written:?}");
}

#[tokio::test(flavor = "local")]
async fn after_a_suspend_only_a_drawn_kitty_image_uploads_again_before_its_placement() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("after_a_suspend_only_a_drawn_image", images).await;
    let shown = evaluate::<u32>(
        &runtime,
        &format!(
            "const shown = await native.termCreateImage(Uint8Array.from([{PNG}]));
             const hidden = await native.termCreateImage(Uint8Array.from([{PNG}]));
             globalThis.both = true;
             globalThis.frames = 0;
             term.run({{
               event() {{}},
               draw: () => {{
                 frames += 1;
                 term.text(0, 2, String(frames), undefined, 0, 20);
                 native.termImage(0, 0, shown.id, 4, 1, [0, 0, 20, 3]);
                 if (both) native.termImage(5, 0, hidden.id, 4, 1, [0, 0, 20, 3]);
               }},
             }});
             return shown.id;"
        ),
    )
    .await
    .unwrap();
    tui.show();
    output.until("\u{10eeee}\u{0305}\u{0305}", 2).await;
    evaluate::<()>(&runtime, "both = false;").await.unwrap();
    output.clear(&display);
    display.forget_kitty_images();
    evaluate::<()>(&runtime, "term.requestFrame();").await.unwrap();
    output.until("\x1b_Ga=p,U=1", 1).await;
    let written = output.text(&display);
    let upload = format!("\x1b_Ga=t,f=100,q=2,i={shown},");
    assert_eq!(written.matches("\x1b_Ga=t,f=100").count(), 1, "{written:?}");
    assert!(
        written.find(&upload).expect(&written) < written.find("\x1b_Ga=p").unwrap(),
        "{written:?}"
    );
}

/// The bytes of a black PNG of `width` × `height` pixels, as a list for JavaScript.
fn png_of(width: u32, height: u32) -> String {
    let mut png = Vec::new();
    image::RgbImage::new(width, height)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    png.iter().map(u8::to_string).collect::<Vec<_>>().join(", ")
}

#[tokio::test(flavor = "local")]
async fn a_live_image_uploads_each_frame_again_with_its_id_in_a_synchronized_block_that_places_it() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_image_uploads_each_frame", images).await;
    let id = evaluate::<u32>(
        &runtime,
        "globalThis.id = native.termCreateLiveImage();
         term.run({
           event() {},
           draw: () => {
             term.text(0, 2, 'static', undefined, 0, 20);
             native.termImage(0, 0, id, 4, 1, [0, 0, 20, 3]);
           },
         });
         return id;",
    )
    .await
    .unwrap();
    tui.show();
    output.until("static", 1).await;
    let empty = output.text(&display);
    assert!(!empty.contains('\u{10eeee}') && !empty.contains("\x1b_G"), "{empty:?}");

    let sizes = evaluate::<Vec<Vec<u32>>>(
        &runtime,
        &format!(
            "const first = await native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             const second = await native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             return [[first.width, first.height], [second.width, second.height]];",
            png_of(4, 2),
            png_of(8, 4)
        ),
    )
    .await
    .unwrap();
    assert_eq!(sizes, [[4, 2], [8, 4]]);
    let written = output.text(&display);
    let upload = format!("\x1b[?2026h\x1b_Ga=t,f=100,q=2,i={id},");
    let placement = format!("\x1b_Ga=p,U=1,q=2,i={id},p=1,c=4,r=1\x1b\\");
    let blocks: Vec<&str> = written.split(&upload).skip(1).collect();
    assert_eq!(blocks.len(), 2, "{written:?}");
    for block in &blocks {
        let end = block.find("\x1b[?2026l").expect(block);
        assert!(block.find(&placement).expect(block) < end, "{block:?}");
    }
    assert_eq!(written.matches("\x1b_Ga=t").count(), 2, "{written:?}");
    assert!(!written.contains("\x1b_Ga=d"), "{written:?}");

    display.forget_kitty_images();
    evaluate::<()>(&runtime, "term.requestFrame();").await.unwrap();
    output.until(&format!("\x1b_Ga=t,f=100,q=2,i={id},"), 3).await;

    evaluate::<()>(&runtime, "native.termDeleteImage(id);").await.unwrap();
    assert_eq!(output.text(&display).matches("\x1b_Ga=d,d=I").count(), 1);
}

#[tokio::test(flavor = "local")]
async fn a_live_image_of_a_terminal_takes_the_size_of_its_shown_frame_and_its_close_deletes_it() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_image_of_a_terminal", images).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, image } = await import('kvik:tui');
         globalThis.terminal = await Terminal.open({ onDraw: (canvas) => canvas.render(image(live, { width: 4 })) });
         globalThis.live = terminal.createLiveImage();",
    )
    .await
    .unwrap();
    tui.show();
    let size = evaluate::<Vec<u32>>(
        &runtime,
        &format!(
            "await live.update(Uint8Array.from([{}])); return [live.width, live.height];",
            png_of(4, 2)
        ),
    )
    .await
    .unwrap();
    assert_eq!(size, [4, 2]);
    assert_eq!(output.text(&display).matches("\x1b_Ga=t").count(), 1);

    evaluate::<()>(&runtime, "live.close();").await.unwrap();
    assert_eq!(output.text(&display).matches("\x1b_Ga=d,d=I").count(), 1);
}

#[tokio::test(flavor = "local")]
async fn a_live_image_shows_only_the_newest_frame_and_the_replaced_updates_resolve_without_a_size() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_image_shows_only_the_newest", images).await;
    tui.show();
    let results = evaluate::<String>(
        &runtime,
        &format!(
            "const id = native.termCreateLiveImage();
             const first = native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             const second = native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             const third = native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             const replaced = [await second, await first];
             term.run({{ event() {{}}, draw: () => native.termImage(0, 0, id, 4, 1, [0, 0, 20, 3]) }});
             return JSON.stringify([...replaced, await third]);",
            png_of(4, 2),
            png_of(2, 4),
            png_of(6, 2)
        ),
    )
    .await
    .unwrap();
    assert_eq!(results, r#"[null,null,{"width":6,"height":2}]"#);
    let written = output.text(&display);
    assert_eq!(written.matches("\x1b_Ga=t").count(), 1, "{written:?}");
}

#[tokio::test(flavor = "local")]
async fn a_live_frame_whose_pixels_do_not_decode_resolves_without_a_size_and_a_later_frame_shows() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_frame_whose_pixels_do_not_decode", images).await;
    tui.show();
    let good = png_of(4, 2);
    let bytes: Vec<&str> = good.split(", ").collect();
    let cut = bytes[..bytes.len() - 20].join(", ");
    let results = evaluate::<String>(
        &runtime,
        &format!(
            "const id = native.termCreateLiveImage();
             term.run({{ event() {{}}, draw: () => native.termImage(0, 0, id, 4, 1, [0, 0, 20, 3]) }});
             const cut = await native.termUpdateLiveImage(id, Uint8Array.from([{cut}]));
             const good = await native.termUpdateLiveImage(id, Uint8Array.from([{good}]));
             return JSON.stringify([cut, good]);"
        ),
    )
    .await
    .unwrap();
    assert_eq!(results, r#"[null,{"width":4,"height":2}]"#);
    assert_eq!(output.text(&display).matches("\x1b_Ga=t").count(), 1);
}

#[tokio::test(flavor = "local")]
async fn a_live_frame_that_shows_already_uploads_after_the_cells_of_its_frame() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_frame_uploads_after_the_cells", images).await;
    let id = evaluate::<u32>(
        &runtime,
        "globalThis.id = native.termCreateLiveImage();
         globalThis.frames = 0;
         term.run({
           event() {},
           draw: () => {
             frames += 1;
             term.text(0, 2, `frame ${frames}`, undefined, 0, 20);
             native.termImage(0, 0, id, 4, 1, [0, 0, 20, 3]);
           },
         });
         return id;",
    )
    .await
    .unwrap();
    tui.show();
    output.until("frame 1", 1).await;
    let frames = evaluate::<u32>(
        &runtime,
        &format!(
            "await native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             await native.termUpdateLiveImage(id, Uint8Array.from([{}]));
             return frames;",
            png_of(4, 2),
            png_of(8, 4)
        ),
    )
    .await
    .unwrap();
    let written = output.text(&display);
    let upload = format!("\x1b[?2026h\x1b_Ga=t,f=100,q=2,i={id},");
    let uploads: Vec<usize> = written.match_indices(&upload).map(|(at, _)| at).collect();
    assert_eq!(uploads.len(), 2, "{written:?}");
    let first_cells = written.find('\u{10eeee}').unwrap();
    assert!(uploads[0] < first_cells, "{written:?}");
    let before_second = &written[..uploads[1]];
    assert!(before_second.ends_with("\x1b[?2026l"), "{written:?}");
    let frame_start = before_second.rfind("\x1b[?2026h").unwrap();
    assert!(
        before_second[frame_start..].contains(&format!("\x1b[3;7H{frames}")),
        "{written:?}"
    );
}

/// The size in pixels of the last PNG that `written` uploads as the image `id`, in one chunk or more.
fn last_upload_size(written: &str, id: u32) -> (u32, u32) {
    let upload = format!("\x1b_Ga=t,f=100,q=2,i={id},m=");
    let mut rest = &written[written.rfind(&upload).expect(written) + upload.len()..];
    let mut data = String::new();
    loop {
        let (more, after) = rest.split_at(1);
        let end = after.find("\x1b\\").unwrap();
        data.push_str(&after[1..end]);
        if more == "0" {
            break;
        }
        rest = after[end + 2..].strip_prefix("\x1b_Gm=").unwrap();
    }
    let png = base64::prelude::BASE64_STANDARD.decode(data).unwrap();
    let image = image::load_from_memory(&png).unwrap();
    (image.width(), image.height())
}

#[tokio::test(flavor = "local")]
async fn an_image_uploads_to_fit_the_cells_of_its_first_draw_but_not_past_the_longest_side() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("an_image_uploads_to_fit_its_cells", images).await;
    display.send(DisplayInput::Event(Event::Resize(WindowSize {
        cells: Size { columns: 20, rows: 3 },
        cell_pixels: Some(Pixels { width: 10, height: 10 }),
    })));
    let ids = evaluate::<Vec<u32>>(
        &runtime,
        &format!(
            "const bytes = Uint8Array.from([{}]);
             const small = await native.termCreateImage(bytes);
             const large = await native.termCreateImage(bytes);
             term.run({{
               event() {{}},
               draw: () => {{
                 native.termImage(0, 0, small.id, 2, 1, [0, 0, 20, 3]);
                 native.termImage(0, 1, large.id, 200, 100, [0, 0, 20, 3]);
               }},
             }});
             return [small.id, large.id];",
            png_of(1000, 500)
        ),
    )
    .await
    .unwrap();
    tui.show();
    output.until("m=0;", 2).await;
    let (small, large) = (ids[0], ids[1]);
    let written = output.text(&display);
    assert_eq!(last_upload_size(&written, small), (20, 10));
    assert_eq!(last_upload_size(&written, large), (768, 384));
}

#[tokio::test(flavor = "local")]
async fn a_live_frame_fits_the_last_draw_with_cells_and_an_empty_draw_does_not_shrink_it() {
    let images = Capabilities {
        kitty_images: true,
        ..TRUECOLOR
    };
    let (runtime, mut tui, display, output) = image_runtime("a_live_frame_fits_the_last_draw", images).await;
    display.send(DisplayInput::Event(Event::Resize(WindowSize {
        cells: Size { columns: 20, rows: 3 },
        cell_pixels: Some(Pixels { width: 10, height: 10 }),
    })));
    let id = evaluate::<u32>(
        &runtime,
        "globalThis.id = native.termCreateLiveImage();
         globalThis.frames = 0;
         globalThis.rows = 0;
         term.run({
           event() {},
           draw: () => {
             frames += 1;
             term.text(0, 2, `frame ${frames}`, undefined, 0, 20);
             native.termImage(0, 0, id, 2, rows, [0, 0, 20, 3]);
           },
         });
         return id;",
    )
    .await
    .unwrap();
    tui.show();
    output.frames(&runtime, 1).await;
    let update = format!(
        "await native.termUpdateLiveImage(id, Uint8Array.from([{}]));",
        png_of(100, 50)
    );

    evaluate::<()>(&runtime, &update).await.unwrap();
    assert_eq!(last_upload_size(&output.text(&display), id), (100, 50));

    let drawn = evaluate::<i32>(&runtime, "rows = 1; term.requestFrame(); return frames;")
        .await
        .unwrap();
    output.frames(&runtime, drawn + 1).await;
    evaluate::<()>(&runtime, &update).await.unwrap();
    assert_eq!(last_upload_size(&output.text(&display), id), (20, 10));

    let drawn = evaluate::<i32>(&runtime, "rows = 0; term.requestFrame(); return frames;")
        .await
        .unwrap();
    output.frames(&runtime, drawn + 1).await;
    evaluate::<()>(&runtime, &update).await.unwrap();
    assert_eq!(last_upload_size(&output.text(&display), id), (20, 10));
}

#[tokio::test(flavor = "local")]
async fn a_terminal_binds_no_quit_key_and_a_close_of_the_program_quits() {
    let folder = folder("a_terminal_binds_no_quit_key_and_a_close_of_the_program_quits");
    let output = Output::default();
    let (display, mut requests) =
        Display::new(Size { columns: 20, rows: 3 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, _received) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal } = await import('kvik:tui');
         globalThis.quitKey = '';
         globalThis.terminal = await Terminal.open({
           onKey: (event) => { if (event.ctrlKey && event.key === quitKey) terminal.close(); },
           onDraw: (canvas) => canvas.text(0, 0, `Hello ${canvas.width}`),
         });",
    )
    .await
    .unwrap();
    tui.show();
    output.until("Hello 20", 1).await;
    let mut ctrl_c = Key::new(Code::Char('c'));
    ctrl_c.modifiers = Modifiers::CTRL;
    let mut ctrl_z = Key::new(Code::Char('z'));
    ctrl_z.modifiers = Modifiers::CTRL;
    for key in [&ctrl_c, &ctrl_c, &ctrl_z] {
        display.send(DisplayInput::Event(Event::Key(key.clone())));
    }
    kvik_core::wait_for_settled().await;
    assert!(
        requests.try_recv().is_err(),
        "an unbound ctrl+c or ctrl+z reached the host"
    );

    evaluate::<()>(&runtime, "quitKey = 'c';").await.unwrap();
    display.send(DisplayInput::Event(Event::Key(ctrl_c)));
    let request = tokio::time::timeout(Duration::from_secs(5), requests.recv()).await;
    assert_eq!(request.ok().flatten(), Some(DisplayRequest::Quit(None)));
}

#[tokio::test(flavor = "local")]
async fn the_native_module_declares_the_names_that_it_exports() {
    const NATIVE: &str = "kvik:internal/tui/native";
    let (faults, _received) = mpsc::unbounded_channel();
    let runtime = runtime(&folder("the_native_module_declares_the_names_that_it_exports"), faults).await;
    kvik_tui::install(&runtime, kvik_tui::Terminal::None).await.unwrap();

    kvik_core::testing::assert_native_declaration(&runtime, NATIVE, include_str!("../types/native.d.ts")).await;
}

/// A runtime on a 20×3 host display, whose `globalThis.terminal` is a `Terminal` that keeps each key and each mouse
/// event in `keys` and
/// counts its draws in `draws`, shown.
async fn terminal_on_display(name: &str) -> (Runtime, Arc<Display>) {
    let folder = folder(name);
    let output = Output::default();
    let size = Size { columns: 20, rows: 3 };
    let (display, _requests) = Display::new(size, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (sender, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), sender).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal } = await import('kvik:tui');
         globalThis.keys = [];
         globalThis.draws = 0;
         globalThis.terminal = await Terminal.open({
           onKey: (event) => { keys.push(event.key + (event.ctrlKey ? '+ctrl' : '') + (event.text === '' ? '' : `(${event.text})`)); },
           onMouse: (event) => { keys.push(`${event.type}@${event.column},${event.row}:${event.button}/${event.buttons}/${event.deltaX},${event.deltaY}${event.ctrlKey ? '+ctrl' : ''}`); },
           onDraw: (canvas) => { draws += 1; canvas.text(0, 0, `keys ${keys.length}`); },
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;
    display.hold(|| ());
    (runtime, display)
}

#[tokio::test(flavor = "local")]
async fn a_terminal_gives_each_mouse_event_with_the_names_of_the_web() {
    let (runtime, display) = terminal_on_display("a_terminal_gives_each_mouse_event_with_the_names_of_the_web").await;
    for (kind, modifiers) in [
        (MouseKind::Press(Button::Right), Modifiers::CTRL),
        (MouseKind::Drag(Button::Middle), Modifiers::NONE),
        (MouseKind::Release(Button::Extra(9)), Modifiers::NONE),
        (MouseKind::Motion, Modifiers::NONE),
        (MouseKind::Scroll(Direction::Up), Modifiers::NONE),
        (MouseKind::Scroll(Direction::Right), Modifiers::NONE),
    ] {
        display.send(DisplayInput::Event(Event::Mouse(Mouse {
            column: 4,
            row: 2,
            kind,
            modifiers,
        })));
    }
    kvik_core::wait_for_settled().await;

    assert_eq!(
        evaluate::<String>(&runtime, "return keys.join(' ');").await.unwrap(),
        "mousedown@4,2:2/2/0,0+ctrl mousemove@4,2:0/4/0,0 mouseup@4,2:4/0/0,0 mousemove@4,2:0/0/0,0 \
         wheel@4,2:0/0/0,-1 wheel@4,2:0/0/1,0"
    );
}

#[tokio::test(flavor = "local")]
async fn a_terminal_gives_each_key_with_the_names_of_the_web() {
    let (runtime, display) = terminal_on_display("a_terminal_gives_each_key_with_the_names_of_the_web").await;
    let mut ctrl_a = Key::new(Code::Char('a'));
    ctrl_a.modifiers = Modifiers::CTRL;
    let mut shifted = Key::new(Code::Char('a'));
    shifted.text = "A".to_owned();
    for key in [
        Key::new(Code::Up),
        Key::new(Code::Escape),
        Key::new(Code::Enter),
        Key::new(Code::F(5)),
        ctrl_a,
        shifted,
    ] {
        display.send(DisplayInput::Event(Event::Key(key)));
    }
    kvik_core::wait_for_settled().await;

    let keys = evaluate::<String>(&runtime, "return `${keys.join(' ')} | ${draws}`;")
        .await
        .unwrap();
    assert_eq!(keys, "ArrowUp Escape Enter F5 a+ctrl A(A) | 2");
}

#[tokio::test(flavor = "local")]
async fn a_terminal_opens_only_through_open_and_with_a_terminal() {
    let result = run_without_display(
        "a_terminal_opens_only_through_open_and_with_a_terminal",
        "const { Terminal } = await import('kvik:tui');
         const opened = await Terminal.open().then(() => 'opened', (error) => error.message);
         let made;
         try { new Terminal(); made = 'made'; } catch (error) { made = `${error.name}: ${error.message}`; }
         return `${opened} | ${made}`;",
    )
    .await;

    assert_eq!(
        result,
        "the runtime has no terminal display | TypeError: Illegal constructor: use Terminal.open"
    );
}

#[tokio::test(flavor = "local")]
async fn render_draws_a_tree_and_gives_each_paint_element_its_rect() {
    let folder = folder("render_draws_a_tree_and_gives_each_paint_element_its_rect");
    let output = Output::default();
    let size = Size { columns: 20, rows: 4 };
    let (display, _requests) = Display::new(size, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, box, paint, column, row, text } = await import('kvik:tui');
         globalThis.rects = [];
         await Terminal.open({
           onDraw: (screen) => screen.render(
             column([
               text('title', { style: { fg: '#a8cfa0' } }),
               row([
                 box(text('in box'), { title: 'B', width: 10 }),
                 paint((part) => { rects.push(`${part.width}x${part.height}`); part.text(0, 0, 'drawn'); }, { grow: 1 }),
               ], { grow: 1 }),
             ]),
           ),
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let text = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    for part in ["title", "┌B", "in box", "drawn"] {
        assert!(text.contains(part), "no {part:?} in {text:?}");
    }
    assert_eq!(
        evaluate::<String>(&runtime, "return rects.join(' ');").await.unwrap(),
        "10x3"
    );
    let title = text.find("title").unwrap();
    let before = &text[text[..title].rfind('H').unwrap_or(0)..title];
    assert!(
        before.contains("38;2;"),
        "the theme color of the title is missing: {before:?}"
    );
}

#[tokio::test(flavor = "local")]
async fn render_gives_equal_styles_one_cell_and_different_styles_their_own() {
    let folder = folder("render_gives_equal_styles_one_cell_and_different_styles_their_own");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 4 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, column, text } = await import('kvik:tui');
         await Terminal.open({
           onDraw: (screen) => screen.render(column([
             text('red1', { style: { fg: '#ff0000' } }),
             text('red2', { style: { fg: '#ff0000' } }),
             text('green', { style: { fg: '#00ff00', bold: true } }),
             text('plain'),
           ])),
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let text = output.text(&display);
    let style_of = |word: &str| {
        let at = text.find(word).unwrap();
        let start = text[..at].rfind('H').unwrap_or(0);
        text[start..at].to_owned()
    };
    assert!(style_of("red1").contains("38;2;255;0;0"), "{text:?}");
    assert!(style_of("red2").contains("38;2;255;0;0"), "{text:?}");
    assert!(style_of("green").contains("38;2;0;255;0"), "{text:?}");
    assert!(
        !style_of("plain").contains("255;0;0") && !style_of("plain").contains("0;255;0"),
        "{text:?}"
    );
}

#[tokio::test(flavor = "local")]
async fn a_later_style_of_a_list_wins_per_field_and_a_hex_color_shows_in_256_colors_without_truecolor() {
    let folder = folder("a_later_style_of_a_list_wins_per_field");
    let output = Output::default();
    let colors256 = Capabilities {
        truecolor: false,
        ..TRUECOLOR
    };
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 3 }, Box::new(output.clone()), colors256).unwrap();
    let (faults, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal } = await import('kvik:tui');
         globalThis.thrown = '';
         await Terminal.open({
           onDraw: (screen) => {
             screen.text(0, 0, 'a', [{ fg: '#ff0000', bold: true }, { bold: false }]);
             screen.text(0, 1, 'b', [{ fg: 3, italic: true }, { fg: 'reset' }]);
             try { screen.text(0, 2, 'c', 'markdown.strong'); } catch (error) { thrown = error.name; }
           },
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let text = output.text(&display);
    let style_of = |word: &str| {
        let at = text.find(word).unwrap();
        text[text[..at].rfind("\x1b[").unwrap()..at].to_owned()
    };
    assert_eq!(style_of("a"), "\x1b[0;38;5;196m");
    assert_eq!(style_of("b"), "\x1b[0;3m");
    assert_eq!(
        evaluate::<String>(&runtime, "return thrown;").await.unwrap(),
        "TypeError"
    );
}

#[tokio::test(flavor = "local")]
async fn an_image_element_draws_its_bitmap_in_the_rows_of_its_aspect() {
    let folder = folder("an_image_element_draws_its_bitmap_in_the_rows_of_its_aspect");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 20, rows: 4 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        &format!(
            "const {{ Terminal, column, image, text }} = await import('kvik:tui');
             const terminal = await Terminal.open({{
               onDraw: (screen) => screen.render(column([image(globalThis.bitmap, {{ width: 4 }}), text('below')])),
             }});
             globalThis.bitmap = await terminal.createImageBitmap(Uint8Array.from([{PNG}]));
             terminal.requestFrame();"
        ),
    )
    .await
    .unwrap();
    tui.show();
    output.until("▀", 2).await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    assert!(
        written.contains("\x1b[1;1H\x1b[0;38;2;255;0;0;48;2;0;0;255m▀▀▀▀\x1b[0m"),
        "{written:?}"
    );
    assert!(
        written.contains("\x1b[2;1Hbelow"),
        "the text is not on the row below the image: {written:?}"
    );
}

#[tokio::test(flavor = "local")]
async fn a_list_shows_its_selected_item_and_gives_its_state_the_scroll() {
    let folder = folder("a_list_shows_its_selected_item_and_gives_its_state_the_scroll");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 4 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, ListState, column, list, text } = await import('kvik:tui');
         globalThis.state = new ListState(6);
         const items = Array.from({ length: 100000 }, (_, index) => `item ${index}`);
         await Terminal.open({
           onDraw: (screen) => screen.render(column([text('head'), list(items, { state, grow: 1 })])),
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    for (row, item) in [(2, "item 4"), (3, "item 5")] {
        assert!(
            written.contains(&format!("\x1b[{row};1H{item}")),
            "no {item} on row {row}: {written:?}"
        );
    }
    let selected = written.find("item 6").unwrap();
    let before = &written[written[..selected].rfind('H').unwrap()..selected];
    assert!(
        before.contains(";7m") || before.contains("[7m"),
        "the selected row is not reverse: {before:?}"
    );
    assert_eq!(
        evaluate::<String>(
            &runtime,
            "return `${state.selectedIndex} ${state.scroll} ${state.height} ${state.length}`;"
        )
        .await
        .unwrap(),
        "6 4 3 100000"
    );
}

#[tokio::test(flavor = "local")]
async fn a_list_keeps_a_scroll_past_the_cells_of_a_screen() {
    let folder = folder("a_list_keeps_a_scroll_past_the_cells_of_a_screen");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 2 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, ListState, list } = await import('kvik:tui');
         globalThis.state = new ListState();
         state.scroll = 70000;
         const items = Array.from({ length: 100000 }, (_, index) => `item ${index}`);
         await Terminal.open({ onDraw: (screen) => screen.render(list(items, { state })) });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    assert!(
        written.contains("\x1b[1;1Hitem 70000"),
        "no item 70000 on top: {written:?}"
    );
    assert_eq!(
        evaluate::<String>(&runtime, "return `${state.selectedIndex} ${state.scroll}`;")
            .await
            .unwrap(),
        "-1 70000"
    );
}

#[tokio::test(flavor = "local")]
async fn a_render_of_an_unknown_element_throws_a_type_error() {
    let folder = folder("a_render_of_an_unknown_element_throws_a_type_error");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 2 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, _reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, column } = await import('kvik:tui');
         globalThis.thrown = 'no throw';
         await Terminal.open({
           onDraw(screen) {
             try {
               screen.render(column([{ kind: 'grid' }]));
             } catch (error) {
               thrown = `${error.name}: ${error.message}`;
             }
           },
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    assert_eq!(
        evaluate::<String>(&runtime, "return thrown;").await.unwrap(),
        "TypeError: unknown element kind \"grid\""
    );
}

#[tokio::test(flavor = "local")]
async fn a_terminal_shows_the_title_the_cursor_and_lone_surrogates_of_the_program() {
    let folder = folder("a_terminal_shows_the_title_and_the_cursor_of_the_program");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 12, rows: 4 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, box, spacer } = await import('kvik:tui');
         globalThis.terminal = await Terminal.open({
           onDraw: (screen) => { screen.render(box(spacer(), { title: 'Empty' })); screen.text(1, 2, 'x\\ud800'); },
         });
         terminal.title = 'Kvik\\ud800';
         terminal.cursor = { column: 2, row: 1, shape: 'bar' };",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    for part in [
        "\x1b]2;Kvik\u{fffd}\x1b\\",
        "┌Empty",
        "x\u{fffd}",
        "\x1b[2;3H\x1b[6 q\x1b[?25h",
    ] {
        assert!(written.contains(part), "no {part:?} in {written:?}");
    }
}

#[tokio::test(flavor = "local")]
async fn a_list_state_moves_its_selection_by_the_keys_of_a_list() {
    let result = run_without_display(
        "a_list_state_moves_its_selection_by_the_keys_of_a_list",
        "const { ListState } = await import('kvik:tui');
         const state = new ListState();
         const steps = [`new:${state.selectedIndex}`];
         state.selectNext();
         steps.push(`empty:${state.selectedIndex}`);
         state.height = 10;
         state.length = 15;
         const key = (name) => ({ type: 'key', key: name, text: '', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, superKey: false, hyperKey: false });
         for (const name of ['ArrowDown', 'ArrowDown', 'PageDown', 'PageDown', 'ArrowDown', 'ArrowUp', 'PageUp', 'End', 'Home', 'ArrowUp', 'x']) {
           const moved = state.handleKey(key(name));
           steps.push(`${name}:${moved ? state.selectedIndex : 'no'}`);
         }
         state.select(-1);
         steps.push(`none:${state.selectedIndex}`);
         return steps.join(' ');",
    )
    .await;

    assert_eq!(
        result,
        "new:-1 empty:-1 ArrowDown:0 ArrowDown:1 PageDown:10 PageDown:14 ArrowDown:14 ArrowUp:13 PageUp:4 End:14 \
         Home:0 ArrowUp:0 x:no none:-1"
    );
}

/// A JavaScript function `key(name, modifiers)`: a key event of `Terminal`, whose text is `name` for one character.
const KEY: &str = "const key = (name, modifiers = {}) => ({
       type: 'key', key: name,
       text: [...name].length === 1 && !modifiers.ctrlKey && !modifiers.altKey ? name : '',
       ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, superKey: false, hyperKey: false, ...modifiers,
     });";

#[tokio::test(flavor = "local")]
async fn an_input_state_edits_and_selects_as_its_keys_say() {
    let result = run_without_display(
        "an_input_state_edits_and_selects_as_its_keys_say",
        &format!(
            "{KEY}
             const {{ InputState, TextareaState }} = await import('kvik:tui');
             const input = new InputState();
             const show = (state) => {{
               const {{ value, selectionStart: start, selectionEnd: end, selectionDirection: direction }} = state;
               return `${{JSON.stringify(value)}} ${{start}}-${{end}} ${{direction}}`;
             }};
             const steps = [];
             for (const name of 'héllo wörld') input.handleKey(key(name));
             steps.push(show(input));
             input.handleKey(key('ArrowLeft', {{ ctrlKey: true }}));
             steps.push(show(input));
             input.handleKey(key('End', {{ shiftKey: true }}));
             steps.push(show(input));
             input.handleKey(key('Backspace'));
             steps.push(show(input));
             input.handleKey(key('w', {{ ctrlKey: true }}));
             steps.push(show(input));
             input.handleKey(key('ArrowLeft', {{ shiftKey: true }}));
             steps.push(show(input));
             input.setRangeText('a\\nb');
             steps.push(show(input));
             steps.push(`Enter ${{input.handleKey(key('Enter'))}}`);

             const area = new TextareaState('one two three');
             area.width = 7;
             area.setSelectionRange(9, 9);
             area.handleKey(key('ArrowUp'));
             steps.push(show(area));
             area.handleKey(key('Enter'));
             area.handleKey(key('ArrowDown'));
             steps.push(show(area));
             return steps.join('\\n');"
        ),
    )
    .await;

    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "\"héllo wörld\" 11-11 none",
            "\"héllo wörld\" 6-6 none",
            "\"héllo wörld\" 6-11 forward",
            "\"héllo \" 6-6 none",
            "\"\" 0-0 none",
            "\"\" 0-0 none",
            "\"a b\" 3-3 none",
            "Enter false",
            "\"one two three\" 1-1 none",
            "\"o\\nne two three\" 9-9 none",
        ]
    );
}

#[tokio::test(flavor = "local")]
async fn an_input_scrolls_to_its_caret_marks_its_selection_and_shows_its_cursor() {
    let folder = folder("an_input_scrolls_to_its_caret_marks_its_selection_and_shows_its_cursor");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 10, rows: 4 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, InputState, TextareaState, column, input, textarea } = await import('kvik:tui');
         globalThis.name = new InputState('abcdefghijklmno');
         name.setSelectionRange(12, 15, 'forward');
         globalThis.secret = new InputState('hunter2');
         globalThis.notes = new TextareaState('one two three');
         await Terminal.open({
           onDraw: (screen) => screen.render(column([
             input(name, { focused: true }),
             input(secret, { type: 'password' }),
             textarea(notes, { width: 7 }),
           ])),
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    for part in [
        "\x1b[1;1Hghijkl\x1b[0;7mmno",
        "\x1b[2;1H•••••••",
        "\x1b[3;1Hone two",
        "\x1b[4;1Hthree",
        "\x1b[1;10H\x1b[6 q\x1b[?25h",
    ] {
        assert!(written.contains(part), "no {part:?} in {written:?}");
    }
    assert_eq!(
        evaluate::<String>(&runtime, "return `${name.scroll} ${name.width} ${notes.height}`;")
            .await
            .unwrap(),
        "6 10 2"
    );
}

#[tokio::test(flavor = "local")]
async fn a_dialog_layer_covers_a_list_below_it_and_holds_the_cursor() {
    let folder = folder("a_dialog_layer_covers_a_list_below_it_and_holds_the_cursor");
    let output = Output::default();
    let (display, _requests) =
        Display::new(Size { columns: 20, rows: 6 }, Box::new(output.clone()), TRUECOLOR).unwrap();
    let (faults, mut reports) = mpsc::unbounded_channel();
    let (runtime, mut tui) = on_display(&folder, Arc::clone(&display), faults).await;
    evaluate::<()>(
        &runtime,
        "const { Terminal, InputState, ListState, box, input, layers, list } = await import('kvik:tui');
         const items = Array.from({ length: 50 }, (_, index) => `item ${index}`);
         const state = new ListState();
         const name = new InputState('Ada');
         await Terminal.open({
           onDraw: (screen) => screen.render(layers([
             list(items, { state, grow: 1 }),
             box(input(name, { focused: true }), { width: 10 }),
           ])),
         });",
    )
    .await
    .unwrap();
    tui.show();
    kvik_core::wait_for_settled().await;

    let written = output.text(&display);
    assert!(reports.try_recv().is_err(), "the render reported a fault");
    for part in [
        "\x1b[2;1Hitem ┌────────┐",
        "\x1b[3;1Hitem │Ada     │",
        "\x1b[4;1Hitem └────────┘",
        "\x1b[5;1Hitem 4",
    ] {
        assert!(written.contains(part), "no {part:?} in {written:?}");
    }
    assert!(
        written.contains("\x1b[3;10H\x1b[6 q\x1b[?25h"),
        "the cursor is not after Ada: {written:?}"
    );
}
