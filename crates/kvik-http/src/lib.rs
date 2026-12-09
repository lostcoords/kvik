//! An HTTP/1.1 client over hyper on tokio, with rustls for `https`. [`Client::send`] sends one [`Request`] and returns
//! the [`Response`] at its head. The [`Body`] streams after that. The client follows no redirect and decodes no
//! `content-encoding`: the caller decides both.
//!
//! A connection goes back to the client after its body, and the next request to the same host uses it. A connect error
//! comes only from a new connection, before the request left, so it proves that nothing was sent.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bytes::Bytes;
use http::header::{CONTENT_LENGTH, HOST, TRANSFER_ENCODING, USER_AGENT};
use http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use hyper::body::{Body as _, Incoming};
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::Instant;

pub use http;

#[cfg(test)]
mod testing;

/// One request. The client owns the framing headers:
/// - It sets `host`.
/// - It removes `content-length` and `transfer-encoding`. It sets `content-length` for a body, or for a `POST`, a
///   `PUT`, or a `PATCH`.
/// - It adds its `user-agent` when `headers` has none.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// The method.
    pub method: Method,
    /// An absolute `http` or `https` URL.
    pub url: String,
    /// The headers. A name can repeat, and its values keep their order.
    pub headers: HeaderMap,
    /// The body, in parts that the client sends in order. A request with no body has no
    /// parts.
    pub body: Vec<Bytes>,
}

impl Request {
    /// A request of `method` to `url`, with no header and no body.
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Request {
            method,
            url: url.into(),
            headers: HeaderMap::new(),
            body: Vec::new(),
        }
    }
}

/// `Debug` writes no header value and no body, because they can carry a credential.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &self.headers.keys().collect::<Vec<_>>())
            .field("body", &self.body.iter().map(Bytes::len).sum::<usize>())
            .finish()
    }
}

/// An HTTP response: the head, and a body that streams.
pub struct Response {
    /// The status.
    pub status: StatusCode,
    /// The headers. A name can repeat, and its values keep their order.
    pub headers: HeaderMap,
    /// The body.
    pub body: Body,
}

/// `Debug` writes no header value, because a value such as `set-cookie` can carry a credential.
impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("headers", &self.headers.keys().collect::<Vec<_>>())
            .field("body", &self.body)
            .finish()
    }
}

/// The errors that a request can return. An HTTP status is response data, not an error. An error number is the
/// `raw_os_error` of the I/O error of the system.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Error {
    /// The request holds an invalid header or too many headers. The request never left.
    InvalidRequest,
    /// The URL is invalid, or its scheme is not `http` or `https`.
    BadUrl,
    /// The host has no address.
    Dns {
        /// The host, as the URL names it.
        host: String,
    },
    /// No address took the connection: each address that the client tried, with the error number of its failure.
    Connect {
        /// The attempts, in their order.
        attempts: Vec<(SocketAddr, Option<i32>)>,
    },
    /// The TLS handshake rejected the certificate of the peer.
    Certificate {
        /// What is wrong with the certificate.
        problem: CertificateProblem,
        /// The host, as the URL names it.
        host: String,
    },
    /// The TLS handshake failed for another reason, such as a peer that speaks no TLS. The text is the one of rustls.
    Handshake(String),
    /// The TLS configuration could not be built, for example because no root certificate loads.
    TlsSetupFailed,
    /// An open connection broke during the request: a read or a write failed with the error number, or the peer
    /// closed the connection (`None`).
    ConnectionLost(Option<i32>),
    /// The peer sent a head or a chunk that HTTP/1.1 does not allow.
    MalformedResponse,
}

/// What is wrong with the certificate of a peer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CertificateProblem {
    /// It has expired.
    Expired,
    /// It is not valid yet.
    NotValidYet,
    /// No trusted root issued it, as a self-signed certificate.
    UnknownIssuer,
    /// It does not name the host: the DNS names and the IP addresses that it names instead.
    NotValidForName(Vec<String>),
    /// Its issuer revoked it.
    Revoked,
    /// Its signature does not verify, or uses an algorithm that the client does not support.
    BadSignature,
    /// Another fault, with the text of rustls.
    Other(String),
}

