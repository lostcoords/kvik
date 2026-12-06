//! The run of test files, as `deno test`: each file in its own runtime, its tests in the order of their registration,
//! and the output of the `pretty` reporter of Deno.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use kvik_core::engine::{Array, FromJs, Function, IntoJs, Object, Persistent, Value};
use kvik_core::error::caught;
use kvik_core::{Error, Runtime, ScriptError};
use tokio::sync::oneshot;

/// The internal module that holds the tests of a file.
const REGISTRY: &str = "kvik:internal/test/registry";

/// The extensions of a test file, as in Deno.
const EXTENSIONS: [&str; 4] = ["ts", "mts", "js", "mjs"];

/// The flags of a run, as those of `deno test`.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Run only the tests whose name contains this text, or matches it as a regular expression in slashes.
    pub filter: Option<String>,
    /// Stop after the first failed test.
    pub fail_fast: bool,
}

/// The counts of a run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// The tests that passed.
    pub passed: usize,
    /// The tests that failed, and the files with an error outside of a test.
    pub failed: usize,
    /// The tests with `ignore`.
    pub ignored: usize,
    /// The tests that the filter or `only` left out.
    pub filtered_out: usize,
    /// The steps that passed.
    pub passed_steps: usize,
    /// The steps that failed.
    pub failed_steps: usize,
    /// The steps with `ignore`.
    pub ignored_steps: usize,
    /// A test had `only`. Such a run fails, as in Deno.
    pub used_only: bool,
}

/// The test files of `paths`, as `deno test` finds them, in name order. A path to a file is a test file. Below a
/// folder, a test file has the name `test`, or a name that ends with `_test` or `.test`, and the extension `.ts`,
/// `.mts`, `.js`, or `.mjs`. A folder whose name starts with `.`, and `node_modules`, stay out. Each path of the
/// result is absolute.
///
/// # Errors
///
/// Returns the error of a path that cannot be read.
pub fn find_files(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for path in paths {
        let path = path.canonicalize()?;
        if path.is_dir() {
            folders.push(path);
        } else {
            files.push(path);
        }
    }
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            let name = path.file_name().map(|name| name.to_string_lossy());
            if path.is_dir() {
                if name.is_some_and(|name| !name.starts_with('.') && name != "node_modules") {
                    folders.push(path);
                }
            } else if name.is_some_and(|name| is_test_name(&name)) {
                files.push(path);
            }
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// Whether `name` is the name of a test file: `{*_,*.,}test.{ts,mts,js,mjs}`.
fn is_test_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    EXTENSIONS.contains(&extension)
        && stem
            .strip_suffix("test")
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(['_', '.']))
}

/// What a runtime reports during a call into the registry, in the order of its happening.
enum Event {
    /// A line of `console`.
    Output(String),
    /// A step starts.
    Started { name: String, location: String },
    /// A step ends.
    Finished {
        status: Status,
        elapsed: Duration,
        failed_steps: usize,
        error: Option<String>,
    },
}

/// How a test or a step ended.
#[derive(Clone, Copy)]
enum Status {
    Ok,
    Failed,
    Ignored,
}

/// The test or the step that runs.
struct Frame {
    name: String,
    /// `path:line:column` of its registration.
    location: String,
}

/// A failure of the run, for the sections `ERRORS` and `FAILURES` of the end.
struct Failure {
    /// The name of the test and its place, or the file of an error outside of a test.
    title: String,
    /// The error, after `error: `.
    text: String,
}

/// A value that a test or a hook threw. It can be `undefined`.
struct Thrown<'js> {
    error: Value<'js>,
}

impl<'js> FromJs<'js> for Thrown<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self, kvik_core::engine::Thrown> {
        Ok(Self {
            error: Object::from_js(value)?.get("error")?,
        })
    }
}

/// The text of the error of `thrown`.
fn text(thrown: Option<Thrown<'_>>) -> Option<String> {
    thrown.map(|thrown| ScriptError::from_value(thrown.error.ctx(), &thrown.error).to_string())
}

