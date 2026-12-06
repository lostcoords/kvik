//! The natives of `kvik:internal/process/native`, the native module of `kvik:process`: a program that a script starts, without a shell.
//! - `processSpawn` starts a program and gives its child. `processStatus` gives the status of the leader at its exit.
//! - `processRead` reads one chunk of stdout or stderr, and gives `undefined` at the end. `processClose` closes a pipe.
//! - `processKill` sends a signal to the group. `processStop` stops the group, and a free of the child does too.
//! - `processEnv` reads a variable of the environment of the process.
//! - `processArgs` gives the arguments of the script. `processExit` ends the process. `processExitCode`
//!   and `processSetExitCode` read and set the code of the normal end.

use std::cell::RefCell;
use std::rc::Rc;

use kvik_core::engine::{Class, Ctx, FromJs, Function, Instance, IntoJs, Object, Uint8Array};
use kvik_core::error::{ErrorClass, throw};
use kvik_core::native::{reject, spawn_promise, state};
use rustix::process::Pid;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::Host;
use crate::programs::{Program, SpawnedStatus, kill_rest_of_group, signal_group, signal_of, spawn_program};

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// A spawned program. A free of the child stops a program that still runs.
pub(crate) struct Child {
    state: Rc<RefCell<ChildState>>,
}

impl Class for Child {
    const NAME: &'static str = "ProcessChild";
}

/// The mutable state shared with pending status and pipe operations.
struct ChildState {
    group: Pid,
    /// stdout, then stderr.
    pipes: [Pipe; 2],
    status: watch::Receiver<SpawnedStatus>,
    /// A cancel stops the group of a running program. A free of the child cancels it.
    stop: CancellationToken,
    /// Keep the runtime alive while the child exists.
    _hold: kvik_core::engine::Hold,
}