/// One sentence for the caller. It names no credential.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequest => f.write_str("the request holds an invalid header or too many headers"),
            Self::BadUrl => f.write_str("the URL is not a valid http or https URL"),
            Self::Dns { host } => write!(f, "the host {host} has no address"),
            Self::Connect { .. } => f.write_str("the connection failed"),
            Self::Certificate { problem, .. } => write!(f, "the client rejected the TLS certificate: {problem:?}"),
            Self::Handshake(text) => write!(f, "the TLS handshake failed: {text}"),
            Self::TlsSetupFailed => f.write_str("the client could not build its TLS configuration"),
            Self::ConnectionLost(_) => f.write_str("the connection ended"),
            Self::MalformedResponse => f.write_str("the peer sent a malformed response"),
        }
    }
}

impl std::error::Error for Error {}

/// The client. It uses HTTP/1.1 over tokio, and rustls with the ring provider.
/// - The `webpki` verifier checks certificates against the system roots.
/// - On macOS, the roots come from `SSL_CERT_FILE`, else from `/etc/ssl/cert.pem`.
/// - On other platforms, the roots come from the paths in `SSL_CERT_FILE` or `SSL_CERT_DIR`, else from the system bundle
///   file.
/// - The key exchange offers `X25519`, `P-256`, and `P-384`, the groups of the ring provider.
///
/// One client serves the whole process, so each request shares its TLS configuration and its idle connections.
#[derive(Debug)]
pub struct Client {
    user_agent: HeaderValue,
    /// The TLS configuration, which the first successful `https` send builds. A failed build is not kept, so the next
    /// send builds again.
    tls: OnceLock<Arc<rustls::ClientConfig>>,
    pool: Arc<Pool>,
}

impl Client {
    /// Creates a client that sends `user_agent` on each request whose headers have no `user-agent`. The first `https`
    /// send builds the TLS configuration.
    pub fn new(user_agent: HeaderValue) -> Self {
        Client {
            user_agent,
            tls: OnceLock::new(),
            pool: Arc::default(),
        }
    }

    /// Send `request` on an idle connection to its host, else on a new connection, and return the response at its
    /// head.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] if no response head arrives.
    pub async fn send(&self, request: Request) -> Result<Response, Error> {
        let target = Target::parse(&request.url)?;
        let http_request = self.build(&target, request)?;
        let key = (target.tls, target.host.clone(), target.port);

        let from_idle_connection = match self.pool.take(&key) {
            Some(open) => send(open, http_request).await?,
            None => Err(http_request),
        };
        let (response, open) = match from_idle_connection {
            Ok(head) => head,
            Err(unsent_request) => {
                let open = self.connect(&target).await?;
                send(open, unsent_request)
                    .await?
                    .map_err(|_| Error::ConnectionLost(None))?
            }
        };
        let (parts, incoming) = response.into_parts();
        Ok(Response {
            status: parts.status,
            headers: parts.headers,
            body: Body {
                incoming,
                done: false,
                pooled: Pooled {
                    open,
                    pool: Arc::clone(&self.pool),
                    key,
                },
            },
        })
    }

    /// The TLS configuration. A failed build fails this send only.
    fn tls(&self) -> Result<Arc<rustls::ClientConfig>, Error> {
        if let Some(config) = self.tls.get() {
            return Ok(Arc::clone(config));
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::TlsSetupFailed)?;
        let built = Arc::new(
            with_verifier(builder)
                .ok_or(Error::TlsSetupFailed)?
                .with_no_client_auth(),
        );
        Ok(Arc::clone(self.tls.get_or_init(|| built)))
    }

    /// The hyper request of `request`, with the headers that the client adds. hyper decides the wire order and the
    /// case of the fields.
    fn build(&self, target: &Target, request: Request) -> Result<http::Request<Parts>, Error> {
        let Request {
            method,
            headers: mut fields,
            mut body,
            ..
        } = request;
        let full = |result: Result<_, http::header::MaxSizeReached>| result.map_err(|_| Error::InvalidRequest);
        full(fields.try_insert(HOST, target.host_header.clone()))?;
        // External: RFC 9112 forbids both fields in one message, and the client sends the whole body.
        fields.remove(TRANSFER_ENCODING);
        fields.remove(CONTENT_LENGTH);
        // External: RFC 9110 asks for a length on a request of a method that defines content, even an empty one.
        let length: usize = body.iter().map(Bytes::len).sum();
        if length != 0 || [Method::POST, Method::PUT, Method::PATCH].contains(&method) {
            full(fields.try_insert(CONTENT_LENGTH, HeaderValue::from(length)))?;
        }
        if !fields.contains_key(USER_AGENT) {
            full(fields.try_insert(USER_AGENT, self.user_agent.clone()))?;
        }
        // External: hyper takes no empty frame.
        body.retain(|part| !part.is_empty());
        let mut http_request = http::Request::new(Parts(body.into_iter()));
        *http_request.method_mut() = method;
        *http_request.uri_mut() = target.path.clone();
        *http_request.headers_mut() = fields;
        Ok(http_request)
    }