/// What `run`, `beforeAll`, and `afterAll` of the registry fulfill with.
struct Settled<'js> {
    failure: Option<Thrown<'js>>,
    failed_steps: usize,
}

impl<'js> FromJs<'js> for Settled<'js> {
    fn from_js(value: &Value<'js>) -> Result<Self, kvik_core::engine::Thrown> {
        let object = Object::from_js(value)?;
        Ok(Self {
            failure: object.get("failure")?,
            failed_steps: object.get("failedSteps")?,
        })
    }
}

/// How the call of a function of the registry ended.
struct Outcome {
    error: Option<String>,
    failed_steps: usize,
}

impl Outcome {
    /// An outcome with `error`, for a call that the registry did not end.
    fn error(error: String) -> Self {
        Self {
            error: Some(error),
            failed_steps: 0,
        }
    }
}

/// The tests of a file after the filter and `only`, as `plan` of the registry gives them.
struct Plan {
    total: usize,
    used_only: bool,
    tests: Vec<Planned>,
}

impl<'js> FromJs<'js> for Plan {
    fn from_js(value: &Value<'js>) -> Result<Self, kvik_core::engine::Thrown> {
        let object = Object::from_js(value)?;
        let array = object.get::<Array<'js>>("tests")?;
        let mut tests = Vec::with_capacity(array.len() as usize);
        for index in 0..array.len() {
            tests.push(array.get(index)?);
        }
        Ok(Self {
            total: object.get("total")?,
            used_only: object.get("usedOnly")?,
            tests,
        })
    }
}

/// A test to run.
struct Planned {
    index: usize,
    name: String,
    ignore: Option<bool>,
    timeout: Option<u32>,
    location: String,
}

impl<'js> FromJs<'js> for Planned {
    fn from_js(value: &Value<'js>) -> Result<Self, kvik_core::engine::Thrown> {
        let object = Object::from_js(value)?;
        Ok(Self {
            index: object.get("index")?,
            name: object.get("name")?,
            ignore: object.get("ignore")?,
            timeout: object.get("timeout")?,
            location: object.get("location")?,
        })
    }
}

/// What the run did, as the reporter of Deno names the output. A flag never goes back, also from a file to the next
/// one: the output of the second file of a run is `post-test`, as in Deno.
#[derive(Default)]
struct Progress {
    /// A test started.
    started: bool,
    /// The tests of a file ended.
    ended: bool,
}

/// The state of a run: the counts, the failures for the end, and the state of the reporter of Deno, which knows if the
/// cursor starts a line and if a block of output is open.
struct Run<'out, W: Write> {
    out: &'out mut W,
    options: &'out Options,
    /// The working folder, as the paths of the output are relative to it.
    folder: PathBuf,
    summary: Summary,
    failures: Vec<Failure>,
    /// The lines of `console` and the steps that the runtimes send, since the last write.
    events: Rc<RefCell<Vec<Event>>>,
    /// The faults that the runtimes send, since the last check.
    faults: Rc<RefCell<Vec<ScriptError>>>,
    /// The test and its steps that run, from the test to the innermost step.
    frames: Vec<Frame>,
    in_new_line: bool,
    /// The kind of the open block of output, such as `pre-test `, when one is open.
    open_output: Option<&'static str>,
    progress: Progress,
    /// A test failed with `--fail-fast`: no later test runs.
    stop: bool,
}

/// Run the tests of each file of `files`, each file in a new runtime from `start`, and write the output of the
/// `pretty` reporter of Deno to `out`. The runner adds `kvik:test` and `kvik:assert` to each runtime. The paths of
/// `files` are absolute, as [`find_files`] gives them.
///
/// # Errors
///
/// Returns the error of a write to `out`, and the error of the current folder.
pub async fn run<W: Write>(
    files: &[PathBuf],
    options: &Options,
    start: impl AsyncFn() -> Result<Runtime, Error>,
    out: &mut W,
) -> io::Result<Summary> {
    let began = Instant::now();
    let mut run = Run {
        out,
        options,
        folder: std::env::current_dir()?.canonicalize()?,
        summary: Summary::default(),
        failures: Vec::new(),
        events: Rc::default(),
        faults: Rc::default(),
        frames: Vec::new(),
        in_new_line: true,
        open_output: None,
        progress: Progress::default(),
        stop: false,
    };
    for file in files {
        if run.stop {
            break;
        }
        run.file(file, &start).await?;
    }
    run.end(began.elapsed())?;
    Ok(run.summary)
}

