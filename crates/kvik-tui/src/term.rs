//! The terminal functions of the native module and the frame loop of the terminal interface. The text functions work
//! in the UTF-16 units of JavaScript strings, with the width rule of the grid. The drawing functions need the
//! [`Display`] of the runtime and throw without one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kvik_core::engine::{Ctx, Function, Hold, Int32Array, IntoJs, Object, Persistent, Promise, Value};
use kvik_term::{
    BACKGROUND_QUERY, Button, Code, Cursor, CursorShape, Direction, Event, Modifiers, MouseKind, Screen, Style,
    graphemes,
};
use tokio::sync::{Notify, oneshot};
use tokio::time::Instant;

use crate::display::{Display, DisplayInput, DisplayRequest, FrameTiming, Scheme, scheme_of};
use kvik_core::error::{Reporter, caught};

/// The shortest time between two asked frames: at most 60 frames each second. A frame after input does not wait.
const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);

/// The frame loop state of one runtime. It holds no JavaScript value.
#[derive(Debug)]
pub(crate) struct Frames {
    /// The display. With an automatic terminal, `termOpen` gives it, and a close takes it.
    display: RefCell<Option<Arc<Display>>>,
    /// `termOpen` opens the terminal of the process.
    auto: bool,
    /// The automatic terminal closed, so the frame loop ends, and it opens no more.
    closed: Cell<bool>,
    /// `termRun` ran: the loop draws its frames.
    running: Cell<bool>,
    /// An open of the automatic terminal runs on a blocking thread.
    opening: Cell<bool>,
    /// The time of the earliest asked frame.
    deadline: Cell<Option<Instant>>,
    last: Cell<Option<Instant>>,
    /// A run or an ask for a frame wakes the loop.
    changed: Notify,
}

/// The functions of `termRun`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Handler(Rc<RefCell<Option<Functions>>>);

impl Handler {
    /// `termRun` ran.
    fn is_set(&self) -> bool {
        self.0.borrow().is_some()
    }
}

#[derive(Debug)]
struct Functions {
    event: Persistent,
    draw: Persistent,
}

impl Frames {
    pub(crate) fn new(display: Option<Arc<Display>>, auto: bool) -> Self {
        Self {
            display: RefCell::new(display),
            auto,
            closed: Cell::new(false),
            running: Cell::new(false),
            opening: Cell::new(false),
            deadline: Cell::new(None),
            last: Cell::new(None),
            changed: Notify::new(),
        }
    }

    fn display(&self, ctx: Ctx<'_>) -> kvik_core::engine::Result<Arc<Display>> {
        self.display
            .borrow()
            .clone()
            .ok_or_else(|| ctx.throw_error("the runtime has no terminal display"))
    }

    pub(crate) fn set_display(&self, display: Arc<Display>) {
        *self.display.borrow_mut() = Some(display);
    }

    /// Take the display and end the frame loop.
    pub(crate) fn close(&self) {
        self.display.borrow_mut().take();
        self.closed.set(true);
        self.changed.notify_one();
    }

    /// The time of the next asked frame, no earlier than one interval after the last frame.
    fn due(&self) -> Option<Instant> {
        let deadline = self.deadline.get()?;
        Some(
            self.last
                .get()
                .map_or(deadline, |last| deadline.max(last + FRAME_INTERVAL)),
        )
    }
}

/// Add the terminal functions to `object`, the export object of the native module.
pub(crate) fn add<'js>(
    ctx: Ctx<'js>,
    object: &Object<'js>,
) -> kvik_core::engine::Result<(), kvik_core::engine::Thrown> {
    let frames: Rc<Frames> = kvik_core::native::state(ctx)?;
    add_drawing(ctx, object, &frames)?;
    add_loop(ctx, object, &frames)?;
    add_open(ctx, object, &frames)?;
    tree::add(ctx, object, &frames)?;
    add_text(ctx, object)?;
    image::add(ctx, object, &frames)
}