    /// Open a new connection: TCP, TLS for `https`, and HTTP/1.1.
    async fn connect(&self, target: &Target) -> Result<Open, Error> {
        let tls = if target.tls { Some(self.tls()?) } else { None };
        let dns = || Error::Dns {
            host: target.host.clone(),
        };
        let addresses = interleave(
            tokio::net::lookup_host((target.host.as_str(), target.port))
                .await
                .map_err(|_| dns())?,
        );
        if addresses.is_empty() {
            return Err(dns());
        }
        let tcp = race(addresses, TcpStream::connect)
            .await
            .map_err(|failed| Error::Connect {
                attempts: failed
                    .into_iter()
                    .map(|(address, error)| (address, error.raw_os_error()))
                    .collect(),
            })?;
        tcp.set_nodelay(true)
            .map_err(|error| Error::ConnectionLost(error.raw_os_error()))?;
        let socket: Box<dyn Socket> = if let Some(tls) = tls {
            let name = ServerName::try_from(target.host.clone()).map_err(|_| Error::BadUrl)?;
            let stream = tokio_rustls::TlsConnector::from(tls)
                .connect(name, tcp)
                .await
                .map_err(|error| handshake_error(&error, &target.host))?;
            Box::new(stream)
        } else {
            Box::new(tcp)
        };
        http1::handshake(TokioIo::new(socket))
            .await
            .map_err(|error| error_of(&error))
    }
}

/// Give `builder` the `webpki` verifier with the system roots. Return `None` when no root loads.
///
/// `SSL_CERT_FILE` or `SSL_CERT_DIR` names the exact roots. Otherwise the roots come from the system bundle file, and
/// from the certificate folders only when no bundle file exists. A root only in a folder then needs `SSL_CERT_DIR`.
#[cfg(not(target_os = "macos"))]
fn with_verifier(
    builder: rustls::ConfigBuilder<rustls::ClientConfig, rustls::WantsVerifier>,
) -> Option<rustls::ConfigBuilder<rustls::ClientConfig, rustls::client::WantsClientCert>> {
    let named = std::env::var_os("SSL_CERT_FILE").is_some() || std::env::var_os("SSL_CERT_DIR").is_some();
    let loaded = match openssl_probe::probe().cert_file {
        Some(bundle) if !named => rustls_native_certs::load_certs_from_paths(Some(&bundle), None),
        _ => rustls_native_certs::load_native_certs(),
    };
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(loaded.certs);
    (!roots.is_empty()).then(|| builder.with_root_certificates(roots))
}

/// Give `builder` the `webpki` verifier with the roots of `SSL_CERT_FILE`, else of the bundle file of the system. Return
/// `None` when no root loads.
#[cfg(target_os = "macos")]
fn with_verifier(
    builder: rustls::ConfigBuilder<rustls::ClientConfig, rustls::WantsVerifier>,
) -> Option<rustls::ConfigBuilder<rustls::ClientConfig, rustls::client::WantsClientCert>> {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    let file = std::env::var_os("SSL_CERT_FILE").unwrap_or_else(|| "/etc/ssl/cert.pem".into());
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(CertificateDer::pem_file_iter(file).ok()?.flatten());
    (!roots.is_empty()).then(|| builder.with_root_certificates(roots))
}

