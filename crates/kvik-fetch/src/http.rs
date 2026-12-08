//! The HTTP functions of `kvik:internal/fetch/native`, the native module of `fetch`, on the [`kvik_http::Client`] of
//! the consumer. `httpSend` creates one request and gives an `HttpBody`. `httpHead` reads its head, `httpRead` reads one
//! chunk, and `httpClose` closes it. A failure rejects with the error that Node gives as the `cause` of a failed fetch,
//! and a close rejects the work in flight with `ECANCELED`. Header names and values cross as JavaScript strings with
//! one character for each byte, as a Web IDL `ByteString` holds them.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Poll;

use kvik_core::engine::{Array, Class, Ctx, Function, Instance, IntoJs, Object, Uint8Array, Value};
use kvik_core::native::Operations;
use kvik_core::os::{Address, NetError, not_found};
use kvik_http::CertificateProblem;
use kvik_http::http::{HeaderMap, HeaderName, HeaderValue, Method};

/// The body of a response. When QuickJS frees the object, the body drops. Its connection closes, unless the whole body
/// already arrived.
pub(crate) struct HttpBody {
    /// The request head, response body, and cancellation shared by the native calls.
    state: Rc<BodyState>,
}

impl Class for HttpBody {
    const NAME: &'static str = "HttpBody";
}

/// The native state of one request and response.
struct BodyState {
    /// The response body after the head arrives, or after a close.
    body: RefCell<Option<kvik_http::Body>>,
    /// The response head future until `httpHead` takes it.
    head: RefCell<Option<HeadFuture>>,
    /// The head or body read in flight. A close aborts it.
    operations: Operations,
}

/// The future that sends a request and saves its response body.
type HeadFuture = Pin<Box<dyn Future<Output = Result<Head, Failure>>>>;