impl<W: Write> Run<'_, W> {
    /// Run the tests of `file` in a new runtime from `start`.
    async fn file(&mut self, file: &Path, start: &impl AsyncFn() -> Result<Runtime, Error>) -> io::Result<()> {
        let shown = self.shown(file);
        let runtime = match start().await {
            Ok(runtime) => runtime,
            Err(error) => return self.uncaught(&shown, &error.to_string()),
        };
        let events = Rc::clone(&self.events);
        runtime.set_console_function(move |_level, text| events.borrow_mut().push(Event::Output(text)));
        let faults = Rc::clone(&self.faults);
        runtime.set_fault_function(move |fault| faults.borrow_mut().push(fault));
        let ran = self.tests(&runtime, file, &shown).await;
        let shutdown = runtime.shutdown().await;
        ran?;
        if let Err(error) = shutdown {
            self.uncaught(&shown, &error.to_string())?;
        }
        Ok(())
    }

    /// Import `file` into `runtime`, and run its tests and its hooks, as `deno test` does.
    async fn tests(&mut self, runtime: &Runtime, file: &Path, shown: &str) -> io::Result<()> {
        if let Err(error) = crate::install(runtime).await {
            return self.uncaught(shown, &error.to_string());
        }
        let path = file.to_string_lossy();
        let imported = tokio::select! {
            biased;
            imported = runtime.import(&path) => imported.map_err(|error| format!("(in promise) {error}")),
            idle = runtime.wait_for_idle() => Err(match idle {
                Ok(()) => format!("the top-level await of {shown} never settled"),
                Err(error) => error.to_string(),
            }),
        };
        self.replay()?;
        if let Some(error) = imported.err().or_else(|| self.fault()) {
            return self.uncaught(shown, &error);
        }

        let origin = format!("file://{path}");
        let registry = match registry(runtime).await {
            Ok(registry) => registry,
            Err(error) => return self.uncaught(shown, &error.to_string()),
        };
        let plan = match plan(
            runtime,
            &registry,
            self.options.filter.clone(),
            origin,
            Rc::clone(&self.events),
        ) {
            Ok(plan) => plan,
            Err(error) => return self.uncaught(shown, &error.to_string()),
        };
        self.summary.used_only |= plan.used_only;
        self.summary.filtered_out += plan.total - plan.tests.len();
        self.end_output()?;
        if self.options.filter.is_none() || !plan.tests.is_empty() {
            let plural = if plan.tests.len() == 1 { "" } else { "s" };
            writeln!(self.out, "running {} test{plural} from {shown}", plan.tests.len())?;
        }

        let before = call(runtime, &registry, "beforeAll", None, 0).await;
        self.replay()?;
        match before.error.or_else(|| self.fault()) {
            Some(error) => self.uncaught(shown, &error)?,
            None => {
                for test in &plan.tests {
                    if self.stop {
                        break;
                    }
                    self.test(runtime, &registry, test).await?;
                }
            }
        }

        self.progress.ended = true;
        self.end_output()?;
        let after = call(runtime, &registry, "afterAll", None, 0).await;
        self.replay()?;
        match after.error.or_else(|| self.fault()) {
            Some(error) => self.uncaught(shown, &error),
            None => Ok(()),
        }
    }

    /// Run one test, and write its lines.
    async fn test(
        &mut self,
        runtime: &Runtime,
        registry: &Persistent<Object<'static>>,
        test: &Planned,
    ) -> io::Result<()> {
        let ignored = test.ignore == Some(true);
        self.progress.started |= !ignored;
        self.begin(test.name.clone(), test.location.clone())?;
        if ignored {
            return self.finish(Status::Ignored, Duration::ZERO, 0, None);
        }
        let began = Instant::now();
        let outcome = call(runtime, registry, "run", Some(test.index), test.timeout.unwrap_or(0)).await;
        let elapsed = began.elapsed();
        self.replay()?;
        if self.frames.len() > 1 {
            self.frames.truncate(1);
            writeln!(self.out)?;
            self.in_new_line = true;
        }
        let error = outcome.error.clone().or_else(|| self.fault());
        let status = if error.is_some() || outcome.failed_steps > 0 {
            Status::Failed
        } else {
            Status::Ok
        };
        self.stop |= matches!(status, Status::Failed) && self.options.fail_fast;
        self.finish(status, elapsed, outcome.failed_steps, error)
    }

    /// Write what the runtime reported since the last write.
    fn replay(&mut self) -> io::Result<()> {
        for event in self.events.take() {
            match event {
                Event::Output(text) => self.output(&text)?,
                Event::Started { name, location } => self.begin(name, location)?,
                Event::Finished {
                    status,
                    elapsed,
                    failed_steps,
                    error,
                } => self.finish(status, elapsed, failed_steps, error)?,
            }
        }
        Ok(())
    }

    /// The first fault since the last check, as text.
    fn fault(&self) -> Option<String> {
        self.faults.take().into_iter().next().map(|fault| fault.to_string())
    }

    /// Write the line of the start of a test or a step, and make it the innermost one.
    fn begin(&mut self, name: String, location: String) -> io::Result<()> {
        self.end_output()?;
        if !self.in_new_line {
            writeln!(self.out)?;
        }
        write!(self.out, "{}{name} ...", "  ".repeat(self.frames.len()))?;
        self.in_new_line = false;
        self.frames.push(Frame { name, location });
        Ok(())
    }

    /// Write the result of the innermost test or step, count it, and keep its error for the end. The line starts again
    /// with the name when something came after the start, as in Deno.
    fn finish(
        &mut self,
        status: Status,
        elapsed: Duration,
        failed_steps: usize,
        error: Option<String>,
    ) -> io::Result<()> {
        self.end_output()?;
        let path = self
            .frames
            .iter()
            .map(|frame| frame.name.as_str())
            .collect::<Vec<_>>()
            .join(" ... ");
        let Some(frame) = self.frames.pop() else {
            return Ok(());
        };
        if self.in_new_line {
            write!(self.out, "{}{} ...", "  ".repeat(self.frames.len()), frame.name)?;
        }
        let label = match status {
            Status::Ok => "ok".to_owned(),
            Status::Ignored => "ignored".to_owned(),
            Status::Failed if error.is_none() && failed_steps > 0 => {
                let plural = if failed_steps == 1 { "" } else { "s" };
                format!("FAILED (due to {failed_steps} failed step{plural})")
            }
            Status::Failed => "FAILED".to_owned(),
        };
        writeln!(self.out, " {label} ({})", precise(elapsed))?;
        self.in_new_line = true;

        let summary = &mut self.summary;
        let (passed, failed, ignored) = if self.frames.is_empty() {
            (&mut summary.passed, &mut summary.failed, &mut summary.ignored)
        } else {
            (
                &mut summary.passed_steps,
                &mut summary.failed_steps,
                &mut summary.ignored_steps,
            )
        };
        *match status {
            Status::Ok => passed,
            Status::Failed => failed,
            Status::Ignored => ignored,
        } += 1;
        if let Some(text) = error {
            let title = format!("{path} => {}", self.place(&frame.location));
            self.failures.push(Failure { title, text });
        }
        Ok(())
    }

    /// Write a line of `console`, in a block of output.
    fn output(&mut self, text: &str) -> io::Result<()> {
        if self.open_output.is_none() {
            if !self.in_new_line {
                writeln!(self.out)?;
            }
            let kind = match (self.progress.started, self.progress.ended) {
                (false, _) => "pre-test ",
                (true, true) => "post-test ",
                (true, false) => "",
            };
            writeln!(self.out, "------- {kind}output -------")?;
            self.open_output = Some(kind);
            self.in_new_line = true;
        }
        writeln!(self.out, "{text}")
    }

    /// Close the block of output, when one is open.
    fn end_output(&mut self) -> io::Result<()> {
        if let Some(kind) = self.open_output.take() {
            writeln!(self.out, "----- {kind}output end -----")?;
            self.in_new_line = true;
        }
        Ok(())
    }

    /// Record an error of `shown` outside of a test, as Deno does.
    fn uncaught(&mut self, shown: &str, error: &str) -> io::Result<()> {
        if !self.in_new_line {
            writeln!(self.out)?;
        }
        writeln!(self.out, "Uncaught error from {shown} FAILED")?;
        self.in_new_line = true;
        self.open_output = None;
        self.summary.failed += 1;
        let title = format!("{shown} (uncaught error)");
        let text = format!(
            "{error}\nThis error was not caught from a test and caused the test runner to fail on the referenced \
             module.\nIt most likely originated from a dangling promise, event/timeout handler or top-level code."
        );
        match self.failures.iter_mut().find(|failure| failure.title == title) {
            Some(failure) => failure.text = text,
            None => self.failures.push(Failure { title, text }),
        }
        Ok(())
    }

    /// Write the sections `ERRORS` and `FAILURES`, and the line of the counts.
    fn end(&mut self, elapsed: Duration) -> io::Result<()> {
        self.end_output()?;
        if !self.failures.is_empty() {
            writeln!(self.out, "\n ERRORS \n")?;
            for failure in &self.failures {
                writeln!(self.out, "{}\nerror: {}\n", failure.title, failure.text)?;
            }
            writeln!(self.out, " FAILURES \n")?;
            for failure in &self.failures {
                writeln!(self.out, "{}", failure.title)?;
            }
        }
        let summary = self.summary;
        let steps = |count: usize| match count {
            0 => String::new(),
            1 => " (1 step)".to_owned(),
            count => format!(" ({count} steps)"),
        };
        let ignored = if summary.ignored > 0 || summary.ignored_steps > 0 {
            format!(" | {} ignored{}", summary.ignored, steps(summary.ignored_steps))
        } else {
            String::new()
        };
        let filtered = if summary.filtered_out > 0 {
            format!(" | {} filtered out", summary.filtered_out)
        } else {
            String::new()
        };
        writeln!(
            self.out,
            "\n{} | {} passed{} | {} failed{}{ignored}{filtered} ({})\n",
            if summary.failed == 0 { "ok" } else { "FAILED" },
            summary.passed,
            steps(summary.passed_steps),
            summary.failed,
            steps(summary.failed_steps),
            coarse(elapsed),
        )
    }

    /// The path `path` as Deno shows it, relative to the working folder: `./a/b`, or `../a` outside of it.
    fn shown(&self, path: &Path) -> String {
        let mut folder = self.folder.components().peekable();
        let mut path = path.components().peekable();
        while folder.peek().is_some() && folder.peek() == path.peek() {
            folder.next();
            path.next();
        }
        let mut shown = match folder.count() {
            0 => ".".to_owned(),
            parents => vec![".."; parents].join("/"),
        };
        for component in path {
            shown.push('/');
            shown.push_str(&component.as_os_str().to_string_lossy());
        }
        shown
    }

    /// The place of a registration, `path:line:column`, as Deno shows it.
    fn place(&self, location: &str) -> String {
        let mut parts = location.rsplitn(3, ':');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(column), Some(line), Some(path)) => format!("{}:{line}:{column}", self.shown(Path::new(path))),
            _ => location.to_owned(),
        }
    }
}

