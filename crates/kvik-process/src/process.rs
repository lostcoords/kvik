//! The natives of the children of `node:child_process` and of the exit of the process, in
//! `kvik:internal/process/native`:
//! - `childSpawn` and `childSpawnSync` start a program; `childStatus` gives its status at its exit.
//! - `childRead` reads one chunk of stdout or stderr, and gives `undefined` at the end; `childClose` closes a pipe.
//! - `childWrite` and `childEnd` write and close stdin; `childRef` makes the wait keep the loop alive or not.
//! - `processExit` ends the process, and `processSetExitCode` sets the code of the normal end.

use std::cell::RefCell;
use std::rc::Rc;

use kvik_core::engine::{Class, CompletionId, Ctx, Function, Instance, IntoJs, Object, Uint8Array};
use kvik_core::native::{Operations, spawn_promise_with_id, state};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::ChildStdin;
use tokio::sync::watch;

use crate::Host;
use crate::programs::{Io, Program, SpawnedStatus, spawn_program};

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// A spawned program. The wait of `childStatus` keeps the event loop alive until it ends.
pub(crate) struct Child {
    state: Rc<RefCell<ChildState>>,
}

impl Class for Child {
    const NAME: &'static str = "ProcessChild";
}

/// The mutable state shared with pending status and pipe operations.
struct ChildState {
    /// The pipe of stdin: `None` without one, after its end, or while a write has it.
    stdin: Option<ChildStdin>,
    /// Whether the end came while a write had the pipe: the write drops it then.
    stdin_ended: bool,
    /// The write in flight, which a destroy aborts, and with it the pipe.
    writes: Operations,
    /// stdout, then stderr.
    pipes: [Pipe; 2],
    status: watch::Receiver<SpawnedStatus>,
    /// The completion of the wait of `childStatus`, which `childRef` references and unreferences.
    exit: Option<CompletionId>,
}

impl Child {
    fn new(spawned: crate::programs::Spawned) -> Self {
        Self {
            state: Rc::new(RefCell::new(ChildState {
                stdin: spawned.stdin,
                stdin_ended: false,
                writes: Operations::default(),
                pipes: [Pipe::of(spawned.stdout), Pipe::of(spawned.stderr)],
                status: spawned.status,
                exit: None,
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

/// Add `processExit` and `processSetExitCode` to `object`, the export object of the native module.
pub(crate) fn add_own<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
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

/// Add the natives of the children to `object`.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "childStatus",
        Function::new(ctx, "childStatus", 1, |ctx, args| {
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
    add_pipes(ctx, object)?;
    add_child(ctx, object)
}

/// Add `childRead` and `childClose`.
fn add_pipes<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "childRead",
        Function::new(ctx, "childRead", 2, |ctx, args| {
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
        "childClose",
        Function::new(ctx, "childClose", 2, |ctx, args| {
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
/// `childStatus`, `childRead`, and `childClose` serve its children too.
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
