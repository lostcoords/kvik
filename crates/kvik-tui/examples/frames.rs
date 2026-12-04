//! Measure the frame path of `kvik:tui` on a display with no terminal: the time of the input handlers, of the
//! JavaScript draw, and of the render, and the bytes of each frame.
//!
//! A scenario is a script in `examples/frames/` that calls `run()`. The harness sends one input at a time and waits for
//! its frame, so each frame measures one input. `--input` chooses it: `down` (the default) presses the down key,
//! `type` types the letters of a text, and `resize` changes the size between two sizes.
//!
//! Run a release build, as a user does:
//!
//! ```sh
//! mise exec -- cargo run --release -p kvik-tui --example frames -- crates/kvik-tui/examples/frames/list.ts
//! mise exec -- cargo run --release -p kvik-tui --example frames -- --frames 500 --size 120x40 --json <scenario>
//! mise exec -- cargo run --release -p kvik-tui --example frames -- --input type crates/kvik-tui/examples/frames/editor.ts
//! ```

#![expect(clippy::print_stdout, clippy::print_stderr, reason = "a benchmark prints its report")]

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use kvik_core::{Options, Runtime};
use kvik_term::{Capabilities, Code, Event, Key, Size, WindowSize};
use kvik_tui::{Display, DisplayInput, FrameTiming};
use tokio::sync::mpsc;

/// The longest wait for one frame. A frame that does not come counts as an error.
const FRAME_LIMIT: Duration = Duration::from_secs(5);

/// A terminal with 24-bit color and no kitty images, outside tmux.
const TRUECOLOR: Capabilities = Capabilities {
    background: None,
    truecolor: true,
    tmux: false,
    kitty_images: false,
};

/// The input of each frame.
#[derive(Clone, Copy)]
enum Input {
    Down,
    Type,
    Resize,
}

struct Settings {
    scenario: String,
    frames: usize,
    size: Size,
    input: Input,
    json: bool,
}

fn settings() -> Result<Settings, String> {
    let mut settings = Settings {
        scenario: String::new(),
        frames: 300,
        size: Size { columns: 200, rows: 60 },
        input: Input::Down,
        json: false,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--frames" => {
                let value = arguments.next().ok_or("--frames needs a count")?;
                settings.frames = value.parse().map_err(|_| format!("--frames {value} is not a count"))?;
            }
            "--size" => {
                let value = arguments.next().ok_or("--size needs COLUMNSxROWS")?;
                let parsed = value
                    .split_once('x')
                    .and_then(|(columns, rows)| Some((columns.parse().ok()?, rows.parse().ok()?)));
                let (columns, rows) = parsed.ok_or(format!("--size {value} is not COLUMNSxROWS"))?;
                settings.size = Size { columns, rows };
            }
            "--input" => {
                settings.input = match arguments.next().as_deref() {
                    Some("down") => Input::Down,
                    Some("type") => Input::Type,
                    Some("resize") => Input::Resize,
                    other => return Err(format!("--input {} is not down, type, or resize", other.unwrap_or(""))),
                };
            }
            "--json" => settings.json = true,
            _ if settings.scenario.is_empty() => settings.scenario = argument,
            _ => return Err(format!("an extra argument: {argument}")),
        }
    }
    if settings.scenario.is_empty() {
        return Err("give a scenario script".to_owned());
    }
    Ok(settings)
}

/// An output that keeps no byte and counts them.
struct Sink(Arc<AtomicUsize>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.fetch_add(bytes.len(), Ordering::Relaxed);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What one run measured.
struct Report {
    timings: Vec<FrameTiming>,
    /// The wall time from each key to the end of its frame.
    latencies: Vec<Duration>,
    errors: usize,
    written: usize,
}

fn main() {
    let settings = match settings() {
        Ok(settings) => settings,
        Err(fault) => {
            eprintln!(
                "frames: {fault}\nusage: frames [--frames N] [--size COLUMNSxROWS] [--input down|type|resize] [--json] <scenario.ts>"
            );
            std::process::exit(2);
        }
    };
    let thread = std::thread::Builder::new()
        .stack_size(kvik_core::THREAD_STACK)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build_local(tokio::runtime::LocalOptions::default())
                .map_err(|error| error.to_string())?;
            runtime
                .block_on(measure(&settings))
                .map(|report| print(&settings, &report))
        });
    let ended = thread.map_err(|error| error.to_string()).and_then(|thread| {
        thread
            .join()
            .unwrap_or_else(|_| Err("the benchmark panicked".to_owned()))
    });
    if let Err(fault) = ended {
        eprintln!("frames: {fault}");
        std::process::exit(1);
    }
}