/// Add `httpSend`, `httpHead`, `httpRead`, and `httpClose` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    object.set(
        "httpSend",
        Function::new(ctx, "httpSend", 4, |ctx, args| {
            let method = args.get::<String>(0)?;
            let url = args.get::<String>(1)?;
            let headers = args.get::<Array<'_>>(2)?;
            let body = args.get::<Uint8Array<'_>>(3)?.to_vec()?;
            let request = request(&method, url, &headers, body);
            let client: Arc<kvik_http::Client> = kvik_core::native::state(ctx)?;
            let state = Rc::new(BodyState {
                body: RefCell::new(None),
                head: RefCell::new(None),
                operations: Operations::default(),
            });
            let weak_state = Rc::downgrade(&state);
            let head = Box::pin(async move {
                let sent = client.send(request?).await.map_err(Failure)?;
                let head = Head::of(&sent);
                if let Some(state) = weak_state.upgrade() {
                    *state.body.borrow_mut() = Some(sent.body);
                }
                Ok(head)
            });
            state.head.borrow_mut().replace(head);
            Instance::new(ctx, HttpBody { state }).and_then(|body| body.into_js(ctx))
        })?,
    )?;
    object.set(
        "httpHead",
        Function::new(ctx, "httpHead", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = Rc::clone(&body.data().state);
            let head = state
                .head
                .borrow_mut()
                .take()
                .ok_or_else(|| ctx.throw_error("the response head was already read"))?;
            state.operations.result(ctx, head)
        })?,
    )?;
    object.set(
        "httpRead",
        Function::new(ctx, "httpRead", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = Rc::clone(&body.data().state);
            let held = Rc::clone(&state);
            state.operations.result(ctx, async move {
                let chunk = std::future::poll_fn(|cx| {
                    let mut body = held.body.borrow_mut();
                    match body.as_mut() {
                        Some(body) => body.poll_chunk(cx),
                        None => Poll::Ready(None),
                    }
                })
                .await;
                Ok::<_, Failure>(chunk.transpose().map_err(Failure)?.map(|bytes| bytes.to_vec()))
            })
        })?,
    )?;
    object.set(
        "httpClose",
        Function::new(ctx, "httpClose", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = &body.data().state;
            state.operations.close();
            drop(state.body.borrow_mut().take());
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

/// The response head in the flat array returned by `httpHead`.
struct Head {
    /// The status code.
    status: u16,
    /// The canonical status text.
    status_text: String,
    /// Header names and values in order.
    headers: Vec<(String, String)>,
}

impl Head {
    /// Make a head from the response without taking its body.
    fn of(response: &kvik_http::Response) -> Self {
        Self {
            status: response.status.as_u16(),
            status_text: response.status.canonical_reason().unwrap_or_default().to_owned(),
            headers: response
                .headers
                .iter()
                .map(|(name, value)| (name.as_str().to_owned(), latin1(value.as_bytes())))
                .collect(),
        }
    }
}

impl<'js> IntoJs<'js> for Head {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, kvik_core::engine::Thrown> {
        let array = Array::new(ctx)?;
        array.set(0, u32::from(self.status))?;
        array.set(1, self.status_text)?;
        for (index, (name, value)) in self.headers.into_iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            array.set(index.saturating_mul(2).saturating_add(2), name)?;
            array.set(index.saturating_mul(2).saturating_add(3), value)?;
        }
        array.into_js(ctx)
    }
}

/// The request of the arguments of `httpSend`. A method or a header that HTTP does not allow fails.
fn request(method: &str, url: String, headers: &Array<'_>, body: Vec<u8>) -> Result<kvik_http::Request, Failure> {
    let invalid = || Failure(kvik_http::Error::InvalidRequest);
    let mut request = kvik_http::Request::new(Method::from_bytes(method.as_bytes()).map_err(|_| invalid())?, url);
    let mut map = HeaderMap::new();
    for index in 0..headers.len() {
        let pair = headers.get::<Array<'_>>(index).map_err(|_| invalid())?;
        let name =
            HeaderName::from_bytes(pair.get::<String>(0).map_err(|_| invalid())?.as_bytes()).map_err(|_| invalid())?;
        let value = pair.get::<String>(1).map_err(|_| invalid())?;
        let value = HeaderValue::from_bytes(&bytes_of(&value).ok_or_else(invalid)?).map_err(|_| invalid())?;
        map.append(name, value);
    }
    request.headers = map;
    request.body = vec![body.into()];
    Ok(request)
}

/// Convert a JavaScript byte string to its bytes.
fn bytes_of(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|character| u8::try_from(character).ok()).collect()
}

/// Convert bytes to a JavaScript byte string.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// A failure of the HTTP client. It rejects with the error that Node gives as the `cause` of a failed fetch.
struct Failure(kvik_http::Error);

impl<'js> IntoJs<'js> for Failure {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, kvik_core::engine::Thrown> {
        use kvik_http::Error;
        match self.0 {
            Error::Dns { host } => not_found(host).into_js(ctx),
            Error::Connect { attempts } => connect_errors(ctx, attempts),
            Error::Certificate { problem, host } => certificate_error(ctx, problem, &host),
            Error::ConnectionLost(Some(errno)) => {
                NetError::new(&std::io::Error::from_raw_os_error(errno), "read", Address::None).into_js(ctx)
            }
            Error::ConnectionLost(None) => coded(ctx, "SocketError", "other side closed", "UND_ERR_SOCKET"),
            Error::MalformedResponse => {
                let error = ctx.new_error("Response does not match the HTTP/1.1 protocol")?;
                error.set("name", "HTTPParserError")?;
                Ok(error.into_value())
            }
            other => Ok(ctx.new_error(&other.to_string())?.into_value()),
        }
    }
}

/// The error of an `Error` with the name `name`, the message, and the code.
fn coded<'js>(ctx: Ctx<'js>, name: &str, message: &str, code: &str) -> Result<Value<'js>, kvik_core::engine::Thrown> {
    let error = ctx.new_error(message)?;
    error.set("name", name)?;
    error.set("code", code)?;
    Ok(error.into_value())
}

