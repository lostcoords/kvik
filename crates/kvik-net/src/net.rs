//! The natives of `kvik:internal/net/native`, the native module of `kvik:net`: connections to Unix sockets on tokio.
//! - `netConnect` connects to a path. `netRead` reads one chunk, and gives `undefined` at the end.
//! - `netWrite` writes each byte. `netClose` shuts down both directions of the socket.
//! - `netListen` binds a path. `netAccept` gives the next connection. `netUnlisten` closes and removes the socket file.
//! - A failure rejects with an [`OsError`]. A close rejects each pending read and write with `Interrupted`, and each
//!   pending accept with `BadResource`, as Deno does.

use std::future::poll_fn;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::task::{Poll, ready};

use rquickjs::class::Trace;
use rquickjs::{Class, Ctx, Function, JsLifetime, Object, Promise, TypedArray};
use rustix::io::Errno;
use rustix::net::{Shutdown, shutdown};
use tokio::net::{UnixListener, UnixStream};
use tokio_util::sync::CancellationToken;

use kvik_core::native::reject;
use kvik_core::os::OsError;

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// A connection with one socket shared by its reads and writes.
#[derive(Trace, JsLifetime)]
#[rquickjs::class(rename = "NetConnection")]
pub(crate) struct Connection {
    /// `None` after a close. Operations borrow the socket only during a poll.
    #[qjs(skip_trace)]
    stream: Option<UnixStream>,
    /// A close cancels it, so each pending read and write ends.
    #[qjs(skip_trace)]
    stop: CancellationToken,
}

impl Connection {
    fn of(stream: UnixStream) -> Self {
        Self {
            stream: Some(stream),
            stop: CancellationToken::new(),
        }
    }
}

/// A listener with the socket file that it created. `netUnlisten` or a free by QuickJS closes it and removes the file.
#[derive(Trace, JsLifetime)]
#[rquickjs::class(rename = "NetListener")]
pub(crate) struct Listener {
    /// An accept shares the listener across its wait.
    #[qjs(skip_trace)]
    socket: Option<Rc<UnixListener>>,
    /// A close cancels it, so each pending accept ends and drops its share of the listener.
    #[qjs(skip_trace)]
    stop: CancellationToken,
    /// The socket file. The close of the listener removes it.
    #[qjs(skip_trace)]
    path: PathBuf,
}

impl Drop for Listener {
    fn drop(&mut self) {
        if self.socket.is_some() {
            // The runtime shuts down or no script holds the listener, so no caller can get the failure.
            _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Add the functions of the connections and of the listeners to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    add_connections(ctx, object)?;
    add_listeners(ctx, object)
}

/// Add `netConnect`, `netRead`, `netWrite`, and `netClose`.
fn add_connections<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    object.set(
        "netConnect",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, path: String| {
            Promise::wrap_future(&ctx.clone(), async move {
                let stream = UnixStream::connect(&path)
                    .await
                    .map_err(|error| failure(&ctx, &error))?;
                Class::instance(ctx.clone(), Connection::of(stream))
            })
        })?,
    )?;
    object.set(
        "netRead",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, connection: Class<'js, Connection>| {
            let stop = connection.borrow().stop.clone();
            Promise::wrap_future(&ctx.clone(), async move {
                let mut buffer = vec![0; CHUNK];
                let read = tokio::select! {
                    read = poll_fn(|task| {
                        let state = connection.borrow();
                        let Some(stream) = &state.stream else {
                            return Poll::Ready(Err(interrupted(&ctx)));
                        };
                        loop {
                            ready!(stream.poll_read_ready(task)).map_err(|error| failure(&ctx, &error))?;
                            match stream.try_read(&mut buffer) {
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {},
                                read => return Poll::Ready(read.map_err(|error| failure(&ctx, &error))),
                            }
                        }
                    }) => read,
                    () = stop.cancelled() => return Err(interrupted(&ctx)),
                };
                match read? {
                    0 => Ok(None),
                    count => Ok(Some(TypedArray::<u8>::new(ctx.clone(), &buffer[..count])?)),
                }
            })
        })?,
    )?;
    object.set(
        "netWrite",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, connection: Class<'js, Connection>, bytes: TypedArray<'js, u8>| {
                let bytes = kvik_core::bytes::copy(&bytes)?;
                let stop = connection.borrow().stop.clone();
                Promise::wrap_future(&ctx.clone(), async move {
                    let mut written = 0;
                    tokio::select! {
                        written = poll_fn(|task| {
                            let state = connection.borrow();
                            let Some(stream) = &state.stream else {
                                return Poll::Ready(Err(interrupted(&ctx)));
                            };
                            while written < bytes.len() {
                                ready!(stream.poll_write_ready(task))
                                    .map_err(|error| failure(&ctx, &error))?;
                                match stream.try_write(&bytes[written..]) {
                                    Ok(0) => return Poll::Ready(Err(failure(&ctx, &io::ErrorKind::WriteZero.into()))),
                                    Ok(count) => written += count,
                                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {},
                                    Err(error) => return Poll::Ready(Err(failure(&ctx, &error))),
                                }
                            }
                            Poll::Ready(Ok(()))
                        }) => written,
                        () = stop.cancelled() => Err(interrupted(&ctx)),
                    }
                })
            },
        )?,
    )?;
    object.set(
        "netClose",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, connection: Class<'js, Connection>| {
            let mut state = connection.borrow_mut();
            let Some(stream) = &state.stream else {
                return Ok(());
            };
            state.stop.cancel();
            match shutdown(stream, Shutdown::Both) {
                Ok(()) | Err(Errno::NOTCONN) => {}
                Err(error) => return Err(failure(&ctx, &error.into())),
            }
            // On macOS, shutdown alone still lets the peer write until the socket drops.
            drop(state.stream.take());
            Ok(())
        })?,
    )?;
    Ok(())
}

