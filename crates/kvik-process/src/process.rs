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

use kvik_core::engine::{Class, CompletionId, Ctx, Function, Instance, IntoJs, Object, Uint8Array};
use kvik_core::native::{Operations, reject, spawn_promise_with_id, state};
use kvik_core::os::OsError;
use rustix::process::Pid;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::ChildStdin;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::Host;
use crate::programs::{Io, Program, SpawnedStatus, kill_rest_of_group, signal_group, signal_of, spawn_program};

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
    /// The process, which leads its group when it is detached.
    pid: Pid,
    /// The pipe of stdin: `None` without one, after its end, or while a write has it.
    stdin: Option<ChildStdin>,
    /// Whether the end came while a write had the pipe: the write drops it then.
    stdin_ended: bool,
    /// The write in flight, which a destroy aborts, and with it the pipe.
    writes: Operations,
    /// stdout, then stderr.
    pipes: [Pipe; 2],
    status: watch::Receiver<SpawnedStatus>,
    /// The completion of the wait of `processStatus`, which `childRef` references and unreferences.
    exit: Option<CompletionId>,
    /// A cancel stops the group of a running program.
    stop: CancellationToken,
}

impl Child {
    fn new(spawned: crate::programs::Spawned) -> Self {
        Self {
            state: Rc::new(RefCell::new(ChildState {
                pid: spawned.pid,
                stdin: spawned.stdin,
                stdin_ended: false,
                writes: Operations::default(),
                pipes: [Pipe::of(spawned.stdout), Pipe::of(spawned.stderr)],
                status: spawned.status,
                exit: None,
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
            let piped = |keep: bool| if keep { Io::Pipe } else { Io::Ignore };
            let program = Program {
                command: args.get(0)?,
                args: args.get(1)?,
                argv0: None,
                cwd: args.get(2)?,
                env,
                clear_env: args.get(4)?,
                stdio: [Io::Ignore, piped(args.get(5)?), piped(args.get(6)?)],
                detached: true,
                uid: None,
                gid: None,
            };
            let spawned = spawn_program(&program).map_err(|error| reject(ctx, deno_failure(&program, &error)))?;
            let pid = spawned.pid.as_raw_nonzero().get();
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
            let held = Rc::clone(&state);
            let (promise, id) = spawn_promise_with_id(
                ctx,
                async move {
                    let _keep = held;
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
            )?;
            state.borrow_mut().exit = Some(id);
            promise.into_js(ctx)
        })?,
    )?;
    add_group_controls(ctx, object)?;
    add_pipes(ctx, object)?;
    add_child(ctx, object)
}

/// Add `processKill` and `processStop` of `kvik:process`, which act on the process group of a child.
fn add_group_controls<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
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
            signal_group(state.pid, signal).map_err(|error| ctx.throw_error(&error.to_string()))?;
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "processStop",
        Function::new(ctx, "processStop", 1, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let state = child.data().state.borrow();
            if state.status.borrow().is_some() {
                kill_rest_of_group(state.pid);
            } else {
                state.stop.cancel();
            }
            Ok(ctx.undefined())
        })?,
    )
}

/// The record of the failed start of `program`, as `Deno.Command` gives it.
fn deno_failure(program: &Program, error: &std::io::Error) -> OsError {
    let missing_cwd = program.cwd.as_ref().filter(|cwd| !std::path::Path::new(cwd).is_dir());
    let error = match (error.kind(), missing_cwd) {
        (std::io::ErrorKind::NotFound, Some(cwd)) => {
            std::io::Error::new(std::io::ErrorKind::NotFound, format!("No such cwd '{cwd}'"))
        }
        (std::io::ErrorKind::NotFound, None) => std::io::Error::from(std::io::ErrorKind::NotFound),
        _ => std::io::Error::new(error.kind(), error.to_string()),
    };
    let mut failure = OsError::new(&error);
    failure.message = format!("Failed to spawn '{}': {}", program.command, failure.message);
    failure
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

/// The stream of each number of `stdio`, as `child_process` of Node gives them: -1 for a pipe, -2 for the null device,
/// and a descriptor of kvik to share, such as 1 for `inherit` of stdout.
fn stdio_of(numbers: &[i32]) -> [Io; 3] {
    let io = |index: usize| match numbers.get(index).copied() {
        Some(-1) => Io::Pipe,
        Some(fd) if fd >= 0 => Io::Fd(fd),
        _ => Io::Ignore,
    };
    [io(0), io(1), io(2)]
}

/// The program of the arguments of `childSpawn` and `childSpawnSync`: the command, its arguments, `argv0`, the folder,
/// the whole environment as name and value pairs, `stdio`, `detached`, `uid`, and `gid`.
fn node_program(args: &kvik_core::engine::Args<'_, '_>) -> Result<Program, kvik_core::engine::Thrown> {
    let env = args.get::<Vec<String>>(4)?;
    Ok(Program {
        command: args.get(0)?,
        args: args.get(1)?,
        argv0: args.get(2)?,
        cwd: args.get(3)?,
        env: env
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[name, value]| (name.clone(), value.clone()))
            .collect(),
        clear_env: true,
        stdio: stdio_of(&args.get::<Vec<i32>>(5)?),
        detached: args.get(6)?,
        uid: args.get(7)?,
        gid: args.get(8)?,
    })
}