impl Drop for ChildState {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl Child {
    fn new(spawned: crate::programs::Spawned, hold: kvik_core::engine::Hold) -> Self {
        Self {
            state: Rc::new(RefCell::new(ChildState {
                group: spawned.group,
                pipes: [Pipe::of(spawned.stdout), Pipe::of(spawned.stderr)],
                status: spawned.status,
                stop: spawned.stop,
                _hold: hold,
            })),
        }
    }
}

/// An output stream of a program. The name in JavaScript is `stdout` or `stderr`.
#[derive(Clone, Copy)]
enum Stream {
    /// The index of its pipe is 0.
    Stdout = 0,
    /// The index of its pipe is 1.
    Stderr = 1,
}

impl Stream {
    fn name(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

impl<'js> FromJs<'js> for Stream {
    fn from_js(value: &kvik_core::engine::Value<'js>) -> Result<Self, kvik_core::engine::Thrown> {
        match String::from_js(value)?.as_str() {
            "stdout" => Ok(Self::Stdout),
            "stderr" => Ok(Self::Stderr),
            other => Err(throw(
                value.ctx(),
                ErrorClass::TypeError,
                &format!("Invalid stream: {other}"),
            )),
        }
    }
}

/// An output pipe.
struct Pipe {
    /// `None` without a pipe or after a close.
    reader: Option<Box<dyn AsyncRead + Unpin>>,
    /// A close cancels it, so a pending read ends.
    closed: CancellationToken,
}

impl Pipe {
    fn of(reader: Option<impl AsyncRead + Unpin + 'static>) -> Self {
        Self {
            reader: reader.map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>),
            closed: CancellationToken::new(),
        }
    }
}

/// Add the functions of the process itself to `object`, the export object of the native module: `processArgs`,
/// `processExit`, `processExitCode`, and `processSetExitCode`.
pub(crate) fn add_own<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "processArgs",
        Function::new(ctx, "processArgs", 0, |ctx, _args| {
            state::<Rc<Host>>(ctx)?.args.borrow().to_vec().into_js(ctx)
        })?,
    )?;
    object.set(
        "processExitCode",
        Function::new(ctx, "processExitCode", 0, |ctx, _args| {
            state::<Rc<Host>>(ctx)?.exit_code.get().into_js(ctx)
        })?,
    )?;
    object.set(
        "processSetExitCode",
        Function::new(ctx, "processSetExitCode", 1, |ctx, args| {
            state::<Rc<Host>>(ctx)?.exit_code.set(args.get(0)?);
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processExit",
        Function::new(ctx, "processExit", 1, |ctx, args| {
            let code = args.get(0)?;
            let host = state::<Rc<Host>>(ctx)?;
            host.exit_code.set(code);
            let exit = Rc::clone(&host.exit.borrow());
            exit(code);
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// Add the functions of `kvik:process` to `object`, and the functions of the pipes.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "processEnv",
        Function::new(ctx, "processEnv", 1, |ctx, args| {
            std::env::var(args.get::<String>(0)?).ok().into_js(ctx)
        })?,
    )?;
    object.set(
        "processSpawn",
        Function::new(ctx, "processSpawn", 1, |ctx, args| {
            let program = args.get::<Program>(0)?;
            let spawned = spawn_program(&program).map_err(|failure| reject(ctx, failure))?;
            let pid = spawned.group.as_raw_nonzero().get();
            let child = Instance::new(ctx, Child::new(spawned, ctx.hold()))?;
            let answer = Object::new(ctx)?;
            answer.set("child", child)?;
            answer.set("pid", pid)?;
            Ok(answer.into_value())
        })?,
    )?;
    object.set(
        "processStatus",
        Function::new(ctx, "processStatus", 1, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let state = Rc::clone(&child.data().state);
            let mut status = state.borrow().status.clone();
            spawn_promise(
                ctx,
                async move {
                    let _keep = state;
                    status
                        .wait_for(Option::is_some)
                        .await
                        .ok()
                        .and_then(|status| status.clone())
                        .unwrap_or_else(|| Err("the wait of the program ended".to_owned()))
                },
                |ctx, result| {
                    let status = result.map_err(|message| throw(ctx, ErrorClass::Error, &message))?;
                    let answer = Object::new(ctx)?;
                    answer.set("code", status.code)?;
                    match status.signal {
                        Some(signal) => answer.set("signal", signal)?,
                        None => answer.set("signal", null(ctx)?)?,
                    }
                    Ok(answer.into_value())
                },
            )
            .and_then(|value| value.into_js(ctx))
        })?,
    )?;
    object.set(
        "processKill",
        Function::new(ctx, "processKill", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let name = args.get::<String>(1)?;
            let state = child.data().state.borrow();
            let Some(signal) = signal_of(&name) else {
                return Err(throw(ctx, ErrorClass::TypeError, &format!("Invalid signal: {name}")));
            };
            if state.status.borrow().is_some() {
                return Err(throw(
                    ctx,
                    ErrorClass::TypeError,
                    "Child process has already terminated",
                ));
            }
            signal_group(state.group, signal).map_err(|error| throw(ctx, ErrorClass::Error, &error.to_string()))?;
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processStop",
        Function::new(ctx, "processStop", 1, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let state = child.data().state.borrow();
            if state.status.borrow().is_some() {
                kill_rest_of_group(state.group);
            } else {
                state.stop.cancel();
            }
            Ok(ctx.undefined())
        })?,
    )?;
    add_pipes(ctx, object)
}

/// Add `processRead` and `processClose`.
fn add_pipes<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set("processRead", Function::new(ctx, "processRead", 2, |ctx, args| {
        let child = args.get::<Instance<'_, Child>>(0)?;
        let stream = args.get::<Stream>(1)?;
        let state = Rc::clone(&child.data().state);
        let (reader, closed) = {
            let mut state = state.borrow_mut();
            let pipe = &mut state.pipes[stream as usize];
            (pipe.reader.take(), pipe.closed.clone())
        };
        spawn_promise(
            ctx,
            async move {
                let Some(mut reader) = reader else { return Ok::<_, String>(None); };
                let mut buffer = vec![0; CHUNK];
                let count = tokio::select! {
                    read = reader.read(&mut buffer) => read.map_err(|error| format!("could not read the {}: {error}", stream.name()))?,
                    () = closed.cancelled() => return Ok(None),
                };
                if count == 0 || closed.is_cancelled() {
                    return Ok(None);
                }
                state.borrow_mut().pipes[stream as usize].reader = Some(reader);
                Ok(Some(buffer[..count].to_vec()))
            },
            |ctx, result| match result {
                Ok(bytes) => bytes.map_or_else(|| Ok(ctx.undefined()), |bytes| Uint8Array::from_vec(ctx, bytes).and_then(|value| value.into_js(ctx))),
                Err(message) => Err(throw(ctx, ErrorClass::Error, &message)),
            },
        ).and_then(|value| value.into_js(ctx))
    })?)?;
    object.set(
        "processClose",
        Function::new(ctx, "processClose", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let stream = args.get::<Stream>(1)?;
            let mut state = child.data().state.borrow_mut();
            let pipe = &mut state.pipes[stream as usize];
            pipe.reader = None;
            pipe.closed.cancel();
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// Make a JavaScript null value for the nullable process status field.
fn null(ctx: Ctx<'_>) -> Result<kvik_core::engine::Value<'_>, kvik_core::engine::Thrown> {
    ctx.eval("null", "kvik:process/null")
}