/// The error of a failed TLS handshake with `host`. The connector wraps the rustls error in the I/O error.
fn handshake_error(error: &io::Error, host: &str) -> Error {
    use rustls::CertificateError as Fault;
    let problem = match error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(fault)) => match fault {
            Fault::Expired | Fault::ExpiredContext { .. } => CertificateProblem::Expired,
            Fault::NotValidYet | Fault::NotValidYetContext { .. } => CertificateProblem::NotValidYet,
            Fault::UnknownIssuer => CertificateProblem::UnknownIssuer,
            Fault::NotValidForName => CertificateProblem::NotValidForName(Vec::new()),
            Fault::NotValidForNameContext { presented, .. } => {
                CertificateProblem::NotValidForName(presented.iter().map(|name| plain_name(name)).collect())
            }
            Fault::Revoked => CertificateProblem::Revoked,
            Fault::BadSignature
            | Fault::UnsupportedSignatureAlgorithmContext { .. }
            | Fault::UnsupportedSignatureAlgorithmForPublicKeyContext { .. } => CertificateProblem::BadSignature,
            other => CertificateProblem::Other(other.to_string()),
        },
        Some(other) => return Error::Handshake(other.to_string()),
        None => return Error::ConnectionLost(error.raw_os_error()),
    };
    Error::Certificate {
        problem,
        host: host.to_owned(),
    }
}

/// The name of a presented subject name, which rustls writes as `DnsName("example.com")` or `IpAddress(192.0.2.1)`.
fn plain_name(presented: &str) -> String {
    presented
        .strip_prefix("DnsName(\"")
        .and_then(|rest| rest.strip_suffix("\")"))
        .or_else(|| {
            presented
                .strip_prefix("IpAddress(")
                .and_then(|rest| rest.strip_suffix(')'))
        })
        .unwrap_or(presented)
        .to_owned()
}

/// The wait before the next address gets an attempt while the earlier attempts still run (RFC 8305, section 5).
const ATTEMPT_DELAY: Duration = Duration::from_millis(250);

/// Order `addresses` as RFC 8305, section 4, asks: the family of the first address, then the other family, in turn.
/// Each family keeps the order of the resolver.
fn interleave(addresses: impl IntoIterator<Item = SocketAddr>) -> Vec<SocketAddr> {
    let mut addresses = addresses.into_iter().peekable();
    let Some(first_is_ipv6) = addresses.peek().map(SocketAddr::is_ipv6) else {
        return Vec::new();
    };
    let (first, other): (Vec<_>, Vec<_>) = addresses.partition(|address| address.is_ipv6() == first_is_ipv6);
    let mut other = other.into_iter();
    let mut ordered = Vec::new();
    for address in first {
        ordered.push(address);
        ordered.extend(other.next());
    }
    ordered.extend(other);
    ordered
}

/// Attempt `addresses` in order, and return the first connection that opens, or each address with its error when each
/// attempt fails.
///
/// The next address starts after [`ATTEMPT_DELAY`] even while earlier attempts still run, so an address that drops
/// packets costs that delay, not the timeout of the system. When no attempt runs, the next address starts at once. The
/// return drops the other attempts, and so closes them.
async fn race<T, F>(
    addresses: impl IntoIterator<Item = SocketAddr>,
    mut attempt: impl FnMut(SocketAddr) -> F,
) -> Result<T, Vec<(SocketAddr, io::Error)>>
where
    F: Future<Output = io::Result<T>>,
{
    let mut waiting = addresses.into_iter();
    let mut running: Vec<(SocketAddr, Pin<Box<F>>)> = Vec::new();
    let mut failed = Vec::new();
    let mut delay = pin!(tokio::time::sleep(ATTEMPT_DELAY));
    std::future::poll_fn(|cx| {
        loop {
            let mut index = 0;
            while index < running.len() {
                match running[index].1.as_mut().poll(cx) {
                    Poll::Ready(Ok(connection)) => return Poll::Ready(Ok(connection)),
                    Poll::Ready(Err(error)) => {
                        failed.push((running.swap_remove(index).0, error));
                    }
                    Poll::Pending => index += 1,
                }
            }
            let delay_still_runs = !running.is_empty() && delay.as_mut().poll(cx).is_pending();
            if delay_still_runs {
                return Poll::Pending;
            }
            let Some(address) = waiting.next() else {
                return if running.is_empty() {
                    Poll::Ready(Err(std::mem::take(&mut failed)))
                } else {
                    Poll::Pending
                };
            };
            running.push((address, Box::pin(attempt(address))));
            delay.as_mut().reset(Instant::now() + ATTEMPT_DELAY);
        }
    })
    .await
}