/// The time of a test or a step, as Deno shows it: from `ns`.
fn precise(elapsed: Duration) -> String {
    match elapsed.as_nanos() {
        0 => "0ms".to_owned(),
        nanoseconds @ 1..1_000 => format!("{nanoseconds}ns"),
        nanoseconds @ 1_000..1_000_000 => format!("{}µs", nanoseconds / 1_000),
        _ => coarse(elapsed),
    }
}

/// The time of a run, as Deno shows it: from `ms`, then in seconds, then in minutes.
fn coarse(elapsed: Duration) -> String {
    match elapsed.as_millis() {
        milliseconds @ 0..1_000 => format!("{milliseconds}ms"),
        milliseconds @ 1_000..60_000 => format!("{}s", milliseconds / 1_000),
        milliseconds => format!("{}m{}s", milliseconds / 60_000, milliseconds / 1_000 % 60),
    }
}

/// Import the registry and keep its namespace across calls into the engine.
async fn registry(runtime: &Runtime) -> Result<Persistent<Object<'static>>, Error> {
    let (settle, settled) = oneshot::channel();
    let started = runtime.with(|ctx| {
        let promise = caught(ctx, ctx.import(REGISTRY))?;
        let settle = Rc::new(Cell::new(Some(settle)));
        let rejected_settle = Rc::clone(&settle);
        let fulfilled = caught(
            ctx,
            Function::new(ctx, "fulfilled", 1, move |ctx, args| {
                if let Some(settle) = settle.take() {
                    _ = settle
                        .send(caught(ctx, Object::from_js(&args.value(0))).map(|object| Persistent::save(&object)));
                }
                Ok(ctx.undefined())
            }),
        )?;
        let rejected = caught(
            ctx,
            Function::new(ctx, "rejected", 1, move |ctx, args| {
                if let Some(settle) = rejected_settle.take() {
                    _ = settle.send(Err(Error::Script(ScriptError::from_value(ctx, &args.value(0)))));
                }
                Ok(ctx.undefined())
            }),
        )?;
        let promise = caught(ctx, Object::from_js(&promise))?;
        let then: Function<'_> = caught(ctx, promise.get("then"))?;
        caught(
            ctx,
            then.call_with_this(promise.as_value(), &[fulfilled.into_value(), rejected.into_value()]),
        )?;
        Ok(())
    });
    started?;
    settled.await.map_err(|_| Error::Stopped)?
}

