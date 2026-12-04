//! The run of test files, as `deno test`: each file in its own runtime, its tests in the order of their registration,
//! and the output of the `pretty` reporter of Deno.

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use kvik_core::error::caught;
use kvik_core::{Error, Runtime, ScriptError};
use rquickjs::function::This;
use rquickjs::{Ctx, Function, Module, Object, Promise, Value};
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
    /// Stop after the first failure.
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
    /// A test had `only`. Such a run fails, as in Deno.
    pub used_only: bool,
}

/// The test files of `paths`, as `deno test` finds them, in name order. A path to a file is a test file. Below a
/// folder, a test file has the name `test`, or a name that ends with `_test` or `.test`, and the extension `.ts`,
/// `.mts`, `.js`, or `.mjs`. A folder whose name starts with `.`, and `node_modules`, stay out.
///
/// # Errors
///
/// Returns the error of a path that cannot be read.
pub fn find_files(paths: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for path in paths {
        if std::fs::metadata(path)?.is_dir() {
            folders.push(path.clone());
        } else {
            files.push(path.clone());
        }
    }
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if path.is_dir() {
                if !name.starts_with('.') && name != "node_modules" {
                    folders.push(path);
                }
            } else if is_test_name(&name) {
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
    // The stem is `test`, or it ends with `_test` or `.test`.
    EXTENSIONS.contains(&extension)
        && stem
            .strip_suffix("test")
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(['_', '.']))
}

/// A failure of the run, for the sections `ERRORS` and `FAILURES` of the end.
struct Failure {
    /// The name of the test and its place, or the file of an error outside of a test.
    title: String,
    /// The error, after `error: `.
    text: String,
}

/// The state of a run.
struct Run<'out, W: Write> {
    out: &'out mut W,
    options: &'out Options,
    summary: Summary,
    failures: Vec<Failure>,
}

/// Run the tests of each file of `files`, each file in a new runtime from `start`, and write the output of the
/// `pretty` reporter of Deno to `out`. The runner adds `kvik:test` and `kvik:assert` to each runtime.
///
/// # Errors
///
/// Returns the error of a write to `out`.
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
        summary: Summary::default(),
        failures: Vec::new(),
    };
    for file in files {
        run.file(file, &start).await?;
        if options.fail_fast && run.summary.failed > 0 {
            break;
        }
    }
    run.end(began.elapsed())?;
    Ok(run.summary)
}

/// How the call of a test ended.
enum Ended {
    /// The test ran to its end.
    Ran(Outcome),
    /// The test ran past its timeout.
    TimedOut(u64),
    /// The engine became idle with the promise of the test still pending.
    Pending,
}

/// The outcome of a test, as `run` of the registry gives it.
struct Outcome {
    error: Option<ScriptError>,
    failed_steps: usize,
    steps: Vec<Step>,
}

/// A step of a test, in the order of its start.
struct Step {
    depth: usize,
    name: String,
    result: String,
    milliseconds: u64,
    error: Option<ScriptError>,
    location: Option<String>,
}

/// A registered test, as `descriptions` of the registry gives it.
struct Description {
    index: usize,
    name: String,
    ignore: bool,
    only: bool,
    timeout: u64,
    location: Option<String>,
}