/// The byte stream of one connection: plain TCP, or TLS over TCP.
trait Socket: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> Socket for T {}

type Connection = http1::Connection<TokioIo<Box<dyn Socket>>, Parts>;

/// An open connection: the sender of its requests, and the connection, which the owner drives.
type Open = (http1::SendRequest<Parts>, Connection);

/// A response head, and its connection until the connection ends.
type Head = (http::Response<Incoming>, Option<Open>);

/// The body of a request: one frame for each part.
struct Parts(std::vec::IntoIter<Bytes>);

impl hyper::body::Body for Parts {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<hyper::body::Frame<Bytes>, Self::Error>>> {
        Poll::Ready(self.0.next().map(|part| Ok(hyper::body::Frame::data(part))))
    }

    fn is_end_stream(&self) -> bool {
        self.0.as_slice().is_empty()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        hyper::body::SizeHint::with_exact(self.0.as_slice().iter().map(|part| part.len() as u64).sum())
    }
}

/// Send the request on `open`, and drive the connection until the head arrives. Give the request back when hyper did
/// not start to write it, so the request never left.
async fn send(open: Open, request: http::Request<Parts>) -> Result<Result<Head, http::Request<Parts>>, Error> {
    let (mut sender, connection) = open;
    let mut connection = Some(connection);
    let mut response = pin!(sender.try_send_request(request));
    let result = std::future::poll_fn(|cx| {
        if let Some(open) = &mut connection
            && Pin::new(open).poll(cx).is_ready()
        {
            // External: hyper gives back a request that never left once the connection is dropped.
            connection = None;
        }
        response.as_mut().poll(cx)
    })
    .await;
    match result {
        Ok(response) => Ok(Ok((response, connection.map(|connection| (sender, connection))))),
        Err(mut failure) => match failure.take_message() {
            Some(request) => Ok(Err(request)),
            None => Err(error_of(failure.error())),
        },
    }
}

/// The longest time that a connection waits in the pool for its next request.
const IDLE_LIMIT: Duration = Duration::from_secs(60);

/// The host of a connection: `https` or not, the host, and the port.
type Key = (bool, String, u16);

/// The idle connections of a client, by host.
#[derive(Default)]
struct Pool(Mutex<HashMap<Key, Vec<(Open, Instant)>>>);

impl fmt::Debug for Pool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pool").finish_non_exhaustive()
    }
}

impl Pool {
    /// Take the newest idle connection to `key`, which is the most likely to be still open.
    fn take(&self, key: &Key) -> Option<Open> {
        let (open, _) = self.lock().get_mut(key)?.pop()?;
        Some(open)
    }

    fn put(&self, key: Key, open: Open) {
        self.lock().entry(key).or_default().push((open, Instant::now()));
    }

    /// Lock the idle connections, and drop each one that waited longer than [`IDLE_LIMIT`].
    fn lock(&self) -> MutexGuard<'_, HashMap<Key, Vec<(Open, Instant)>>> {
        let mut idle = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        idle.retain(|_, connections| {
            connections.retain(|(_, since)| now - *since < IDLE_LIMIT);
            !connections.is_empty()
        });
        idle
    }
}

/// The connection of a body. At the end of the body or at its drop, the connection goes back to its pool if it can
/// take a new request, and closes if not.
struct Pooled {
    /// `None` once the connection ended or went back.
    open: Option<Open>,
    pool: Arc<Pool>,
    key: Key,
}

impl Pooled {
    fn give_back(&mut self) {
        let Some((sender, mut connection)) = self.open.take() else {
            return;
        };
        // External: one poll lets hyper read the rest of the body, and hyper closes the connection if it has not arrived.
        let ended = Pin::new(&mut connection)
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready();
        if !ended && sender.is_ready() {
            self.pool.put(self.key.clone(), (sender, connection));
        }
    }
}

impl Drop for Pooled {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// Name one hyper failure. A parse failure is a malformed response, a failed read or write gives its I/O error, and a
/// message that ends early is a connection that the peer closed.
fn error_of(error: &hyper::Error) -> Error {
    if error.is_user() {
        return Error::InvalidRequest;
    }
    if error.is_parse() || error.is_parse_status() {
        return Error::MalformedResponse;
    }
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            return io_error(io);
        }
        source = cause.source();
    }
    Error::ConnectionLost(None)
}

