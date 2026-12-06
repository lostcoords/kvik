//! The errors of the runtime, and the conversion of a thrown JavaScript value into a Rust value.

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Write};
use std::rc::Rc;

use kvik_engine::{Ctx, Function, Object, Str, Thrown, Value};

/// The failure of a call into the runtime.
#[derive(Debug)]
pub enum Error {
    /// The JavaScript threw, or the engine refused the operation.
    Script(ScriptError),

    /// The engine task has ended.
    Stopped,

    /// The engine task panicked. The text is the message of the panic.
    Panicked(String),
}

/// The level of an entry of `console`: `debug` for `console.log` and `console.debug`, and `info`,
/// `warn`, and `error` for the methods of those names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// `console.log` and `console.debug`.
    Debug,
    /// `console.info`.
    Info,
    /// `console.warn`.
    Warn,
    /// `console.error`.
    Error,
}

impl Level {
    /// The level of the name `name`, as the console module sends it.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warn" => Some(Self::Warn),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// Receives each entry of `console`: its level and its formatted text. An error gives its stack frames on more lines.
pub(crate) type ConsoleFunction = Rc<dyn Fn(Level, String)>;

/// Receives each fault: a throw that belongs to no call, such as a throw in a timer callback or a promise rejection
/// with no handler.
pub(crate) type FaultFunction = Rc<dyn Fn(ScriptError)>;

/// Where the runtime sends what it reports outside of a call. Without a function of the host, each report is a line on
/// stdout or stderr.
#[derive(Clone)]
pub struct Reporter {
    functions: Rc<RefCell<ReportFunctions>>,
}

impl fmt::Debug for Reporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reporter").finish_non_exhaustive()
    }
}

struct ReportFunctions {
    console: ConsoleFunction,
    fault: FaultFunction,
}

impl Reporter {
    pub(crate) fn new() -> Self {
        let functions = ReportFunctions {
            console: Rc::new(|level, text| {
                _ = match level {
                    Level::Debug | Level::Info => writeln!(io::stdout(), "{text}"),
                    Level::Warn | Level::Error => writeln!(io::stderr(), "{text}"),
                };
            }),
            fault: Rc::new(|fault| {
                _ = writeln!(io::stderr(), "{fault}");
            }),
        };
        Self {
            functions: Rc::new(RefCell::new(functions)),
        }
    }

    pub(crate) fn set_console(&self, console: ConsoleFunction) {
        self.functions.borrow_mut().console = console;
    }

    pub(crate) fn set_fault(&self, fault: FaultFunction) {
        self.functions.borrow_mut().fault = fault;
    }

    /// Send `text` at `level` to the console function.
    pub(crate) fn console(&self, level: Level, text: String) {
        let console = Rc::clone(&self.functions.borrow().console);
        console(level, text);
    }

    /// Send `fault` to the fault function.
    pub fn fault(&self, fault: ScriptError) {
        let report = Rc::clone(&self.functions.borrow().fault);
        report(fault);
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Script(error) => error.fmt(f),
            Self::Stopped => f.write_str("the JavaScript runtime has ended"),
            Self::Panicked(message) => write!(f, "the JavaScript runtime panicked: {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Script(error) => error.source(),
            Self::Stopped | Self::Panicked(_) => None,
        }
    }
}

/// A thrown JavaScript value, copied out of the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptError {
    /// The `name` of a thrown `Error`, for example `TypeError`. A throw of another value and a failure of the engine
    /// have no name.
    pub name: Option<String>,

    /// The `message` of a thrown `Error`, or the string form of another thrown value.
    pub message: String,

    /// The `stack` of a thrown `Error`. Each frame names its module, line, and column.
    pub stack: Option<String>,
}