impl<W: Write> Run<'_, W> {
    /// Run the tests of `file` in a new runtime from `start`.
    async fn file(&mut self, file: &Path, start: &impl AsyncFn() -> Result<Runtime, Error>) -> io::Result<()> {
        let shown = shown(&file.display().to_string());
        let runtime = match start().await {
            Ok(runtime) => runtime,
            Err(error) => return self.uncaught(&shown, &error.to_string()),
        };
        let console = Rc::new(RefCell::new(Vec::new()));
        let faults = Rc::new(RefCell::new(Vec::new()));
        {
            let console = Rc::clone(&console);
            runtime.set_console_function(move |_level, text| console.borrow_mut().push(text));
            let faults = Rc::clone(&faults);
            runtime.set_fault_function(move |fault| faults.borrow_mut().push(fault));
        }
        let ran = self.tests(&runtime, file, &shown, &console, &faults).await;
        // The first fault of the end is the error of the file.
        let shutdown = runtime.shutdown().await;
        ran?;
        if let Err(error) = shutdown {
            self.uncaught(&shown, &error.to_string())?;
        }
        Ok(())
    }

    /// Import `file` into `runtime`, and run its tests.
    async fn tests(
        &mut self,
        runtime: &Runtime,
        file: &Path,
        shown: &str,
        console: &Rc<RefCell<Vec<String>>>,
        faults: &Rc<RefCell<Vec<ScriptError>>>,
    ) -> io::Result<()> {
        if let Err(error) = crate::install(runtime).await {
            return self.uncaught(shown, &error.to_string());
        }
        let path = match std::fs::canonicalize(file) {
            Ok(path) => path,
            Err(error) => return self.uncaught(shown, &format!("cannot read {shown}: {error}")),
        };
        let path = path.to_string_lossy().into_owned();
        let origin = format!("file://{path}");
        let imported = tokio::select! {
            biased;
            imported = runtime.import(&path) => imported.map_err(|error| error.to_string()),
            idle = runtime.wait_for_idle() => Err(match idle {
                Ok(()) => format!("the top-level await of {shown} never settled"),
                Err(error) => error.to_string(),
            }),
        };
        self.flush_console(console)?;
        let fault = faults.borrow_mut().drain(..).next();
        if let Some(error) = imported.err().or_else(|| fault.map(|fault| fault.to_string())) {
            return self.uncaught(shown, &error);
        }

        let all = match descriptions(runtime, None).await {
            Ok(all) => all,
            Err(error) => return self.uncaught(shown, &error.to_string()),
        };
        let matched = match &self.options.filter {
            Some(filter) => match descriptions(runtime, Some(filter.clone())).await {
                Ok(matched) => matched,
                Err(error) => return self.uncaught(shown, &error.to_string()),
            },
            None => all.iter().map(Description::copy).collect(),
        };
        let used_only = matched.iter().any(|test| test.only);
        self.summary.used_only |= used_only;
        let chosen: Vec<Description> = matched.into_iter().filter(|test| !used_only || test.only).collect();
        self.summary.filtered_out += all.len() - chosen.len();
        if chosen.is_empty() {
            return Ok(());
        }
        let plural = if chosen.len() == 1 { "" } else { "s" };
        writeln!(self.out, "running {} test{plural} from {shown}", chosen.len())?;
        for test in chosen {
            let failed = self.test(runtime, &test, &origin, console, faults).await?;
            if failed && self.options.fail_fast {
                return Ok(());
            }
        }

        let finished = finish(runtime).await;
        self.flush_console(console)?;
        let fault = faults.borrow_mut().drain(..).next();
        match finished {
            Err(error) => self.uncaught(shown, &error.to_string()),
            Ok(Some(error)) => self.uncaught(shown, &error.to_string()),
            Ok(None) => match fault {
                Some(fault) => self.uncaught(shown, &fault.to_string()),
                None => Ok(()),
            },
        }
    }

    /// Run one test, write its lines, and give whether it failed.
    async fn test(
        &mut self,
        runtime: &Runtime,
        test: &Description,
        origin: &str,
        console: &Rc<RefCell<Vec<String>>>,
        faults: &Rc<RefCell<Vec<ScriptError>>>,
    ) -> io::Result<bool> {
        if test.ignore {
            writeln!(self.out, "{} ... ignored (0ms)", test.name)?;
            self.summary.ignored += 1;
            return Ok(false);
        }
        console.borrow_mut().clear();
        faults.borrow_mut().clear();
        let began = Instant::now();
        let ended = call_test(runtime, test, origin).await;
        let elapsed = began.elapsed();
        let output: Vec<String> = console.borrow_mut().drain(..).collect();
        let fault = faults.borrow_mut().drain(..).next();
        let (error, steps, failed_steps) = match ended {
            Ok(Ended::Ran(outcome)) => (
                outcome.error.map(|error| error.to_string()),
                outcome.steps,
                outcome.failed_steps,
            ),
            Ok(Ended::TimedOut(limit)) => (Some(format!("Test timed out after {limit}ms.")), Vec::new(), 0),
            Ok(Ended::Pending) => (
                Some("Promise resolution is still pending but the event loop has already resolved.".to_owned()),
                Vec::new(),
                0,
            ),
            Err(error) => (Some(error.to_string()), Vec::new(), 0),
        };
        // A fault during the test, such as a rejection that no code handles, fails it.
        let error = error.or_else(|| fault.map(|fault| fault.to_string()));
        let failed = error.is_some() || failed_steps > 0;

        if !output.is_empty() || !steps.is_empty() {
            writeln!(self.out, "{} ...", test.name)?;
        }
        if !output.is_empty() {
            writeln!(self.out, "------- output -------")?;
            for line in &output {
                writeln!(self.out, "{line}")?;
            }
            writeln!(self.out, "----- output end -----")?;
        }
        self.steps(&mut vec![test.name.clone()], &steps)?;
        let result = match (&error, failed_steps) {
            (None, 0) => "ok".to_owned(),
            (None, count) => format!(
                "FAILED (due to {count} failed step{})",
                if count == 1 { "" } else { "s" }
            ),
            (Some(_), _) => "FAILED".to_owned(),
        };
        writeln!(self.out, "{} ... {result} ({})", test.name, duration(elapsed))?;

        if let Some(error) = error {
            self.failures.push(Failure {
                title: format!("{} => {}", test.name, place(test.location.as_deref())),
                text: error,
            });
        }
        if failed {
            self.summary.failed += 1;
        } else {
            self.summary.passed += 1;
        }
        Ok(failed)
    }

    /// Write the lines of `steps`, and count them: a step with steps writes a line at its start too, as in Deno.
    /// `path` holds the names of the test and of the parent steps.
    fn steps(&mut self, path: &mut Vec<String>, steps: &[Step]) -> io::Result<()> {
        let mut index = 0;
        while let Some(step) = steps.get(index) {
            // The steps of this step follow it, with a greater depth.
            let end = steps[index + 1..]
                .iter()
                .position(|later| later.depth <= step.depth)
                .map_or(steps.len(), |offset| index + 1 + offset);
            let indent = "  ".repeat(step.depth);
            path.push(step.name.clone());
            if end > index + 1 {
                writeln!(self.out, "{indent}{} ...", step.name)?;
                self.steps(path, &steps[index + 1..end])?;
            }
            self.step_line(step, &indent)?;
            match (step.result.as_str(), &step.error) {
                ("ok", _) => self.summary.passed_steps += 1,
                ("failed", error) => {
                    self.summary.failed_steps += 1;
                    if let Some(error) = error {
                        self.failures.push(Failure {
                            title: format!("{} => {}", path.join(" ... "), place(step.location.as_deref())),
                            text: error.to_string(),
                        });
                    }
                }
                _ => {}
            }
            path.pop();
            index = end;
        }
        Ok(())
    }

    /// Write the result line of `step`.
    fn step_line(&mut self, step: &Step, indent: &str) -> io::Result<()> {
        let result = match step.result.as_str() {
            "ok" => "ok",
            "ignored" => "ignored",
            _ => "FAILED",
        };
        writeln!(self.out, "{indent}{} ... {result} ({}ms)", step.name, step.milliseconds)
    }

    /// Record an error of `shown` outside of a test, as Deno does.
    fn uncaught(&mut self, shown: &str, error: &str) -> io::Result<()> {
        writeln!(self.out, "Uncaught error from {shown} FAILED")?;
        self.summary.failed += 1;
        self.failures.push(Failure {
            title: format!("{shown} (uncaught error)"),
            text: format!(
                "{error}\nThis error was not caught from a test and caused the test runner to fail on the referenced \
                 module.\nIt most likely originated from a dangling promise, event/timeout handler or top-level code."
            ),
        });
        Ok(())
    }

    /// Write the `console` entries that wait.
    fn flush_console(&mut self, console: &Rc<RefCell<Vec<String>>>) -> io::Result<()> {
        for line in console.borrow_mut().drain(..) {
            writeln!(self.out, "{line}")?;
        }
        Ok(())
    }

    /// Write the sections `ERRORS` and `FAILURES`, and the line of the counts.
    fn end(&mut self, elapsed: Duration) -> io::Result<()> {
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
        let count = |count: usize, label: &str| {
            if count == 0 {
                String::new()
            } else {
                format!(" | {count} {label}")
            }
        };
        writeln!(
            self.out,
            "\n{} | {} passed{} | {} failed{}{}{} ({})\n",
            // As in Deno, a run with `only` fails, and its line still says `ok`.
            if summary.failed == 0 { "ok" } else { "FAILED" },
            summary.passed,
            steps(summary.passed_steps),
            summary.failed,
            steps(summary.failed_steps),
            count(summary.ignored, "ignored"),
            count(summary.filtered_out, "filtered out"),
            duration(elapsed),
        )
    }
}

