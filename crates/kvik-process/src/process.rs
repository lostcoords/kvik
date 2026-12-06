//! The natives of `kvik:internal/process/native`, the native module of `kvik:process`: a program that a script starts, without a shell.
//! - `processSpawn` starts a program and gives its child. `processStatus` gives the status of the leader at its exit.
//! - `processRead` reads one chunk of stdout or stderr, and gives `undefined` at the end. `processClose` closes a pipe.
//! - `processKill` sends a signal to the group. `processStop` stops the group.
//! - `processEnv` reads a variable of the environment of the process.
//! - `processArgs` gives the arguments of the script. `processExit` ends the process. `processExitCode`
//!   and `processSetExitCode` read and set the code of the normal end.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use kvik_core::engine::{Class, Ctx, Function, Instance, IntoJs, Object, Uint8Array};
use kvik_core::native::{Operations, reject, spawn_promise, state};
use rustix::process::Pid;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::Host;
use crate::programs::{Program, SpawnedStatus, kill_rest_of_group, signal_group, signal_of, spawn_program};

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// A spawned program. The wait of `processStatus` keeps the event loop alive until it ends.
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
    /// A cancel stops the group of a running program.
    stop: CancellationToken,
}

impl Child {
    fn new(spawned: crate::programs::Spawned) -> Self {
        Self {
            state: Rc::new(RefCell::new(ChildState {
                group: spawned.group,
                pipes: [Pipe::of(spawned.stdout), Pipe::of(spawned.stderr)],
                status: spawned.status,
                stop: spawned.stop,
            })),
        }
    }
}

/// An output pipe.
struct Pipe {
    /// `None` without a pipe or after a close.
    reader: Option<Box<dyn AsyncRead + Unpin>>,
    /// The read in flight. A close aborts it.
    operations: Operations,
}

impl Pipe {
    fn of(reader: Option<impl AsyncRead + Unpin + 'static>) -> Self {
        Self {
            reader: reader.map(|reader| Box::new(reader) as Box<dyn AsyncRead + Unpin>),
            operations: Operations::default(),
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
        Function::new(ctx, "processSpawn", 7, |ctx, args| {
            let env_values = args.get::<Vec<String>>(3)?;
            let env = env_values
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[name, value]| (name.clone(), value.clone()))
                .collect::<BTreeMap<_, _>>();
            let program = Program {
                command: args.get(0)?,
                args: args.get(1)?,
                cwd: args.get(2)?,
                env,
                clear_env: args.get(4)?,
                stdout: args.get(5)?,
                stderr: args.get(6)?,
            };
            let spawned = spawn_program(&program).map_err(|failure| reject(ctx, failure))?;
            let pid = spawned.group.as_raw_nonzero().get();
            let child = Instance::new(ctx, Child::new(spawned))?;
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
                    let status = result.map_err(|message| ctx.throw_error(&message))?;
                    let answer = Object::new(ctx)?;
                    answer.set("code", status.code)?;
                    if let Some(signal) = status.signal {
                        answer.set("signal", signal)?;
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
                return Err(ctx.throw_type_error(&format!("Invalid signal: {name}")));
            };
            if state.status.borrow().is_some() {
                return Err(ctx.throw_type_error("Child process has already terminated"));
            }
            signal_group(state.group, signal).map_err(|error| ctx.throw_error(&error.to_string()))?;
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
    object.set(
        "processRead",
        Function::new(ctx, "processRead", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let stderr = args.get::<bool>(1)?;
            let state = Rc::clone(&child.data().state);
            let reader = state.borrow_mut().pipes[usize::from(stderr)].reader.take();
            let held = Rc::clone(&state);
            let state = state.borrow();
            state.pipes[usize::from(stderr)]
                .operations
                .promise(
                    ctx,
                    async move {
                        let Some(mut reader) = reader else {
                            return Ok::<_, String>(None);
                        };
                        let mut buffer = vec![0; CHUNK];
                        let count = reader.read(&mut buffer).await.map_err(|error| {
                            format!(
                                "could not read the {}: {error}",
                                if stderr { "stderr" } else { "stdout" }
                            )
                        })?;
                        if count == 0 {
                            return Ok(None);
                        }
                        held.borrow_mut().pipes[usize::from(stderr)].reader = Some(reader);
                        Ok(Some(buffer[..count].to_vec()))
                    },
                    |ctx, result| match result {
                        Ok(bytes) => bytes.map_or_else(
                            || Ok(ctx.undefined()),
                            |bytes| Uint8Array::from_vec(ctx, bytes).and_then(|value| value.into_js(ctx)),
                        ),
                        Err(message) => Err(ctx.throw_error(&message)),
                    },
                )
                .and_then(|value| value.into_js(ctx))
        })?,
    )?;
    object.set(
        "processClose",
        Function::new(ctx, "processClose", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let stderr = args.get::<bool>(1)?;
            let mut state = child.data().state.borrow_mut();
            let pipe = &mut state.pipes[usize::from(stderr)];
            pipe.reader = None;
            pipe.operations.close();
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}