fn add_drawing<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termFill",
        Function::new(ctx, "termFill", 5, move |ctx, args| {
            let display = held.display(ctx)?;
            let style = style::read(ctx, &args.value(4), display.truecolor)?;
            if let (Some(x), Some(y), Some(width), Some(height)) = (
                cell(args.get(0)?),
                cell(args.get(1)?),
                cell(args.get(2)?),
                cell(args.get(3)?),
            ) {
                display.frame().screen.fill(x, y, width, height, style);
            }
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termText",
        Function::new(ctx, "termText", 6, move |ctx, args| {
            let display = held.display(ctx)?;
            let style = style::read(ctx, &args.value(3), display.truecolor)?;
            let text = args.get::<String>(2)?;
            write_text(
                &mut display.frame().screen,
                args.get(0)?,
                args.get(1)?,
                &text,
                style,
                args.get(4)?,
                args.get(5)?,
            )
            .into_js(ctx)
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termCursor",
        Function::new(ctx, "termCursor", 1, move |ctx, args| {
            let cursor = cursor_of(Some(args.value(0)))?;
            held.display(ctx)?.frame().screen.set_cursor(cursor);
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termTitle",
        Function::new(ctx, "termTitle", 1, move |ctx, args| {
            let title = args.get::<Option<String>>(0)?;
            held.display(ctx)?.frame().screen.set_title(title.as_deref());
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termCopy",
        Function::new(ctx, "termCopy", 1, move |ctx, args| {
            let display = held.display(ctx)?;
            let text = args.get::<String>(0)?;
            display.write(&kvik_term::clipboard_copy(&text, display.tmux));
            Ok(ctx.undefined())
        })?,
    )
}

fn add_open<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termOpen",
        Function::new(ctx, "termOpen", 0, move |ctx, _args| {
            if !held.auto {
                held.display(ctx)?;
                let (promise, resolve, _reject) = Promise::new(ctx)?;
                resolve.call(&[])?;
                return Ok(promise.into_value());
            }
            if held.closed.get() {
                return Err(ctx.throw_error("the terminal is closed: a program opens it once"));
            }
            if held.display.borrow().is_some() || held.opening.replace(true) {
                return Err(ctx.throw_error("the terminal is open already"));
            }
            let frames = Rc::clone(&held);
            Ok(
                kvik_core::native::spawn_blocking(ctx, crate::auto::open_device, move |ctx, result| {
                    frames.opening.set(false);
                    let opened =
                        result.map_err(|error| ctx.throw_error(&format!("the terminal did not open: {error}")))?;
                    crate::auto::start(ctx, &frames, opened);
                    Ok(ctx.undefined())
                })?
                .into_value(),
            )
        })?,
    )
}

fn add_loop<'js>(ctx: Ctx<'js>, object: &Object<'js>, frames: &Rc<Frames>) -> kvik_core::engine::Result<()> {
    let held = Rc::clone(frames);
    object.set(
        "termRun",
        Function::new(ctx, "termRun", 2, move |ctx, args| {
            let handler = kvik_core::native::state::<Handler>(ctx)?;
            held.display(ctx)?;
            if handler.is_set() {
                return Err(ctx.throw_error("the terminal is open already"));
            }
            *handler.0.borrow_mut() = Some(Functions {
                event: Persistent::save(&args.get::<Function<'_>>(0)?),
                draw: Persistent::save(&args.get::<Function<'_>>(1)?),
            });
            held.running.set(true);
            held.changed.notify_one();
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termRequestFrame",
        Function::new(ctx, "termRequestFrame", 1, move |ctx, args| {
            if !held.auto {
                held.display(ctx)?;
            }
            let delay = args.get::<f64>(0)?;
            let delay = if delay.is_finite() && delay > 0.0 {
                delay / 1000.0
            } else {
                0.0
            };
            let due = Instant::now() + Duration::try_from_secs_f64(delay).unwrap_or(Duration::MAX / 2);
            held.deadline
                .set(Some(held.deadline.get().map_or(due, |deadline| deadline.min(due))));
            held.changed.notify_one();
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termQuit",
        Function::new(ctx, "termQuit", 1, move |ctx, args| {
            held.display(ctx)?.ask(DisplayRequest::Quit(args.get(0)?));
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termSuspend",
        Function::new(ctx, "termSuspend", 0, move |ctx, _args| {
            held.display(ctx)?.ask(DisplayRequest::Suspend);
            Ok(ctx.undefined())
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termSize",
        Function::new(ctx, "termSize", 0, move |ctx, _args| {
            let size = held.display(ctx)?.frame().screen.size();
            vec![u32::from(size.columns), u32::from(size.rows)].into_js(ctx)
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termBackground",
        Function::new(ctx, "termBackground", 0, move |ctx, _args| {
            scheme_name(held.display(ctx)?.frame().scheme).into_js(ctx)
        })?,
    )?;
    let held = Rc::clone(frames);
    object.set(
        "termTruecolor",
        Function::new(ctx, "termTruecolor", 0, move |ctx, _args| {
            held.display(ctx)?.truecolor.into_js(ctx)
        })?,
    )
}

fn add_text<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> kvik_core::engine::Result<()> {
    object.set(
        "termMeasure",
        Function::new(ctx, "termMeasure", 1, |ctx, args| {
            small(graphemes(&args.get::<String>(0)?).map(|(_, cells)| cells).sum()).into_js(ctx)
        })?,
    )?;
    object.set(
        "termGraphemes",
        Function::new(ctx, "termGraphemes", 1, |ctx, args| {
            let text = args.get::<String>(0)?;
            let mut triples = Vec::new();
            let mut offset = 0;
            for (grapheme, cells) in graphemes(&text) {
                let length = units(grapheme);
                triples.extend([offset, length, small(cells)]);
                offset += length;
            }
            Ok(Int32Array::copy_from(ctx, &triples)?.into_value())
        })?,
    )?;
    object.set(
        "termFit",
        Function::new(ctx, "termFit", 2, |ctx, args| {
            fit(&args.get::<String>(0)?, whole(args.get(1)?).unwrap_or(0)).into_js(ctx)
        })?,
    )?;
    object.set(
        "termWrap",
        Function::new(ctx, "termWrap", 3, |ctx, args| {
            Ok(Int32Array::copy_from(
                ctx,
                &wrap(
                    &args.get::<String>(0)?,
                    whole(args.get(1)?).filter(|&width| width > 0),
                    whole(args.get(2)?).unwrap_or(0),
                ),
            )?
            .into_value())
        })?,
    )
}

/// Run the frame loop of `frames` on `display` once `shown` fires: take each waiting input, give its
/// events to the handler, then draw one frame. Each event and each frame is a macrotask of its own, so the promise
/// reactions of an event run before the next event. An asked frame comes at its deadline, and no sooner than one
/// interval after the last frame. When the runtime ends before the show, the loop ends at once. `hold` keeps the event
/// loop alive until the loop ends, on each way out.
pub(crate) async fn drive(
    handle: kvik_core::Handle,
    frames: Rc<Frames>,
    display: Arc<Display>,
    shown: oneshot::Receiver<()>,
    hold: Option<Hold>,
) {
    let _hold = hold;
    if shown.await.is_err() {
        return;
    }
    let mut started = false;
    let mut input_time = Duration::ZERO;
    loop {
        let due = if frames.running.get() { frames.due() } else { None };
        tokio::select! {
            () = display.arrived.notified() => {}
            () = frames.changed.notified() => {}
            () = sleep_until(due) => {}
        }
        if frames.closed.get() {
            return;
        }
        if !frames.running.get() {
            continue;
        }
        let now = Instant::now();
        let mut redraw = !std::mem::replace(&mut started, true);
        let inputs = display.take_inputs();
        redraw |= inputs
            .iter()
            .any(|input| !matches!(input, DisplayInput::Event(Event::Mouse(mouse)) if mouse.kind == MouseKind::Motion));
        let handled = std::time::Instant::now();
        for input in inputs {
            let dispatched = handle.with(|ctx| {
                if let Some((event, _)) = restore(ctx)
                    && let Some(value) = event_object(ctx, &display, input)
                {
                    let called = value.and_then(|value| event.call(&[value.into()]).map(drop));
                    report(ctx, caught(ctx, called));
                }
                Ok(())
            });
            if dispatched.is_err() {
                return;
            }
        }
        input_time += handled.elapsed();
        redraw |= frames.due().is_some_and(|due| due <= now);
        if redraw {
            if frames.deadline.get().is_some_and(|deadline| deadline <= now) {
                frames.deadline.set(None);
            }
            frames.last.set(Some(now));
            let painted =
                handle.with(|ctx| Ok(restore(ctx).is_some_and(|(_, draw)| paint(ctx, &display, &draw, input_time))));
            match painted {
                Err(_) => return,
                Ok(true) => input_time = Duration::ZERO,
                Ok(false) => {}
            }
        }
    }
}

async fn sleep_until(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

/// The functions `event` and `draw` of `termRun`.
fn restore(ctx: Ctx<'_>) -> Option<(Function<'_>, Function<'_>)> {
    let handler = kvik_core::native::state::<Handler>(ctx).ok()?;
    let functions = handler.0.borrow();
    let functions = functions.as_ref()?;
    Some((
        Function::from_value(functions.event.restore(ctx))?,
        Function::from_value(functions.draw.restore(ctx))?,
    ))
}

/// Send the throw of `result` as a fault.
fn report(ctx: Ctx<'_>, result: Result<(), kvik_core::Error>) {
    if let Err(kvik_core::Error::Script(error)) = result
        && let Ok(reporter) = kvik_core::native::state::<Reporter>(ctx)
    {
        reporter.fault(error);
    }
}

/// Clear the grid, call `draw`, and give the changed cells to the writer, unless the writer still writes the frame
/// before: then the frame waits for the redraw at the end of the write. Gives whether it drew.
fn paint<'js>(ctx: Ctx<'js>, display: &Display, draw: &Function<'js>, input: Duration) -> bool {
    if !display.start_frame() {
        return false;
    }
    let drawn = std::time::Instant::now();
    display.frame().screen.clear();
    report(ctx, caught(ctx, draw.call(&[]).map(drop)));
    let rendered = std::time::Instant::now();
    let bytes = display.render(&mut display.frame());
    display.report_frame(FrameTiming {
        input,
        draw: rendered - drawn,
        render: rendered.elapsed(),
        bytes,
    });
    true
}

/// The JavaScript event of `input`, or `None` for an input that gives none, such as an unchanged background.
fn event_object<'js>(
    ctx: Ctx<'js>,
    display: &Display,
    input: DisplayInput,
) -> Option<kvik_core::engine::Result<Object<'js>>> {
    let value = match input {
        DisplayInput::Event(Event::Resize(window)) => {
            let size = window.cells;
            let mut frame = display.frame();
            frame.screen.resize(size);
            frame.cell_pixels = window.cell_pixels;
            drop(frame);
            kind(ctx, "resize").and_then(|object| {
                object.set("w", u32::from(size.columns))?;
                object.set("h", u32::from(size.rows))?;
                Ok(object)
            })
        }
        DisplayInput::Event(Event::Key(key)) => web_key(ctx, &key),
        DisplayInput::Event(Event::Mouse(mouse)) => web_mouse(ctx, mouse),
        DisplayInput::Event(Event::Paste(text)) => kind(ctx, "paste").and_then(|object| {
            object.set("text", text)?;
            Ok(object)
        }),
        DisplayInput::Event(event @ (Event::FocusGained | Event::FocusLost)) => kind(ctx, "focus").and_then(|object| {
            object.set("focused", event == Event::FocusGained)?;
            Ok(object)
        }),
        DisplayInput::Event(Event::Background(color)) => {
            let scheme = scheme_of(color);
            if std::mem::replace(&mut display.frame().scheme, scheme) == scheme {
                return None;
            }
            kind(ctx, "background").and_then(|object| {
                object.set("background", scheme_name(scheme))?;
                Ok(object)
            })
        }
        DisplayInput::Redraw => return None,
        DisplayInput::Event(Event::SchemeChanged) => {
            display.write(BACKGROUND_QUERY);
            return None;
        }
    };
    Some(value)
}

fn kind<'js>(ctx: Ctx<'js>, name: &str) -> kvik_core::engine::Result<Object<'js>> {
    let object = Object::new(ctx)?;
    object.set("type", name)?;
    Ok(object)
}

/// The key event of `Terminal` for `key`, with the names and the fields of the web: `key` is the web name of the key, or
/// the text that it types, else its character.
fn web_key<'js>(ctx: Ctx<'js>, key: &kvik_term::Key) -> kvik_core::engine::Result<Object<'js>> {
    let object = kind(ctx, "key")?;
    let name = match key.code {
        Code::Char(character) if key.text.is_empty() => character.to_string(),
        Code::Char(_) => key.text.clone(),
        Code::F(number) => format!("F{number}"),
        code => web_key_name(code).to_owned(),
    };
    object.set("key", name)?;
    object.set("text", key.text.as_str())?;
    for (field, modifier) in [
        ("ctrlKey", Modifiers::CTRL),
        ("altKey", Modifiers::ALT),
        ("shiftKey", Modifiers::SHIFT),
        ("metaKey", Modifiers::META),
        ("superKey", Modifiers::SUPER),
        ("hyperKey", Modifiers::HYPER),
    ] {
        object.set(field, key.modifiers.contains(modifier))?;
    }
    Ok(object)
}

/// The mouse event of `Terminal` for `mouse`, with the names and the fields of the web: `type` is `mousedown`,
/// `mouseup`, `mousemove`, or `wheel`, `button` is the number of the button, and `buttons` holds the bit of a held one.
fn web_mouse(ctx: Ctx<'_>, mouse: kvik_term::Mouse) -> kvik_core::engine::Result<Object<'_>> {
    let (kind_name, button, held, delta) = match mouse.kind {
        MouseKind::Press(button) => ("mousedown", Some(button), Some(button), (0, 0)),
        MouseKind::Release(button) => ("mouseup", Some(button), None, (0, 0)),
        MouseKind::Drag(button) => ("mousemove", None, Some(button), (0, 0)),
        MouseKind::Motion => ("mousemove", None, None, (0, 0)),
        MouseKind::Scroll(Direction::Up) => ("wheel", None, None, (0, -1)),
        MouseKind::Scroll(Direction::Down) => ("wheel", None, None, (0, 1)),
        MouseKind::Scroll(Direction::Left) => ("wheel", None, None, (-1, 0)),
        MouseKind::Scroll(Direction::Right) => ("wheel", None, None, (1, 0)),
    };
    let object = kind(ctx, kind_name)?;
    object.set("column", u32::from(mouse.column))?;
    object.set("row", u32::from(mouse.row))?;
    object.set("button", button.map_or(0, web_button))?;
    object.set("buttons", held.map_or(0, web_buttons))?;
    object.set("deltaX", delta.0)?;
    object.set("deltaY", delta.1)?;
    for (field, modifier) in [
        ("ctrlKey", Modifiers::CTRL),
        ("altKey", Modifiers::ALT),
        ("shiftKey", Modifiers::SHIFT),
        ("metaKey", Modifiers::META),
    ] {
        object.set(field, mouse.modifiers.contains(modifier))?;
    }
    Ok(object)
}

/// The web number of a button: 0 left, 1 middle, 2 right, 3 back, 4 forward, then the other extra buttons.
fn web_button(button: Button) -> u32 {
    match button {
        Button::Left => 0,
        Button::Middle => 1,
        Button::Right => 2,
        Button::Extra(number) => u32::from(number.saturating_sub(5)),
    }
}

/// The bit of a held button in `buttons` of the web: 1 left, 2 right, 4 middle, 8 back, 16 forward, then the others.
fn web_buttons(button: Button) -> u32 {
    match button {
        Button::Left => 1,
        Button::Right => 2,
        Button::Middle => 4,
        Button::Extra(number) => 1 << number.saturating_sub(5).min(31),
    }
}

/// The web name of a key that is not a character or a function key.
fn web_key_name(code: Code) -> &'static str {
    match code {
        Code::Enter => "Enter",
        Code::Tab => "Tab",
        Code::Backspace => "Backspace",
        Code::Escape => "Escape",
        Code::Insert => "Insert",
        Code::Delete => "Delete",
        Code::Left => "ArrowLeft",
        Code::Right => "ArrowRight",
        Code::Up => "ArrowUp",
        Code::Down => "ArrowDown",
        Code::PageUp => "PageUp",
        Code::PageDown => "PageDown",
        Code::Home => "Home",
        Code::End => "End",
        Code::Menu => "ContextMenu",
        Code::Char(_) | Code::F(_) => "Unidentified",
    }
}

fn scheme_name(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Dark => "dark",
        Scheme::Light => "light",
    }
}

/// A finite number from 0, cut to an integer. A number past `i32::MAX` counts as `i32::MAX`.
fn whole(value: f64) -> Option<usize> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is finite, from 0, and at most i32::MAX"
    )]
    (value.is_finite() && value >= 0.0).then(|| value.min(f64::from(i32::MAX)) as usize)
}

/// A cell coordinate or a size: a finite number from 0 to `u16::MAX`, cut to an integer. Others draw nothing.
pub(crate) fn cell(value: f64) -> Option<u16> {
    whole(value).and_then(|value| u16::try_from(value).ok())
}

/// A small number for an `Int32Array`. The callers count UTF-16 units and cells of one string.
fn small(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// The UTF-16 units of `text`.
pub(super) fn units(text: &str) -> i32 {
    small(text.encode_utf16().count())
}

/// The cursor of `{ column, row, shape? }`. `undefined`, a value that is no object, or a cell outside the grid range
/// gives `None`. A missing or unknown shape keeps the shape of the terminal.
fn cursor_of(value: Option<Value<'_>>) -> kvik_core::engine::Result<Option<Cursor>> {
    let Some(object) = value.and_then(Object::from_value) else {
        return Ok(None);
    };
    let shape = match object.get::<Value>("shape")? {
        value if value.type_of() == kvik_core::engine::Type::String => {
            match kvik_core::engine::Str::of(&value)?.to_string_lossy().as_ref() {
                "block" => CursorShape::Block,
                "underline" => CursorShape::Underline,
                "bar" => CursorShape::Bar,
                _ => CursorShape::Default,
            }
        }
        _ => CursorShape::Default,
    };
    Ok(match (cell(object.get("column")?), cell(object.get("row")?)) {
        (Some(column), Some(row)) => Some(Cursor { column, row, shape }),
        _ => None,
    })
}

/// Write `text` from the cell (`x`, `y`) of `screen`, clipped to the columns from `left` to before `right`, and give
/// the column after the whole text. The cell can lie outside the grid.
pub(super) fn write_text(screen: &mut Screen, x: f64, y: f64, text: &str, style: Style, left: f64, right: f64) -> f64 {
    let cells = screen.text(position(x), position(y), text, style, edge(left)..edge(right));
    x + f64::from(small(cells))
}

/// The cell of a coordinate from JavaScript, which can lie outside the grid. NaN lies past each grid.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a float cast saturates at the ends of i32"
)]
fn position(value: f64) -> i32 {
    if value.is_nan() { i32::MAX } else { value.floor() as i32 }
}

/// A clip edge from JavaScript as a cell. A number below the grid or that is no number is 0.
fn edge(value: f64) -> u16 {
    whole(value).map_or(0, |value| u16::try_from(value).unwrap_or(u16::MAX))
}

/// The UTF-16 length of the longest grapheme prefix of `text` that fits in `cells`.
fn fit(text: &str, cells: usize) -> i32 {
    let mut used = 0;
    let mut length = 0;
    for (grapheme, width) in graphemes(text) {
        if used + width > cells {
            break;
        }
        used += width;
        length += units(grapheme);
    }
    length
}

/// The rows of `text` at `width` cells, as `[start, end, soft]` triples of UTF-16 offsets, or one row without a width.
/// A nonzero `head` keeps only the first `head` rows.
pub(super) fn wrap(text: &str, width: Option<usize>, head: usize) -> Vec<i32> {
    let Some(width) = width else {
        return vec![0, units(text), 0];
    };
    wrap_rows(text, width, head, |grapheme| grapheme.encode_utf16().count())
        .into_iter()
        .flat_map(|(start, end, soft)| [small(start), small(end), i32::from(soft)])
        .collect()
}

/// The rows of `text` at `width` cells, as `(start, end, soft)` offsets in the unit of `length`. A line end (`\n` or
/// `\r\n`) ends a row. A soft break comes before a grapheme that is no space and does not fit. A tab counts as a
/// space. The break goes after the last space when the text from that space to the grapheme fits, else before the
/// grapheme. Spaces never break, and one wide grapheme can exceed `width`. A nonzero `head` keeps only the first `head`
/// rows.
pub(super) fn wrap_rows(
    text: &str,
    width: usize,
    head: usize,
    length: impl Fn(&str) -> usize,
) -> Vec<(usize, usize, bool)> {
    let mut rows = Vec::new();
    let full = |rows: &Vec<(usize, usize, bool)>| head > 0 && rows.len() == head;
    let (mut start, mut offset) = (0, 0);
    let (mut cells, mut break_at, mut break_cells) = (0, None, 0);
    for (grapheme, grapheme_cells) in graphemes(text) {
        let size = length(grapheme);
        if grapheme == "\n" || grapheme == "\r\n" {
            rows.push((start, offset, false));
            if full(&rows) {
                return rows;
            }
            start = offset + size;
            cells = 0;
            break_at = None;
        } else {
            let space = grapheme == " " || grapheme == "\t";
            if !space && cells + grapheme_cells > width && offset > start {
                let broke = break_at.filter(|&at| at > start && cells - break_cells + grapheme_cells <= width);
                let end = broke.unwrap_or(offset);
                rows.push((start, end, true));
                if full(&rows) {
                    return rows;
                }
                cells = if broke.is_some() { cells - break_cells } else { 0 };
                start = end;
                break_at = None;
            }
            cells += grapheme_cells;
            if space {
                break_at = Some(offset + size);
                break_cells = cells;
            }
        }
        offset += size;
    }
    rows.push((start, offset, false));
    rows
}

mod image;
mod style;
mod tree;

#[cfg(test)]
mod tests;