impl Description {
    /// A copy of the description.
    fn copy(&self) -> Self {
        Self {
            index: self.index,
            name: self.name.clone(),
            ignore: self.ignore,
            only: self.only,
            timeout: self.timeout,
            location: self.location.clone(),
        }
    }
}

/// The path `path` as Deno shows it: `./` and the path below the working folder, else the whole path.
fn shown(path: &str) -> String {
    let folder = std::env::current_dir()
        .ok()
        .and_then(|folder| folder.canonicalize().ok());
    let absolute = Path::new(path).canonicalize().unwrap_or_else(|_| PathBuf::from(path));
    match folder.as_deref().and_then(|folder| absolute.strip_prefix(folder).ok()) {
        Some(relative) => format!("./{}", relative.display()),
        None => path.to_owned(),
    }
}

/// The place of a registration, `path:line:column`, as Deno shows it.
fn place(location: Option<&str>) -> String {
    let Some(location) = location else {
        return "unknown".to_owned();
    };
    // The line and the column follow the path.
    let mut parts = location.rsplitn(3, ':');
    let (Some(column), Some(line), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
        return location.to_owned();
    };
    format!("{}:{line}:{column}", shown(path))
}

/// The time of a test, as Deno shows it.
fn duration(elapsed: Duration) -> String {
    let milliseconds = elapsed.as_millis();
    if milliseconds == 0 {
        format!("{}µs", elapsed.as_micros())
    } else if milliseconds < 1000 {
        format!("{milliseconds}ms")
    } else {
        format!("{}s", elapsed.as_secs())
    }
}