/// The code and the number of the error of a start that failed, from which JavaScript makes the error of Node.
fn start_failure<'js>(
    ctx: Ctx<'js>,
    error: &std::io::Error,
) -> Result<kvik_core::engine::Value<'js>, kvik_core::engine::Thrown> {
    let failure = kvik_core::os::SystemError::new(error, "spawn");
    let record = Object::new(ctx)?;
    record.set("code", failure.code)?;
    record.set("errno", failure.errno)?;
    Ok(record.into_value())
}

/// Add the natives of `node:child_process`: `childSpawn`, `childWrite`, `childEnd`, `childRef`, and `childSpawnSync`.
/// `processStatus`, `processRead`, and `processClose` serve its children too.
fn add_child<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "childSpawn",
        Function::new(ctx, "childSpawn", 9, |ctx, args| {
            let spawned = match spawn_program(&node_program(args)?) {
                Ok(spawned) => spawned,
                Err(error) => return start_failure(ctx, &error),
            };
            let pid = spawned.pid.as_raw_nonzero().get();
            let answer = Object::new(ctx)?;
            answer.set("child", Instance::new(ctx, Child::new(spawned))?)?;
            answer.set("pid", pid)?;
            Ok(answer.into_value())
        })?,
    )?;
    object.set(
        "childWrite",
        Function::new(ctx, "childWrite", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let bytes = args.get::<Uint8Array<'_>>(1)?.to_vec()?;
            let state = Rc::clone(&child.data().state);
            let pipe = state.borrow_mut().stdin.take();
            let held = Rc::clone(&state);
            let state = state.borrow();
            state.writes.result(ctx, async move {
                let Some(mut pipe) = pipe else {
                    return Err(kvik_core::os::SystemError::from_errno(rustix::io::Errno::PIPE, "write"));
                };
                let written = tokio::io::AsyncWriteExt::write_all(&mut pipe, &bytes).await;
                let mut state = held.borrow_mut();
                if !state.stdin_ended {
                    state.stdin = Some(pipe);
                }
                written.map_err(|error| kvik_core::os::SystemError::new(&error, "write"))
            })
        })?,
    )?;
    object.set(
        "childEnd",
        Function::new(ctx, "childEnd", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            let mut state = child.data().state.borrow_mut();
            state.stdin_ended = true;
            state.stdin = None;
            if args.get::<bool>(1)? {
                state.writes.close();
            }
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "childRef",
        Function::new(ctx, "childRef", 2, |ctx, args| {
            let child = args.get::<Instance<'_, Child>>(0)?;
            if let Some(id) = child.data().state.borrow().exit {
                ctx.reference_completion(id, args.get(1)?);
            }
            Ok(ctx.undefined())
        })?,
    )?;
    add_spawn_sync(ctx, object)
}

/// Add `childSpawnSync`: the arguments of `childSpawn`, then the input, the timeout in milliseconds or 0, the number of
/// the kill signal, and the most bytes of the outputs together, 0 for no limit.
fn add_spawn_sync<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "childSpawnSync",
        Function::new(ctx, "childSpawnSync", 13, |ctx, args| {
            let program = node_program(args)?;
            let input = args
                .get::<Option<Uint8Array<'_>>>(9)?
                .map(|bytes| bytes.to_vec())
                .transpose()?;
            let timeout = args.get::<f64>(10)?;
            let kill_signal = rustix::process::Signal::from_named_raw(args.get(11)?)
                .ok_or_else(|| ctx.throw_type_error("the kill signal is no signal"))?;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "`as` saturates: Infinity, which Node allows, is the most bytes, and validation keeps it positive"
            )]
            let max_buffer = args.get::<f64>(12)? as usize;
            let limits = crate::programs::Limits {
                input,
                timeout: (timeout > 0.0).then(|| std::time::Duration::from_secs_f64(timeout / 1000.0)),
                kill_signal,
                max_buffer,
            };
            let finished = match crate::programs::run_program(&program, limits) {
                Ok(finished) => finished,
                Err(error) => return start_failure(ctx, &error),
            };
            let answer = Object::new(ctx)?;
            answer.set("pid", finished.pid)?;
            answer.set("code", finished.status.code)?;
            answer.set("signal", finished.status.signal)?;
            answer.set("stdout", finished.stdout)?;
            answer.set("stderr", finished.stderr)?;
            if let Some(error) = &finished.error {
                answer.set("error", start_failure(ctx, error)?)?;
            }
            Ok(answer.into_value())
        })?,
    )
}
