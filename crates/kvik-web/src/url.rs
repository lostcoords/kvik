//! The URL functions of `kvik:internal/web/native` for `URL` and `URLSearchParams`, on the WHATWG parser of the `url`
//! crate. The text that reaches them is well formed: the classes convert each argument as a `USVString` first.

use kvik_core::engine::{Array, Ctx, Function, IntoJs, Object, Thrown, Value};
use url::{Url, form_urlencoded, quirks};

use kvik_core::error::{ErrorClass, throw};

/// Add `parseUrl`, `updateUrl`, `parseQuery`, and `serializeQuery` to `object`, the export object of the native module.
pub(crate) fn add<'js>(ctx: Ctx<'js>, object: &Object<'js>) -> Result<(), Thrown> {
    object.set(
        "parseUrl",
        Function::new(ctx, "parseUrl", 2, |ctx, args| {
            let base = args.get::<Option<String>>(1)?;
            parse(&args.get::<String>(0)?, base.as_deref())
                .map(|url| Parts::of(&url))
                .into_js(ctx)
        })?,
    )?;
    object.set(
        "updateUrl",
        Function::new(ctx, "updateUrl", 3, |ctx, args| {
            let Ok(mut url) = Url::parse(&args.get::<String>(0)?) else {
                return Err(throw(ctx, ErrorClass::TypeError, "the href is not a valid URL"));
            };
            let component = args.get::<String>(1)?;
            match update(&mut url, &component, &args.get::<String>(2)?) {
                Some(changed) => changed.then(|| Parts::of(&url)).into_js(ctx),
                None => Err(throw(
                    ctx,
                    ErrorClass::TypeError,
                    &format!("the URL has no component '{component}'"),
                )),
            }
        })?,
    )?;
    object.set(
        "parseQuery",
        Function::new(ctx, "parseQuery", 1, |ctx, args| {
            let pairs = Array::new(ctx)?;
            for (index, (key, value)) in (0..).zip(form_urlencoded::parse(args.get::<String>(0)?.as_bytes())) {
                pairs.set(index, vec![key.into_owned(), value.into_owned()])?;
            }
            Ok(pairs.into_value())
        })?,
    )?;
    object.set(
        "serializeQuery",
        Function::new(ctx, "serializeQuery", 1, |ctx, args| {
            let pairs = args.get::<Array<'_>>(0)?;
            let mut serializer = form_urlencoded::Serializer::new(String::new());
            for index in 0..pairs.len() {
                let pair = pairs.get::<Array<'_>>(index)?;
                serializer.append_pair(&pair.get::<String>(0)?, &pair.get::<String>(1)?);
            }
            serializer.finish().into_js(ctx)
        })?,
    )
}

/// The URL of `input` against `base`, or `None` when `input` or `base` is not valid.
fn parse(input: &str, base: Option<&str>) -> Option<Url> {
    match base {
        Some(base) => Url::parse(base).ok()?.join(input).ok(),
        None => Url::parse(input).ok(),
    }
}

/// Run the setter of `component` with `value`. `Some(false)` means that the setter refuses the value, so the URL stays
/// as it was, and `None` means that `component` names no setter.
fn update(url: &mut Url, component: &str, value: &str) -> Option<bool> {
    let changed = match component {
        "protocol" => quirks::set_protocol(url, value).is_ok(),
        "username" => quirks::set_username(url, value).is_ok(),
        "password" => quirks::set_password(url, value).is_ok(),
        "host" => quirks::set_host(url, value).is_ok(),
        "hostname" => quirks::set_hostname(url, value).is_ok(),
        "port" => quirks::set_port(url, value).is_ok(),
        "pathname" => {
            quirks::set_pathname(url, value);
            true
        }
        "search" => {
            quirks::set_search(url, value);
            true
        }
        "hash" => {
            quirks::set_hash(url, value);
            true
        }
        _ => return None,
    };
    Some(changed)
}

/// The values of the getters of a `URL`.
struct Parts {
    href: String,
    origin: String,
    protocol: String,
    username: String,
    password: String,
    host: String,
    hostname: String,
    port: String,
    pathname: String,
    search: String,
    hash: String,
}

impl Parts {
    fn of(url: &Url) -> Self {
        Self {
            href: quirks::href(url).to_owned(),
            origin: quirks::origin(url),
            protocol: quirks::protocol(url).to_owned(),
            username: quirks::username(url).to_owned(),
            password: quirks::password(url).to_owned(),
            host: quirks::host(url).to_owned(),
            hostname: quirks::hostname(url).to_owned(),
            port: quirks::port(url).to_owned(),
            pathname: quirks::pathname(url).to_owned(),
            search: quirks::search(url).to_owned(),
            hash: quirks::hash(url).to_owned(),
        }
    }
}

impl<'js> IntoJs<'js> for Parts {
    fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>, Thrown> {
        let parts = Object::new(ctx)?;
        for (key, value) in [
            ("href", self.href),
            ("origin", self.origin),
            ("protocol", self.protocol),
            ("username", self.username),
            ("password", self.password),
            ("host", self.host),
            ("hostname", self.hostname),
            ("port", self.port),
            ("pathname", self.pathname),
            ("search", self.search),
            ("hash", self.hash),
        ] {
            parts.set(key, value)?;
        }
        Ok(parts.into_value())
    }
}