async fn measure(settings: &Settings) -> Result<Report, String> {
    let path = std::fs::canonicalize(&settings.scenario).map_err(|error| format!("{}: {error}", settings.scenario))?;
    let written = Arc::new(AtomicUsize::new(0));
    let (display, _requests) = Display::new(settings.size, Box::new(Sink(Arc::clone(&written))), TRUECOLOR)
        .map_err(|error| error.to_string())?;
    let (frame_sender, mut frames) = mpsc::unbounded_channel();
    display.set_frame_function(move |timing| {
        // The receiver lives until the end of the run.
        _ = frame_sender.send(timing);
    });

    let cache = std::env::temp_dir().join(format!("kvik-frames-{}", std::process::id()));
    let runtime = Runtime::new_with(Options {
        cache: Some(cache),
        ..Options::default()
    })
    .await
    .map_err(|error| error.to_string())?;
    let faults = Arc::new(AtomicUsize::new(0));
    let fault_count = Arc::clone(&faults);
    runtime.set_fault_function(move |fault| {
        if fault_count.fetch_add(1, Ordering::Relaxed) == 0 {
            eprintln!("frames: the scenario failed: {fault}");
        }
    });
    kvik_web::install(&runtime).await.map_err(|error| error.to_string())?;
    let mut tui = kvik_tui::install(&runtime, kvik_tui::Terminal::Host(Arc::clone(&display)))
        .await
        .map_err(|error| error.to_string())?;
    let path = path.to_str().ok_or("the scenario path is not UTF-8")?;
    runtime.import_main(path).await.map_err(|error| error.to_string())?;
    tui.show(None);

    // The first frame shows the start screen. It is not part of the measure.
    let mut errors = usize::from(tokio::time::timeout(FRAME_LIMIT, frames.recv()).await.is_err());
    let mut report = Report {
        timings: Vec::with_capacity(settings.frames),
        latencies: Vec::with_capacity(settings.frames),
        errors: 0,
        written: 0,
    };
    let typed: Vec<char> = "the quick brown fox jumps over the lazy dog ".chars().collect();
    for index in 0..settings.frames {
        let sent = Instant::now();
        display.send(input(settings, index, &typed));
        match tokio::time::timeout(FRAME_LIMIT, frames.recv()).await {
            Ok(Some(timing)) => {
                report.latencies.push(sent.elapsed());
                report.timings.push(timing);
            }
            _ => errors += 1,
        }
    }
    report.errors = errors + faults.load(Ordering::Relaxed);
    report.written = display.hold(|| written.load(Ordering::Relaxed));
    Ok(report)
}

/// The input of the frame `index`.
fn input(settings: &Settings, index: usize, typed: &[char]) -> DisplayInput {
    let event = match settings.input {
        Input::Down => Event::Key(Key::new(Code::Down)),
        Input::Type => {
            let character = typed[index % typed.len()];
            let mut key = Key::new(Code::Char(character));
            key.text = character.to_string();
            Event::Key(key)
        }
        Input::Resize => {
            let narrow = index.is_multiple_of(2);
            let columns = if narrow {
                settings.size.columns * 3 / 4
            } else {
                settings.size.columns
            };
            Event::Resize(WindowSize {
                cells: Size {
                    columns,
                    rows: settings.size.rows,
                },
                cell_pixels: None,
            })
        }
    };
    DisplayInput::Event(event)
}

/// The value at `share` (0 to 1) of the sorted `values`.
fn at<T: Copy>(values: &[T], share: f64) -> T {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index of a short list"
    )]
    let index = ((values.len() - 1) as f64 * share).round() as usize;
    values[index]
}

fn print(settings: &Settings, report: &Report) {
    let scenario = std::path::Path::new(&settings.scenario)
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let size = format!("{}x{}", settings.size.columns, settings.size.rows);
    if report.timings.is_empty() {
        println!("{scenario} {size}: no frame, {} errors", report.errors);
        return;
    }
    let series: [(&str, Vec<Duration>); 4] = [
        ("input", report.timings.iter().map(|timing| timing.input).collect()),
        ("draw", report.timings.iter().map(|timing| timing.draw).collect()),
        ("render", report.timings.iter().map(|timing| timing.render).collect()),
        ("latency", report.latencies.clone()),
    ];
    let mut bytes: Vec<usize> = report.timings.iter().map(|timing| timing.bytes).collect();
    bytes.sort_unstable();
    let milliseconds = |duration: Duration| duration.as_secs_f64() * 1000.0;

    if settings.json {
        let mut fields = vec![
            format!("\"scenario\":\"{scenario}\""),
            format!("\"size\":\"{size}\""),
            format!("\"frames\":{}", report.timings.len()),
            format!("\"errors\":{}", report.errors),
            format!("\"written\":{}", report.written),
            format!("\"bytes_p50\":{}", at(&bytes, 0.5)),
        ];
        for (name, mut values) in series {
            values.sort_unstable();
            for (label, share) in [("p50", 0.5), ("p95", 0.95), ("max", 1.0)] {
                fields.push(format!("\"{name}_{label}_ms\":{:.4}", milliseconds(at(&values, share))));
            }
        }
        println!("{{{}}}", fields.join(","));
        return;
    }
    println!(
        "{scenario} {size}: {} frames, {} errors, {} bytes written",
        report.timings.len(),
        report.errors,
        report.written
    );
    println!("{:<8} {:>9} {:>9} {:>9}", "", "p50 ms", "p95 ms", "max ms");
    for (name, mut values) in series {
        values.sort_unstable();
        println!(
            "{name:<8} {:>9.3} {:>9.3} {:>9.3}",
            milliseconds(at(&values, 0.5)),
            milliseconds(at(&values, 0.95)),
            milliseconds(at(&values, 1.0))
        );
    }
    println!(
        "{:<8} {:>9} {:>9} {:>9}",
        "bytes",
        at(&bytes, 0.5),
        at(&bytes, 0.95),
        at(&bytes, 1.0)
    );
}