/// Give the registry the origin of the file and the functions for the steps, and ask it for the tests that run.
fn plan(
    runtime: &Runtime,
    registry: &Persistent<Object<'static>>,
    filter: Option<String>,
    origin: String,
    events: Rc<RefCell<Vec<Event>>>,
) -> Result<Plan, Error> {
    runtime.with(|ctx| {
        let registry = registry.restore(ctx);
        let started = {
            let events = Rc::clone(&events);
            caught(
                ctx,
                Function::new(ctx, "started", 2, move |ctx, args| {
                    events.borrow_mut().push(Event::Started {
                        name: args.get(0)?,
                        location: args.get(1)?,
                    });
                    Ok(ctx.undefined())
                }),
            )?
        };
        let finished = caught(
            ctx,
            Function::new(ctx, "finished", 4, move |ctx, args| {
                let result: String = args.get(0)?;
                let status = match result.as_str() {
                    "ok" => Status::Ok,
                    "ignored" => Status::Ignored,
                    _ => Status::Failed,
                };
                events.borrow_mut().push(Event::Finished {
                    status,
                    elapsed: Duration::from_millis(args.get::<u32>(1)?.into()),
                    failed_steps: args.get(2)?,
                    error: text(args.get(3)?),
                });
                Ok(ctx.undefined())
            }),
        )?;
        let bind = caught(ctx, registry.get::<Function>("bind"))?;
        let arguments = [
            caught(ctx, origin.into_js(ctx))?,
            caught(ctx, started.into_js(ctx))?,
            caught(ctx, finished.into_js(ctx))?,
        ];
        caught(ctx, bind.call(&arguments))?;
        let plan = caught(ctx, registry.get::<Function>("plan"))?;
        let filter = caught(ctx, filter.into_js(ctx))?;
        let value = caught(ctx, plan.call(&[filter]))?;
        caught(ctx, Plan::from_js(&value))
    })
}

