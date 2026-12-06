//! The HTTP functions of `kvik:internal/fetch/native`, the native module of `fetch`, on the [`kvik_http::Client`] of the consumer. `httpSend` creates
//! one request and gives an `HttpBody`. `httpHead` reads its head, `httpRead` reads one chunk, and `httpClose` closes it.
//! A failure rejects with a record `{ code, message }`, and a stop with `{ cancelled: true }`. Header names and values
//! cross as JavaScript strings with one character for each byte, as a Web IDL `ByteString` holds them.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Poll;

use kvik_core::engine::{Array, Class, Ctx, Function, Instance, IntoJs, Object, Uint8Array, Value};
use kvik_core::native::{CancellationToken, spawn_result};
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
    /// A close stops the head or body read in flight.
    stop: CancellationToken,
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
                stop: CancellationToken::new(),
            });
            let weak_state = Rc::downgrade(&state);
            let stop = state.stop.clone();
            let head = Box::pin(async move {
                let request = request?;
                let sent: kvik_http::Response = tokio::select! {
                    sent = client.send(request) => sent.map_err(Failure::Http),
                    () = stop.cancelled() => return Err(Failure::Cancelled),
                }?;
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
            spawn_result(ctx, async move {
                tokio::select! {
                    head = head => head,
                    () = state.stop.cancelled() => Err(Failure::Cancelled),
                }
            })
        })?,
    )?;
    object.set(
        "httpRead",
        Function::new(ctx, "httpRead", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = Rc::clone(&body.data().state);
            spawn_result(ctx, async move {
                let chunk = tokio::select! {
                    chunk = std::future::poll_fn(|cx| {
                        let mut body = state.body.borrow_mut();
                        match body.as_mut() {
                            Some(body) => body.poll_chunk(cx),
                            None => Poll::Ready(None),
                        }
                    }) => chunk,
                    () = state.stop.cancelled() => return Err(Failure::Cancelled),
                };
                let chunk = match chunk {
                    Some(result) => Some(result.map_err(Failure::Http)?.to_vec()),
                    None => None,
                };
                Ok(chunk)
            })
        })?,
    )?;
    object.set(
        "httpClose",
        Function::new(ctx, "httpClose", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = &body.data().state;
            state.stop.cancel();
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
    let invalid = || Failure::Http(kvik_http::Error::InvalidRequest);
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

/// Why a request or a read failed.
#[derive(Clone, Copy)]
enum Failure {
    /// The HTTP client failed.
    Http(kvik_http::Error),
    /// The body was closed while work was pending.
    Cancelled,
}

impl<'js> IntoJs<'js> for Failure {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, kvik_core::engine::Thrown> {
        match self {
            Self::Http(error) => HttpError {
                code: code(error),
                message: error.to_string(),
            }
            .into_js(ctx),
            Self::Cancelled => {
                let record = Object::new(ctx)?;
                record.set("cancelled", true)?;
                Ok(record.into_value())
            }
        }
    }
}

/// The error record of an HTTP failure.
struct HttpError {
    /// The stable error code.
    code: &'static str,
    /// The user-facing error message.
    message: String,
}

impl<'js> IntoJs<'js> for HttpError {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, kvik_core::engine::Thrown> {
        let record = Object::new(ctx)?;
        record.set("code", self.code)?;
        record.set("message", self.message)?;
        Ok(record.into_value())
    }
}

/// Give the stable code of an HTTP failure.
fn code(error: kvik_http::Error) -> &'static str {
    match error {
        kvik_http::Error::InvalidRequest => "invalidRequest",
        kvik_http::Error::BadUrl => "badUrl",
        kvik_http::Error::DnsFailed => "dnsFailed",
        kvik_http::Error::ConnectFailed => "connectFailed",
        kvik_http::Error::CertificateRejected => "certificateRejected",
        kvik_http::Error::TlsSetupFailed => "tlsSetupFailed",
        kvik_http::Error::ConnectionLost => "connectionLost",
        kvik_http::Error::MalformedResponse => "malformedResponse",
    }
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