/// Name one read failure. A TLS failure ends the connection, so it is a lost connection. Other invalid bytes are a
/// malformed response.
fn io_error(io: &io::Error) -> Error {
    if matches!(io.get_ref(), Some(inner) if inner.is::<rustls::Error>()) {
        return Error::ConnectionLost(None);
    }
    match io.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput => Error::MalformedResponse,
        _ => Error::ConnectionLost(io.raw_os_error()),
    }
}

/// Where one request goes.
#[derive(Debug)]
struct Target {
    tls: bool,
    /// The host without IPv6 brackets, for the resolver and the TLS server name.
    host: String,
    port: u16,
    /// `host[:port]` as the URL writes it.
    host_header: HeaderValue,
    /// The path and the query.
    path: Uri,
}

impl Target {
    fn parse(url: &str) -> Result<Self, Error> {
        let uri: Uri = url.parse().map_err(|_| Error::BadUrl)?;
        let tls = match uri.scheme_str() {
            Some("http") => false,
            Some("https") => true,
            _ => return Err(Error::BadUrl),
        };
        let authority = uri.authority().ok_or(Error::BadUrl)?;
        let host = authority.host();
        let host_and_port = authority
            .as_str()
            .rsplit_once('@')
            .map_or(authority.as_str(), |(_, rest)| rest);
        // External: the parser keeps a port that is no number, and `Authority::port` then reports none.
        let port = match host_and_port.get(host.len()..).and_then(|rest| rest.strip_prefix(':')) {
            Some(port) => port.parse().map_err(|_| Error::BadUrl)?,
            None if tls => 443,
            None => 80,
        };
        let host_header = HeaderValue::try_from(host_and_port).map_err(|_| Error::BadUrl)?;
        let path = uri.path_and_query().map_or("/", http::uri::PathAndQuery::as_str);
        Ok(Target {
            tls,
            host: host.trim_start_matches('[').trim_end_matches(']').to_owned(),
            port,
            host_header,
            path: path.parse().map_err(|_| Error::BadUrl)?,
        })
    }
}

/// One response body. The body owns its connection, and drives the connection while the caller reads. At the end of
/// the body or at its drop, the connection goes back to the client if it can carry a new request, and closes if not.
pub struct Body {
    incoming: Incoming,
    /// The body ended or failed. It returns nothing more.
    done: bool,
    /// Keep this field after `incoming`: the drop of the body drops `incoming` first.
    pooled: Pooled,
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Body").field("done", &self.done).finish_non_exhaustive()
    }
}

impl Body {
    /// Read the next chunk. `None` ends the body.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] if a read fails. The body ends after the error.
    pub async fn chunk(&mut self) -> Option<Result<Bytes, Error>> {
        std::future::poll_fn(|cx| self.poll_chunk(cx)).await
    }

    /// Poll for the next chunk. `None` ends the body.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] if a read fails. The body ends after the error.
    pub fn poll_chunk(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<Bytes, Error>>> {
        if self.done {
            return Poll::Ready(None);
        }
        if let Some((_, connection)) = &mut self.pooled.open {
            match Pin::new(connection).poll(cx) {
                Poll::Ready(Ok(())) => self.pooled.open = None,
                Poll::Ready(Err(error)) => return self.fail(error_of(&error)),
                Poll::Pending => {}
            }
        }
        loop {
            match Pin::new(&mut self.incoming).poll_frame(cx) {
                Poll::Ready(Some(Ok(frame))) => {
                    if let Ok(data) = frame.into_data()
                        && !data.is_empty()
                    {
                        return Poll::Ready(Some(Ok(data)));
                    }
                }
                Poll::Ready(Some(Err(error))) => return self.fail(error_of(&error)),
                Poll::Ready(None) => {
                    self.done = true;
                    self.pooled.give_back();
                    return Poll::Ready(None);
                }
                Poll::Pending => break,
            }
        }
        Poll::Pending
    }

    fn fail(&mut self, error: Error) -> Poll<Option<Result<Bytes, Error>>> {
        self.done = true;
        self.pooled.open = None;
        Poll::Ready(Some(Err(error)))
    }
}

#[cfg(test)]
mod tests;