impl ScriptError {
    /// Throw this error again in `ctx`: an error of the global class of its name, with its message and its stack. An
    /// error without a name, or with the name of no class, is an `Error`.
    pub fn rethrow(&self, ctx: Ctx<'_>) -> Thrown {
        let globals = ctx.globals();
        let class = self
            .name
            .as_deref()
            .and_then(|name| globals.get::<Function<'_>>(name).ok())
            .map_or_else(|| globals.get::<Function<'_>>("Error"), Ok);
        let built = class.and_then(|class| {
            let error = class.construct(&[kvik_engine::IntoJs::into_js(self.message.as_str(), ctx)?])?;
            if let (Some(stack), Some(object)) = (&self.stack, Object::from_value(error.clone())) {
                object.set("stack", stack.as_str())?;
            }
            Ok(error)
        });
        match built {
            Ok(error) => ctx.throw(error),
            Err(thrown) => thrown,
        }
    }

    /// Copy the thrown `value` out of the engine.
    pub fn from_value<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Self {
        let error = value.is_error().then(|| Object::from_value(value.clone())).flatten();
        match error {
            Some(error) if text_of(ctx, &error, "name").as_deref() == Some("SuppressedError") => {
                let part = |key: &str| {
                    if let Ok(value) = error.get::<Value<'js>>(key) {
                        return Self::from_value(ctx, &value).to_string();
                    }
                    drop(ctx.catch());
                    String::new()
                };
                Self {
                    name: Some("SuppressedError".to_owned()),
                    message: format!("{}\nThen a disposal threw: {}", part("suppressed"), part("error")),
                    stack: None,
                }
            }
            Some(error) => Self {
                name: text_of(ctx, &error, "name"),
                message: text_of(ctx, &error, "message").unwrap_or_default(),
                stack: text_of(ctx, &error, "stack").filter(|stack| !stack.trim().is_empty()),
            },
            None => Self {
                name: None,
                message: string_form(ctx, value),
                stack: None,
            },
        }
    }

    /// An error of the host that is no JavaScript throw, such as an engine that did not start.
    pub(crate) fn from_host(message: impl Into<String>) -> Self {
        Self {
            name: None,
            message: message.into(),
            stack: None,
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "{name}: ")?;
        }
        f.write_str(&self.message)?;
        if let Some(stack) = &self.stack {
            write!(f, "\n{}", stack.trim_end())?;
        }
        Ok(())
    }
}

impl std::error::Error for ScriptError {}

/// The text property `key` of a thrown `Error`. A getter that throws, or a value that is no string, gives no text.
fn text_of<'js>(ctx: Ctx<'js>, error: &Object<'js>, key: &str) -> Option<String> {
    error.get::<Option<String>>(key).unwrap_or_else(|_| {
        drop(ctx.catch());
        None
    })
}

/// The string form of a thrown value that is not an `Error`. A conversion that throws gives the type of the value.
fn string_form<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> String {
    if let Ok(text) = Str::of(value) {
        return text.to_string_lossy().into_owned();
    }
    drop(ctx.catch());
    format!("a thrown {}", value.type_of())
}

/// Turn the result of an engine call into a runtime result: take the exception of a throw. An interrupt, at the
/// shutdown of the runtime or at a deadline, becomes [`Error::Stopped`].
///
/// # Errors
///
/// Returns the throw of `result` as [`Error::Script`], or an interrupt as [`Error::Stopped`].
pub fn caught<T>(ctx: Ctx<'_>, result: Result<T, Thrown>) -> Result<T, Error> {
    result.map_err(|Thrown { .. }| error_of(ctx, &ctx.catch()))
}

/// The runtime error of the thrown `value`: [`Error::Stopped`] for the uncatchable throw of an interrupt.
pub(crate) fn error_of<'js>(ctx: Ctx<'js>, value: &Value<'js>) -> Error {
    if value.is_uncatchable() {
        Error::Stopped
    } else {
        Error::Script(ScriptError::from_value(ctx, value))
    }
}

/// Add the global `reportError(error)` of the web: it reports `error` as a fault without a throw.
pub(crate) fn install_report_error(ctx: Ctx<'_>, reporter: Reporter) -> Result<(), Thrown> {
    let report = Function::new(ctx, "reportError", 1, move |ctx, args| {
        reporter.fault(ScriptError::from_value(ctx, &args.value(0)));
        Ok(ctx.undefined())
    })?;
    ctx.globals().set("reportError", report)
}

/// The class of an error that a native throws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    /// `Error`.
    Error,
    /// `TypeError`.
    TypeError,
    /// `SyntaxError`.
    SyntaxError,
    /// `RangeError`.
    RangeError,
}

/// Throw a new error of `class` with `message`, which it keeps whole.
pub fn throw(ctx: Ctx<'_>, class: ErrorClass, message: &str) -> Thrown {
    match class {
        ErrorClass::Error => ctx.throw_error(message),
        ErrorClass::TypeError => ctx.throw_type_error(message),
        ErrorClass::SyntaxError => ctx.throw_syntax_error(message),
        ErrorClass::RangeError => ctx.throw_range_error(message),
    }
}
