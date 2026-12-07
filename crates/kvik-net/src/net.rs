//! The natives of `kvik:internal/net/native`, the native module of `node:net`: TCP and Unix sockets on tokio.
//! - `netConnect` connects to a path, and `netConnectTcp` to the first address of a host that answers. `netRead`
//!   reads one chunk, and gives `undefined` at the end. `netWrite` writes each byte. `netShutdown` ends the writes, and
//!   `netClose` shuts down both directions.
//! - `netListen` binds a path, and `netListenTcp` a host and a port. `netAccept` gives the next connection.
//!   `netUnlisten` closes, and removes the socket file of a path.
//! - A failure rejects with the `Error` of Node: `code`, `errno`, `syscall`, and the address. A close rejects each
//!   pending read and write with `Interrupted`.

use std::cell::RefCell;
use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kvik_core::engine::{Class, Ctx, Function, Hold, Instance, IntoJs, Object, Thrown, Uint8Array, Value};
use kvik_core::native::{Operations, reject, spawn_result};
use kvik_core::os::SystemError;
use rustix::io::Errno;
use rustix::net::{Shutdown, shutdown, sockopt};
use tokio::io::Interest;
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};

/// The most bytes of one read.
const CHUNK: usize = 64 * 1024;

/// The socket of a connection.
enum Socket {
    Unix(UnixStream),
    Tcp(TcpStream),
}

impl Socket {
    /// Run `io` when the socket is ready for `interest`, again after each `WouldBlock`.
    async fn ready<R>(&self, interest: Interest, io: impl FnMut() -> io::Result<R>) -> io::Result<R> {
        match self {
            Self::Unix(stream) => stream.async_io(interest, io).await,
            Self::Tcp(stream) => stream.async_io(interest, io).await,
        }
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Unix(stream) => stream.as_fd(),
            Self::Tcp(stream) => stream.as_fd(),
        }
    }
}

/// A connection with one socket shared by its reads and writes.
pub(crate) struct Connection {
    /// The socket stays open until the last operation drops its share.
    socket: Rc<Socket>,
    /// The reads and writes in flight. A close aborts them.
    operations: Operations,
}

impl Class for Connection {
    const NAME: &'static str = "NetConnection";
}

impl<'js> IntoJs<'js> for Socket {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let connection = Connection {
            socket: Rc::new(self),
            operations: Operations::default(),
        };
        Instance::new(ctx, connection).map(Instance::into_value)
    }
}

/// The socket of a listener.
enum Listening {
    /// A Unix socket, and its file, which the close removes.
    Unix(Rc<UnixListener>, PathBuf),
    Tcp(Rc<TcpListener>),
}

/// A listener. `netUnlisten` or a free by QuickJS closes it, and removes the file of a Unix socket.
pub(crate) struct Listener {
    /// The open socket, and the hold that keeps the loop alive while it is open.
    socket: RefCell<Option<(Listening, Hold)>>,
    /// The accepts in flight. A close aborts them, so each one drops its share of the listener.
    operations: Operations,
}

impl Class for Listener {
    const NAME: &'static str = "NetListener";
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some((Listening::Unix(_, path), _hold)) = self.socket.borrow_mut().take() {
            _ = std::fs::remove_file(path);
        }
    }
}

/// The address of a failure, as the `Error` of Node names it.
enum Address {
    None,
    /// A Unix socket.
    Path(String),
    /// An IP address and a port.
    Ip(String, u16),
    /// A host name that has no address.
    Host(String),
}

/// A failure of a socket: the `Error` of Node, with the message, the order of keys, and the address of Node, such as
/// `connect ECONNREFUSED 127.0.0.1:1` or `listen EADDRINUSE: address already in use :::80`.
struct NetError {
    code: &'static str,
    errno: i32,
    description: &'static str,
    syscall: &'static str,
    address: Address,
}

impl NetError {
    fn new(error: &io::Error, syscall: &'static str, address: Address) -> Self {
        let system = SystemError::new(error, syscall);
        Self {
            code: system.code,
            errno: system.errno,
            description: system.description,
            syscall,
            address,
        }
    }
}