/// The namespace of the registry.
async fn registry<'js>(ctx: &Ctx<'js>) -> Result<Object<'js>, Error> {
    let promise = caught(ctx, Module::import(ctx, REGISTRY))?;
    caught(ctx, promise.into_future().await)
}

/// Run the `afterAll` hooks of the file, and give the error of the first one that throws.
async fn finish(runtime: &Runtime) -> Result<Option<ScriptError>, Error> {
    runtime
        .with(async move |ctx: Ctx<'_>| {
            let function: Function<'_> = caught(&ctx, registry(&ctx).await?.get("finish"))?;
            let promise: Promise<'_> = caught(&ctx, function.call(()))?;
            let failed: Option<Object<'_>> = caught(&ctx, promise.into_future().await)?;
            match failed {
                Some(failed) => Ok(Some(ScriptError::from_value(&ctx, &caught(&ctx, failed.get("error"))?))),
                None => Ok(None),
            }
        })
        .await
}

/// The tests of the file whose name matches `filter`.
async fn descriptions(runtime: &Runtime, filter: Option<String>) -> Result<Vec<Description>, Error> {
    runtime
        .with(async move |ctx: Ctx<'_>| {
            let function: Function<'_> = caught(&ctx, registry(&ctx).await?.get("descriptions"))?;
            let list: Vec<Object<'_>> = caught(&ctx, function.call((filter,)))?;
            list.into_iter()
                .map(|test| {
                    Ok(Description {
                        index: caught(&ctx, test.get("index"))?,
                        name: caught(&ctx, test.get("name"))?,
                        ignore: caught(&ctx, test.get("ignore"))?,
                        only: caught(&ctx, test.get("only"))?,
                        timeout: caught(&ctx, test.get("timeout"))?,
                        location: caught(&ctx, test.get("location"))?,
                    })
                })
                .collect()
        })
        .await
}