/// The errors of each address that refused a connection, as `node:net` gives them. `fetch` makes one error or an
/// `AggregateError` of them.
fn connect_errors(
    ctx: Ctx<'_>,
    attempts: Vec<(std::net::SocketAddr, Option<i32>)>,
) -> Result<Value<'_>, kvik_core::engine::Thrown> {
    let errors = Array::new(ctx)?;
    for (index, (address, errno)) in attempts.into_iter().enumerate() {
        let error = errno.map_or_else(
            || std::io::ErrorKind::TimedOut.into(),
            std::io::Error::from_raw_os_error,
        );
        let error = NetError::new(&error, "connect", Address::Ip(address.ip().to_string(), address.port()));
        errors.set(u32::try_from(index).unwrap_or(u32::MAX), error)?;
    }
    errors.into_js(ctx)
}

/// The error of a rejected certificate, with the code and the message of OpenSSL that Node gives. A fault that Node
/// names with no code of its own keeps the text of rustls.
fn certificate_error<'js>(
    ctx: Ctx<'js>,
    problem: CertificateProblem,
    host: &str,
) -> Result<Value<'js>, kvik_core::engine::Thrown> {
    let (code, message) = match problem {
        CertificateProblem::Expired => ("CERT_HAS_EXPIRED", "certificate has expired".to_owned()),
        CertificateProblem::NotValidYet => ("CERT_NOT_YET_VALID", "certificate is not yet valid".to_owned()),
        CertificateProblem::UnknownIssuer => (
            "UNABLE_TO_VERIFY_LEAF_SIGNATURE",
            "unable to verify the first certificate".to_owned(),
        ),
        CertificateProblem::NotValidForName(names) => return name_error(ctx, host, &names),
        CertificateProblem::Revoked => ("CERT_REVOKED", "certificate revoked".to_owned()),
        CertificateProblem::BadSignature => ("CERT_SIGNATURE_FAILURE", "certificate signature failure".to_owned()),
        CertificateProblem::Other(text) => return Ok(ctx.new_error(&text)?.into_value()),
    };
    let error = ctx.new_error(&message)?;
    error.set("code", code)?;
    Ok(error.into_value())
}

/// The `ERR_TLS_CERT_ALTNAME_INVALID` of a certificate that does not name `host`, with the reason that
/// `tls.checkServerIdentity` of Node writes from `names`, the names of the certificate.
fn name_error<'js>(ctx: Ctx<'js>, host: &str, names: &[String]) -> Result<Value<'js>, kvik_core::engine::Thrown> {
    let (ips, dns): (Vec<&str>, Vec<&str>) = names
        .iter()
        .map(String::as_str)
        .partition(|name| name.parse::<std::net::IpAddr>().is_ok());
    let reason = if host.parse::<std::net::IpAddr>().is_ok() {
        format!("IP: {host} is not in the cert's list: {}", ips.join(", "))
    } else {
        let alt_names: Vec<String> = dns
            .iter()
            .map(|name| format!("DNS:{name}"))
            .chain(ips.iter().map(|ip| format!("IP Address:{ip}")))
            .collect();
        format!("Host: {host}. is not in the cert's altnames: {}", alt_names.join(", "))
    };
    let error = ctx.new_error(&format!("Hostname/IP does not match certificate's altnames: {reason}"))?;
    error.set("code", "ERR_TLS_CERT_ALTNAME_INVALID")?;
    error.set("reason", reason)?;
    error.set("host", host)?;
    Ok(error.into_value())
}

#[cfg(test)]
mod tests {
    use super::{bytes_of, latin1};

    #[test]
    fn a_byte_string_crosses_with_one_character_for_each_byte() {
        let bytes = [0x61, 0xe9, 0xff];
        assert_eq!(latin1(&bytes), "aéÿ");
        assert_eq!(bytes_of(&latin1(&bytes)), Some(bytes.to_vec()));
        assert_eq!(bytes_of("€"), None);
    }
}