/// Call the function `name` of the registry with an optional index, and wait for its outcome. A `timeout` in
/// milliseconds, when it is not `0`, stops a busy loop too. The call ends without an outcome of the registry when it
/// times out, when the engine becomes idle with its promise pending, and when the engine fails: its outcome has the error.
async fn call(
    runtime: &Runtime,
    registry: &Persistent<Object<'static>>,
    name: &'static str,
    index: Option<usize>,
    timeout: u32,
) -> Outcome {
    let (settle, settled) = oneshot::channel();
    let deadline = (timeout > 0).then(|| Instant::now() + Duration::from_millis(timeout.into()));
    runtime.set_deadline(deadline);
    let timed_out = || {
        deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
            .then(|| Outcome::error(format!("Test timed out after {timeout}ms.")))
    };
    let started = runtime.with(|ctx| {
        let registry = registry.restore(ctx);
        let function = caught(ctx, registry.get::<Function>(name))?;
        let argument = index.map(|index| caught(ctx, index.into_js(ctx))).transpose()?;
        let arguments = argument.into_iter().collect::<Vec<_>>();
        let value = caught(ctx, function.call(&arguments))?;
        let promise = caught(ctx, kvik_core::engine::Promise::from_js(&value))?;
        let settle = Rc::new(Cell::new(Some(settle)));
        let rejected_settle = Rc::clone(&settle);
        let fulfilled = caught(
            ctx,
            Function::new(ctx, "fulfilled", 1, move |ctx, args| {
                if let Some(settle) = settle.take() {
                    let result = caught(ctx, Settled::from_js(&args.value(0)));
                    _ = settle.send(match result {
                        Ok(settled) => Ok(Outcome {
                            error: text(settled.failure),
                            failed_steps: settled.failed_steps,
                        }),
                        Err(error) => Err(error),
                    });
                }
                Ok(ctx.undefined())
            }),
        )?;
        let rejected = caught(
            ctx,
            Function::new(ctx, "rejected", 1, move |ctx, args| {
                if let Some(settle) = rejected_settle.take() {
                    _ = settle.send(Ok(Outcome::error(
                        ScriptError::from_value(ctx, &args.value(0)).to_string(),
                    )));
                }
                Ok(ctx.undefined())
            }),
        )?;
        let then: Function<'_> = caught(ctx, promise.as_object().get("then"))?;
        caught(
            ctx,
            then.call_with_this(promise.as_value(), &[fulfilled.into_value(), rejected.into_value()]),
        )?;
        Ok(())
    });
    let outcome = if let Err(error) = started {
        Outcome::error(error.to_string())
    } else {
        tokio::select! {
            biased;
            outcome = settled => match outcome {
                Ok(Ok(outcome)) => outcome,
                Ok(Err(error)) => Outcome::error(error.to_string()),
                Err(_) => Outcome::error(PENDING.to_owned()),
            },
            idle = runtime.wait_for_idle() => Outcome::error(match idle {
                Ok(()) => PENDING.to_owned(),
                Err(error) => error.to_string(),
            }),
            () = sleep_until(deadline) => Outcome::error(PENDING.to_owned()),
        }
    };
    runtime.set_deadline(None);
    timed_out().unwrap_or(outcome)
}