impl<'js> IntoJs<'js> for NetError {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let system = &self;
        let shown = match &self.address {
            Address::None => String::new(),
            Address::Path(path) | Address::Host(path) => format!(" {path}"),
            Address::Ip(address, port) => format!(" {address}:{port}"),
        };
        let listen = system.syscall == "listen";
        let message = if listen {
            format!("listen {}: {}{shown}", system.code, system.description)
        } else {
            format!("{} {}{shown}", system.syscall, system.code)
        };
        let error = ctx.new_error(&message)?;
        if listen {
            error.set("code", system.code)?;
            error.set("errno", system.errno)?;
        } else {
            error.set("errno", system.errno)?;
            error.set("code", system.code)?;
        }
        error.set("syscall", system.syscall)?;
        match self.address {
            Address::None => {}
            Address::Path(path) => {
                error.set("address", path)?;
                if listen {
                    error.set("port", -1)?;
                }
            }
            Address::Ip(address, port) => {
                error.set("address", address)?;
                error.set("port", i32::from(port))?;
            }
            Address::Host(host) => error.set("hostname", host)?,
        }
        Ok(error.into_value())
    }
}

/// The failure of a host name that has no address: `ENOTFOUND` of `getaddrinfo`, as libuv names it.
fn not_found(host: String) -> NetError {
    NetError {
        code: "ENOTFOUND",
        errno: -3008,
        description: "unknown node or service",
        syscall: "getaddrinfo",
        address: Address::Host(host),
    }
}

/// Add the functions of the connections and of the listeners to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    add_connections(ctx, object)?;
    add_options(ctx, object)?;
    add_listeners(ctx, object)
}

/// Add `netConnect`, `netConnectTcp`, `netRead`, and `netWrite`.
fn add_connections<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "netConnect",
        Function::new(ctx, "netConnect", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            spawn_result(ctx, async move {
                match UnixStream::connect(&path).await {
                    Ok(stream) => Ok(Socket::Unix(stream)),
                    Err(error) => Err(NetError::new(&error, "connect", Address::Path(path))),
                }
            })
        })?,
    )?;
    object.set(
        "netConnectTcp",
        Function::new(ctx, "netConnectTcp", 2, |ctx, args| {
            let host = args.get::<String>(0)?;
            let port = port(ctx, args.get::<u32>(1)?)?;
            spawn_result(ctx, async move {
                let found = tokio::net::lookup_host((host.as_str(), port))
                    .await
                    .map(Iterator::collect::<Vec<SocketAddr>>);
                let Ok(addresses) = found else {
                    return Err(not_found(host));
                };
                let mut failure = None;
                for address in &addresses {
                    match TcpStream::connect(address).await {
                        Ok(stream) => return Ok(Socket::Tcp(stream)),
                        Err(error) => failure = Some((error, *address)),
                    }
                }
                Err(failure.map_or_else(
                    || not_found(host),
                    |(error, address)| {
                        NetError::new(&error, "connect", Address::Ip(address.ip().to_string(), address.port()))
                    },
                ))
            })
        })?,
    )?;
    object.set(
        "netRead",
        Function::new(ctx, "netRead", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let socket = Rc::clone(&connection.data().socket);
            connection.data().operations.result(ctx, async move {
                let mut buffer = vec![0; CHUNK];
                let read = socket
                    .ready(Interest::READABLE, || Ok(rustix::io::read(&*socket, &mut buffer)?))
                    .await
                    .map_err(|error| NetError::new(&error, "read", Address::None))?;
                buffer.truncate(read);
                Ok::<Option<Vec<u8>>, NetError>((read > 0).then_some(buffer))
            })
        })?,
    )?;
    object.set(
        "netWrite",
        Function::new(ctx, "netWrite", 2, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let bytes = args.get::<Uint8Array<'_>>(1)?.to_vec()?;
            let socket = Rc::clone(&connection.data().socket);
            connection.data().operations.result(ctx, async move {
                let mut written = 0;
                while written < bytes.len() {
                    let write = || match rustix::io::write(&*socket, &bytes[written..])? {
                        0 => Err(io::Error::from(io::ErrorKind::WriteZero)),
                        count => Ok(count),
                    };
                    written += socket
                        .ready(Interest::WRITABLE, write)
                        .await
                        .map_err(|error| NetError::new(&error, "write", Address::None))?;
                }
                Ok::<(), NetError>(())
            })
        })?,
    )?;
    Ok(())
}

