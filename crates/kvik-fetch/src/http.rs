//! The HTTP functions of `kvik:internal/fetch/native`, the native module of `fetch`, on the [`kvik_http::Client`] of the consumer. `httpSend` sends
//! one request and gives the head with an `HttpBody`. `httpRead` reads one chunk of a body, and `httpClose` closes it.
//! A failure rejects with a record `{ code, message }`, and a stop with `{ cancelled: true }`. Header names and values
//! cross as JavaScript strings with one character for each byte, as a Web IDL `ByteString` holds them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use kvik_core::engine::{Array, Class, Ctx, Function, Instance, IntoJs, Object, Uint8Array, Value};
use kvik_core::native::{Operation, cancelled, reject};
use kvik_http::http::{HeaderMap, HeaderName, HeaderValue, Method};

/// The body of a response. When QuickJS frees the object, the body drops. Its connection closes, unless the whole body
/// already arrived.
pub(crate) struct HttpBody {
    state: Rc<BodyState>,
}

impl Class for HttpBody {
    const NAME: &'static str = "HttpBody";
}

struct BodyState {
    /// `None` while a read holds the body, and after the end or a close.
    body: RefCell<Option<kvik_http::Body>>,
    /// A close came, so a read that ends drops the body.
    closed: Cell<bool>,
}

/// Add `httpSend`, `httpRead`, and `httpClose` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), kvik_core::engine::Thrown> {
    let client: Arc<kvik_http::Client> = kvik_core::native::state(ctx)?;
    object.set(
        "httpSend",
        Function::new(ctx, "httpSend", 4, move |ctx, args| {
            let method = args.get::<String>(0)?;
            let url = args.get::<String>(1)?;
            let headers = args.get::<Array<'_>>(2)?;
            let body = args.get::<Uint8Array<'_>>(3)?.to_vec()?;
            let request = request(&method, url, &headers, &body);
            let client = Arc::clone(&client);
            let state = Rc::new(BodyState {
                body: RefCell::new(None),
                closed: Cell::new(false),
            });
            let future_state = Rc::clone(&state);
            Operation::start(
                ctx,
                move |stop| async move {
                    let request = request?;
                    let sent = tokio::select! {
                        sent = client.send(request) => sent.map_err(Failure::Http),
                        () = stop.cancelled() => return Err(Failure::Cancelled),
                    }?;
                    let head = HeadData {
                        status: sent.status.as_u16(),
                        status_text: sent.status.canonical_reason().unwrap_or_default().to_owned(),
                        headers: sent
                            .headers
                            .iter()
                            .map(|(name, value)| (name.as_str().to_owned(), latin1(value.as_bytes())))
                            .collect(),
                    };
                    *future_state.body.borrow_mut() = Some(sent.body);
                    Ok::<_, Failure>(head)
                },
                move |ctx, result| {
                    let head = result.map_err(|failure| failure.throw(ctx))?;
                    Head {
                        head,
                        body: Instance::new(ctx, HttpBody { state })?,
                    }
                    .into_js(ctx)
                },
            )?
            .into_js(ctx)
        })?,
    )?;
    object.set(
        "httpRead",
        Function::new(ctx, "httpRead", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            let state = Rc::clone(&body.data().state);
            Operation::start(
                ctx,
                move |stop| async move {
                    let taken = state.body.borrow_mut().take();
                    let Some(mut inner) = taken else {
                        return Ok::<_, Failure>(None);
                    };
                    let chunk = tokio::select! {
                        chunk = inner.chunk() => chunk.map(|result| result.map_err(Failure::Http)),
                        () = stop.cancelled() => return Err(Failure::Cancelled),
                    };
                    match chunk {
                        Some(Ok(bytes)) => {
                            if !state.closed.get() {
                                state.body.borrow_mut().replace(inner);
                            }
                            Ok(Some(bytes.to_vec()))
                        }
                        Some(Err(error)) => Err(error),
                        None => Ok(None),
                    }
                },
                |ctx, result| match result.map_err(|failure| failure.throw(ctx))? {
                    Some(bytes) => Uint8Array::from_vec(ctx, bytes).and_then(|value| value.into_js(ctx)),
                    None => Ok(ctx.undefined()),
                },
            )?
            .into_js(ctx)
        })?,
    )?;
    object.set(
        "httpClose",
        Function::new(ctx, "httpClose", 1, |ctx, args| {
            let body = args.get::<Instance<'_, HttpBody>>(0)?;
            body.data().state.closed.set(true);
            drop(body.data().state.body.borrow_mut().take());
            Ok(ctx.undefined())
        })?,
    )?;
    Ok(())
}

struct HeadData {
    status: u16,
    status_text: String,
    headers: Vec<(String, String)>,
}

struct Head<'js> {
    head: HeadData,
    body: Instance<'js, HttpBody>,
}

impl<'js> IntoJs<'js> for Head<'js> {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, kvik_core::engine::Thrown> {
        let answer = Object::new(ctx)?;
        answer.set("status", u32::from(self.head.status))?;
        answer.set("statusText", self.head.status_text)?;
        let headers = Array::new(ctx)?;
        for (index, (name, value)) in self.head.headers.into_iter().enumerate() {
            headers.set(u32::try_from(index).unwrap_or(u32::MAX), vec![name, value])?;
        }
        answer.set("headers", headers)?;
        answer.set("body", self.body)?;
        Ok(answer.into_value())
    }
}

/// The request of the arguments of `httpSend`. A method or a header that HTTP does not allow fails.
fn request(method: &str, url: String, headers: &Array<'_>, body: &[u8]) -> Result<kvik_http::Request, Failure> {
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
    request.body = vec![body.to_vec().into()];
    Ok(request)
}

fn bytes_of(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|character| u8::try_from(character).ok()).collect()
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// Why a request or a read failed.
#[derive(Clone, Copy)]
enum Failure {
    Http(kvik_http::Error),
    Cancelled,
}

impl Failure {
    /// Throw the record that the promise rejects with.
    fn throw(self, ctx: Ctx<'_>) -> kvik_core::engine::Thrown {
        match self {
            Self::Http(error) => reject(
                ctx,
                HttpError {
                    code: code(error),
                    message: error.to_string(),
                },
            ),
            Self::Cancelled => cancelled(ctx),
        }
    }
}

struct HttpError {
    code: &'static str,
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