/// The error of a test that the engine left pending.
const PENDING: &str = "Promise resolution is still pending but the event loop has already resolved.";

/// Wait until `deadline`, or forever without one.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{coarse, is_test_name, precise};

    #[test]
    fn a_test_file_has_the_names_of_deno() {
        for name in [
            "test.ts",
            "math_test.ts",
            "math.test.ts",
            "math.test.mjs",
            "a.b.test.js",
        ] {
            assert!(is_test_name(name), "{name}");
        }
        for name in [
            "main.ts",
            "latest.ts",
            "contest.ts",
            "math.test.tsx",
            "test",
            "math.test.json",
        ] {
            assert!(!is_test_name(name), "{name}");
        }
    }

    #[test]
    fn a_time_has_the_units_of_deno() {
        let shown = [
            (Duration::ZERO, "0ms", "0ms"),
            (Duration::from_nanos(900), "900ns", "0ms"),
            (Duration::from_micros(89), "89µs", "0ms"),
            (Duration::from_millis(12), "12ms", "12ms"),
            (Duration::from_millis(1_500), "1s", "1s"),
            (Duration::from_secs(63), "1m3s", "1m3s"),
        ];
        for (elapsed, test, run) in shown {
            assert_eq!((precise(elapsed), coarse(elapsed)), (test.to_owned(), run.to_owned()));
        }
    }
}