/// Add `netListen`, `netAccept`, `netUnlisten`, and `testSocketPath`.
fn add_listeners<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<()> {
    object.set(
        "netListen",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, path: String| {
            let listener = UnixListener::bind(&path).map_err(|error| failure(&ctx, &error))?;
            Class::instance(
                ctx,
                Listener {
                    socket: Some(Rc::new(listener)),
                    stop: CancellationToken::new(),
                    path: path.into(),
                },
            )
        })?,
    )?;
    object.set(
        "netAccept",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, listener: Class<'js, Listener>| {
            Promise::wrap_future(&ctx.clone(), async move {
                let (shared, stop) = {
                    let state = listener.borrow();
                    (state.socket.clone(), state.stop.clone())
                };
                let Some(shared) = shared else {
                    return Err(listener_closed(&ctx));
                };
                let accepted = tokio::select! {
                    accepted = shared.accept() => accepted,
                    () = stop.cancelled() => return Err(listener_closed(&ctx)),
                };
                let (stream, _address) = accepted.map_err(|error| failure(&ctx, &error))?;
                Class::instance(ctx.clone(), Connection::of(stream))
            })
        })?,
    )?;
    object.set(
        "netUnlisten",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, listener: Class<'js, Listener>| {
            let mut state = listener.borrow_mut();
            if state.socket.take().is_none() {
                return Ok(());
            }
            state.stop.cancel();
            match std::fs::remove_file(&state.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failure(&ctx, &error)),
                _ => Ok(()),
            }
        })?,
    )?;
    Ok(())
}

/// Throw the record of `error`, as Deno gives it: a network error names no operation.
fn failure(ctx: &Ctx<'_>, error: &io::Error) -> rquickjs::Error {
    reject(ctx, OsError::new(error))
}

/// Throw the error of a read or a write that a close stopped, as Deno gives it.
fn interrupted(ctx: &Ctx<'_>) -> rquickjs::Error {
    failure(ctx, &io::Error::new(io::ErrorKind::Interrupted, "operation canceled"))
}

/// Throw the error of an accept on a closed listener, as Deno gives it.
fn listener_closed(ctx: &Ctx<'_>) -> rquickjs::Error {
    reject(
        ctx,
        OsError {
            name: "BadResource",
            code: None,
            message: "Listener has been closed".to_owned(),
        },
    )
}