/// Run `test` with its timeout. The engine stops a busy loop at the timeout too.
async fn call_test(runtime: &Runtime, test: &Description, origin: &str) -> Result<Ended, Error> {
    let index = test.index;
    let origin = origin.to_owned();
    let (settle, settled) = oneshot::channel();
    // A synchronous test runs inside the start, so the deadline comes first.
    let limit = (test.timeout > 0).then(|| Duration::from_millis(test.timeout));
    let deadline = limit.map(|limit| Instant::now() + limit);
    runtime.set_deadline(deadline);
    let timed_out = || deadline.is_some_and(|deadline| Instant::now() >= deadline);
    // The test waits outside the engine, so a promise that never settles leaves the engine idle.
    let started = runtime
        .with(async move |ctx: Ctx<'_>| {
            let function: Function<'_> = caught(&ctx, registry(&ctx).await?.get("run"))?;
            let promise: Promise<'_> = caught(&ctx, function.call((index, origin)))?;
            let settle = Rc::new(Cell::new(Some(settle)));
            let rejected_settle = Rc::clone(&settle);
            let fulfilled = Function::new(ctx.clone(), move |outcome: Object<'_>| {
                if let Some(settle) = settle.take() {
                    // The runner has left.
                    _ = settle.send(outcome_of(&outcome.ctx().clone(), &outcome));
                }
            });
            // `run` catches each throw, so only an interrupt rejects it.
            let rejected = Function::new(ctx.clone(), move |reason: Value<'_>| {
                if let Some(settle) = rejected_settle.take() {
                    let error = ScriptError::from_value(&reason.ctx().clone(), &reason);
                    _ = settle.send(Err(Error::Script(error)));
                }
            });
            let then: Function<'_> = caught(&ctx, promise.get("then"))?;
            caught(
                &ctx,
                then.call::<_, Value<'_>>((This(promise), caught(&ctx, fulfilled)?, caught(&ctx, rejected)?)),
            )?;
            Ok(())
        })
        .await;
    if let Err(error) = started {
        runtime.set_deadline(None);
        return if timed_out() {
            Ok(Ended::TimedOut(test.timeout))
        } else {
            Err(error)
        };
    }
    let ended = tokio::select! {
        biased;
        // The engine drops the callbacks with a promise that can never settle, so a lost sender means `Pending`.
        outcome = settled => outcome.map_or(Ok(Ended::Pending), |outcome| outcome.map(Ended::Ran)),
        idle = runtime.wait_for_idle() => idle.map(|()| Ended::Pending),
        () = sleep_until(deadline) => Ok(Ended::TimedOut(test.timeout)),
    };
    runtime.set_deadline(None);
    // An interrupt of a busy loop ends the test with an error past the deadline.
    if timed_out() {
        return Ok(Ended::TimedOut(test.timeout));
    }
    ended
}

/// Wait until `deadline`, or forever without one.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

/// The outcome of the object that `run` of the registry fulfills with.
fn outcome_of<'js>(ctx: &Ctx<'js>, outcome: &Object<'js>) -> Result<Outcome, Error> {
    let failed: Option<Object<'_>> = caught(ctx, outcome.get("failed"))?;
    let error = match failed {
        Some(failed) => Some(ScriptError::from_value(
            ctx,
            &caught(ctx, failed.get::<_, Value<'_>>("error"))?,
        )),
        None => None,
    };
    let steps: Vec<Object<'_>> = caught(ctx, outcome.get("steps"))?;
    let steps = steps
        .into_iter()
        .map(|step| {
            let result: String = caught(ctx, step.get("result"))?;
            let error: Value<'_> = caught(ctx, step.get("error"))?;
            let milliseconds: f64 = caught(ctx, step.get("milliseconds"))?;
            Ok(Step {
                depth: caught(ctx, step.get("depth"))?,
                name: caught(ctx, step.get("name"))?,
                error: (result == "failed" && !error.is_undefined()).then(|| ScriptError::from_value(ctx, &error)),
                result,
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a step takes less than 2^64 ms"
                )]
                milliseconds: milliseconds.max(0.0) as u64,
                location: caught(ctx, step.get("location"))?,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Outcome {
        error,
        failed_steps: caught(ctx, outcome.get("failedSteps"))?,
        steps,
    })
}

#[cfg(test)]
mod tests {
    use super::is_test_name;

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
}
