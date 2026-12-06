//! The natives of `kvik:internal/net/native`, the native module of `kvik:net`: connections to Unix sockets on tokio.
//! - `netConnect` connects to a path. `netRead` reads one chunk, and gives `undefined` at the end.
//! - `netWrite` writes each byte. `netClose` shuts down both directions of the socket.
//! - `netListen` binds a path. `netAccept` gives the next connection. `netUnlisten` closes and removes the socket file.
//! - A failure rejects with an [`OsError`]. A close rejects each pending read and write with `Interrupted`.

use std::cell::RefCell;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;

use kvik_core::engine::{Class, Ctx, Function, Instance, IntoJs, Object, Uint8Array};
use kvik_core::native::{reject, spawn_result};
use kvik_core::os::OsError;
use rustix::io::Errno;
use rustix::net::{Shutdown, shutdown};
use tokio::net::{UnixListener, UnixStream};
use tokio_util::sync::CancellationToken;

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// A connection with one socket shared by its reads and writes.
pub(crate) struct Connection {
    /// The socket stays open until the last operation drops its share.
    stream: Rc<UnixStream>,
    /// A close cancels it, so each pending read and write ends.
    stop: CancellationToken,
}

impl<'js> IntoJs<'js> for Connection {
    fn into_js(self, ctx: Ctx<'js>) -> kvik_core::engine::Result<kvik_core::engine::Value<'js>> {
        Instance::new(ctx, self).map(Instance::into_value)
    }
}

impl Class for Connection {
    const NAME: &'static str = "NetConnection";
}

impl Connection {
    /// Make a connection for `stream`.
    fn of(stream: UnixStream) -> Self {
        Self {
            stream: Rc::new(stream),
            stop: CancellationToken::new(),
        }
    }
}

/// A listener with the socket file that it created. `netUnlisten` or a free by QuickJS closes it and removes the file.
pub(crate) struct Listener {
    /// An accept shares the listener across its wait.
    socket: Rc<RefCell<Option<Rc<UnixListener>>>>,
    /// A close cancels it, so each pending accept ends and drops its share of the listener.
    stop: CancellationToken,
    /// The socket file. The close of the listener removes it.
    path: PathBuf,
    /// Keep the runtime alive while this listener exists.
    _hold: kvik_core::engine::Hold,
}

impl Class for Listener {
    const NAME: &'static str = "NetListener";
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.cancel();
        if self.socket.borrow_mut().take().is_some() {
            _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Add the functions of the connections and of the listeners to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    add_connections(ctx, object)?;
    add_listeners(ctx, object)
}

/// Add `netConnect`, `netRead`, `netWrite`, and `netClose`.
fn add_connections<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "netConnect",
        Function::new(ctx, "netConnect", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            spawn_result(ctx, async move {
                UnixStream::connect(path)
                    .await
                    .map(Connection::of)
                    .map_err(|error| OsError::new(&error))
            })
        })?,
    )?;
    object.set(
        "netRead",
        Function::new(ctx, "netRead", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let stream = Rc::clone(&connection.data().stream);
            let stop = connection.data().stop.clone();
            spawn_result(ctx, async move {
                let mut buffer = vec![0; CHUNK];
                let read = match tokio::select! {
                    read = async {
                        loop {
                            stream.readable().await?;
                            match stream.try_read(&mut buffer) {
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                                read => break read,
                            }
                        }
                    } => read,
                    () = stop.cancelled() => Err(cancelled()),
                } {
                    Err(_) if stop.is_cancelled() => Err(cancelled()),
                    read => read,
                }
                .map_err(|error| OsError::new(&error))?;
                Ok::<Option<Vec<u8>>, OsError>(match read {
                    0 => None,
                    count => Some(buffer[..count].to_vec()),
                })
            })
        })?,
    )?;
    object.set(
        "netWrite",
        Function::new(ctx, "netWrite", 2, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let bytes = args.get::<Uint8Array<'_>>(1)?.to_vec()?;
            let stream = Rc::clone(&connection.data().stream);
            let stop = connection.data().stop.clone();
            spawn_result(ctx, async move {
                let written = match tokio::select! {
                    written = async {
                        let mut written = 0;
                        while written < bytes.len() {
                            stream.writable().await?;
                            match stream.try_write(&bytes[written..]) {
                                Ok(0) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                                Ok(count) => written += count,
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                                Err(error) => return Err(error),
                            }
                        }
                        Ok(written)
                    } => written,
                    () = stop.cancelled() => Err(cancelled()),
                } {
                    Err(_) if stop.is_cancelled() => Err(cancelled()),
                    written => written,
                }
                .map_err(|error| OsError::new(&error))?;
                Ok::<usize, OsError>(written)
            })
        })?,
    )?;
    object.set(
        "netClose",
        Function::new(ctx, "netClose", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            connection.data().stop.cancel();
            match shutdown(&connection.data().stream, Shutdown::Both) {
                Ok(()) | Err(Errno::NOTCONN) => {}
                Err(error) => return Err(failure(ctx, &error.into())),
            }
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// Add `netListen`, `netAccept`, and `netUnlisten`.
fn add_listeners<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "netListen",
        Function::new(ctx, "netListen", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            let listener = UnixListener::bind(&path).map_err(|error| failure(ctx, &error))?;
            Instance::new(
                ctx,
                Listener {
                    socket: Rc::new(RefCell::new(Some(Rc::new(listener)))),
                    stop: CancellationToken::new(),
                    path: path.into(),
                    _hold: ctx.hold(),
                },
            )
            .and_then(|value| value.into_js(ctx))
        })?,
    )?;
    object.set(
        "netAccept",
        Function::new(ctx, "netAccept", 1, |ctx, args| {
            let listener = args.get::<Instance<'_, Listener>>(0)?;
            let state = listener.data();
            let socket = state.socket.borrow().clone();
            let stop = state.stop.clone();
            let Some(socket) = socket else {
                return Err(ctx.throw_error("listener is closed"));
            };
            spawn_result(ctx, async move {
                let accepted = tokio::select! {
                    accepted = socket.accept() => accepted,
                    () = stop.cancelled() => Err(cancelled()),
                }
                .map_err(|error| OsError::new(&error))?;
                Ok::<Connection, OsError>(Connection::of(accepted.0))
            })
        })?,
    )?;
    object.set(
        "netUnlisten",
        Function::new(ctx, "netUnlisten", 1, |ctx, args| {
            let listener = args.get::<Instance<'_, Listener>>(0)?;
            let state = listener.data();
            if state.socket.borrow_mut().take().is_none() {
                return Ok(ctx.undefined());
            }
            state.stop.cancel();
            match std::fs::remove_file(&state.path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failure(ctx, &error)),
                _ => Ok(ctx.undefined()),
            }
        })?,
    )?;
    Ok(())
}

/// Make the interruption returned when a pending socket operation is closed.
fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "operation canceled")
}

/// Throw the record of `error`, as Deno gives it: a network error names no operation.
fn failure(ctx: Ctx<'_>, error: &io::Error) -> kvik_core::engine::Thrown {
    reject(ctx, OsError::new(error))
}