/// `value` as a port, which the module checked: a number above 65535 throws a `RangeError`.
fn port(ctx: Ctx<'_>, value: u32) -> Result<u16, Thrown> {
    u16::try_from(value).map_err(|_| ctx.throw_range_error("port out of range"))
}

/// Shut down `how` of `socket`. A socket that is no longer connected is no failure.
fn shut<'js>(ctx: Ctx<'js>, socket: &Socket, how: Shutdown) -> Result<Value<'js>, Thrown> {
    match shutdown(socket, how) {
        Ok(()) | Err(Errno::NOTCONN) => Ok(ctx.undefined()),
        Err(error) => Err(reject(ctx, NetError::new(&error.into(), "shutdown", Address::None))),
    }
}

/// Set `<side>Address`, `<side>Port`, and `<side>Family` of `record`, as a socket of Node names them.
fn set_address(record: &Object<'_>, side: &str, address: SocketAddr) -> Result<(), Thrown> {
    record.set(&format!("{side}Address"), address.ip().to_string())?;
    record.set(&format!("{side}Port"), i32::from(address.port()))?;
    record.set(
        &format!("{side}Family"),
        if address.is_ipv4() { "IPv4" } else { "IPv6" },
    )
}

/// Add `netShutdown`, `netClose`, `netAddress`, and the options of a TCP connection, `netSetNoDelay` and
/// `netSetKeepAlive`, which do nothing on a Unix socket.
fn add_options<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "netShutdown",
        Function::new(ctx, "netShutdown", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            shut(ctx, &connection.data().socket, Shutdown::Write)
        })?,
    )?;
    object.set(
        "netClose",
        Function::new(ctx, "netClose", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            connection.data().operations.close();
            shut(ctx, &connection.data().socket, Shutdown::Both)
        })?,
    )?;
    object.set(
        "netAddress",
        Function::new(ctx, "netAddress", 1, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let Socket::Tcp(stream) = &*connection.data().socket else {
                return Ok(ctx.undefined());
            };
            let record = Object::new(ctx)?;
            if let Ok(local) = stream.local_addr() {
                set_address(&record, "local", local)?;
            }
            if let Ok(remote) = stream.peer_addr() {
                set_address(&record, "remote", remote)?;
            }
            Ok(record.into_value())
        })?,
    )?;
    object.set(
        "netSetNoDelay",
        Function::new(ctx, "netSetNoDelay", 2, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let enable = args.get::<bool>(1)?;
            if let Socket::Tcp(stream) = &*connection.data().socket {
                _ = stream.set_nodelay(enable);
            }
            Ok(ctx.undefined())
        })?,
    )?;
    object.set(
        "netSetKeepAlive",
        Function::new(ctx, "netSetKeepAlive", 3, |ctx, args| {
            let connection = args.get::<Instance<'_, Connection>>(0)?;
            let enable = args.get::<bool>(1)?;
            let delay = args.get::<f64>(2)?;
            if let Socket::Tcp(stream) = &*connection.data().socket {
                _ = sockopt::set_socket_keepalive(stream, enable);
                if enable && delay >= 1.0 {
                    _ = sockopt::set_tcp_keepidle(stream, Duration::from_secs_f64(delay));
                }
            }
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// Add `netListen`, `netListenTcp`, `netListenerAddress`, `netAccept`, and `netUnlisten`.
fn add_listeners<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "netListen",
        Function::new(ctx, "netListen", 1, |ctx, args| {
            let path = args.get::<String>(0)?;
            let listener = UnixListener::bind(&path)
                .map_err(|error| reject(ctx, NetError::new(&error, "listen", Address::Path(path.clone()))))?;
            listener_value(ctx, Listening::Unix(Rc::new(listener), path.into()))
        })?,
    )?;
    object.set(
        "netListenTcp",
        Function::new(ctx, "netListenTcp", 2, |ctx, args| {
            let host = args.get::<Option<String>>(0)?;
            let port = port(ctx, args.get::<u32>(1)?)?;
            let listener = bind(host.as_deref(), port).map_err(|failure| reject(ctx, failure))?;
            listener_value(ctx, Listening::Tcp(Rc::new(listener)))
        })?,
    )?;
    object.set(
        "netListenerAddress",
        Function::new(ctx, "netListenerAddress", 1, |ctx, args| {
            let listener = args.get::<Instance<'_, Listener>>(0)?;
            let socket = listener.data().socket.borrow();
            match socket.as_ref() {
                None => Ok(ctx.null()),
                Some((Listening::Unix(_, path), _)) => path.to_string_lossy().into_owned().into_js(ctx),
                Some((Listening::Tcp(listener), _)) => {
                    let Ok(address) = listener.local_addr() else {
                        return Ok(ctx.null());
                    };
                    let record = Object::new(ctx)?;
                    record.set("address", address.ip().to_string())?;
                    record.set("family", if address.is_ipv4() { "IPv4" } else { "IPv6" })?;
                    record.set("port", i32::from(address.port()))?;
                    Ok(record.into_value())
                }
            }
        })?,
    )?;
    object.set(
        "netAccept",
        Function::new(ctx, "netAccept", 1, |ctx, args| {
            let listener = args.get::<Instance<'_, Listener>>(0)?;
            let state = listener.data();
            let socket = match state.socket.borrow().as_ref() {
                Some((Listening::Unix(socket, _), _)) => Ok(Rc::clone(socket)),
                Some((Listening::Tcp(socket), _)) => Err(Rc::clone(socket)),
                None => return Err(ctx.throw_error("listener is closed")),
            };
            state.operations.result(ctx, async move {
                let accepted = match socket {
                    Ok(socket) => socket.accept().await.map(|(stream, _)| Socket::Unix(stream)),
                    Err(socket) => socket.accept().await.map(|(stream, _)| Socket::Tcp(stream)),
                };
                accepted.map_err(|error| NetError::new(&error, "accept", Address::None))
            })
        })?,
    )?;
    object.set(
        "netUnlisten",
        Function::new(ctx, "netUnlisten", 1, |ctx, args| {
            let listener = args.get::<Instance<'_, Listener>>(0)?;
            let state = listener.data();
            let Some((socket, _hold)) = state.socket.borrow_mut().take() else {
                return Ok(ctx.undefined());
            };
            state.operations.close();
            if let Listening::Unix(_, path) = socket {
                _ = std::fs::remove_file(path);
            }
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// A listener with the open `socket`, which keeps the loop alive.
fn listener_value(ctx: Ctx<'_>, socket: Listening) -> Result<Value<'_>, Thrown> {
    Instance::new(
        ctx,
        Listener {
            socket: RefCell::new(Some((socket, ctx.hold()))),
            operations: Operations::default(),
        },
    )
    .map(Instance::into_value)
}

/// Bind `port` on `host`, or on `::` and else `0.0.0.0` without a host, as Node does.
fn bind(host: Option<&str>, port: u16) -> Result<TcpListener, NetError> {
    let addresses: Vec<SocketAddr> = match host {
        None => vec![SocketAddr::from(([0u16; 8], port)), SocketAddr::from(([0u8; 4], port))],
        Some(host) => match (host, port).to_socket_addrs() {
            Ok(addresses) => addresses.collect(),
            Err(_) => return Err(not_found(host.to_owned())),
        },
    };
    let mut failure = None;
    for address in addresses {
        let bound = std::net::TcpListener::bind(address)
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .and_then(TcpListener::from_std);
        match bound {
            Ok(listener) => return Ok(listener),
            Err(error) => {
                let unavailable = matches!(
                    error.kind(),
                    io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
                );
                failure = Some(NetError::new(
                    &error,
                    "listen",
                    Address::Ip(address.ip().to_string(), port),
                ));
                if host.is_none() && !unavailable {
                    break;
                }
            }
        }
    }
    Err(failure.unwrap_or_else(|| not_found(host.unwrap_or_default().to_owned())))
}
