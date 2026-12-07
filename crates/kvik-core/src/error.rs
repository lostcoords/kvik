//! The errors of the runtime, and the conversion of a thrown JavaScript value into a Rust value.

use std::cell::RefCell;
use std::fmt;
use std::io::{self, Write};
use std::rc::Rc;

use kvik_engine::{Ctx, Function, IntoJs, Object, Persistent, Str, Thrown, Value};

/// The failure of a call into the runtime.
#[derive(Debug)]
pub enum Error {
    /// The JavaScript threw, or the engine refused the operation.
    Script(ScriptError),

    /// The engine task has ended.
    Stopped,

    /// The event loop has nothing left to do, and the promise that the host waits for still waits: a top-level
    /// `await` that never settles.
    Unsettled,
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

/// The function that sees each fault before the fault function, as `process` of Node sees an uncaught exception: a
/// module such as `node:process` stores it with [`kvik_engine::Ctx::set_userdata`]. It takes the error, the origin
/// (`uncaughtException` or `unhandledRejection`), and the promise of an unhandled rejection. It returns when it handled
/// the fault, and throws the error to report when it did not, such as the error itself.
pub struct FaultHook(pub Persistent);

impl fmt::Debug for FaultHook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FaultHook").finish_non_exhaustive()
    }
}

/// Where a fault comes from, by the names of the origins of Node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// A throw of a callback, a tick, a job, or a listener that a native calls.
    Exception,
    /// A rejection with no handler, or the failure of the main module.
    Rejection,
}

/// Give `error`, of `origin`, to the [`FaultHook`]: `None` when it handled the fault, else the error to report. An
/// uncatchable error, which stops the JavaScript, goes to no hook.
pub(crate) fn offer<'js>(
    ctx: Ctx<'js>,
    error: Value<'js>,
    origin: Origin,
    promise: Option<&Value<'js>>,
) -> Option<Value<'js>> {
    let hook = ctx.userdata::<FaultHook>().filter(|_| !error.is_uncatchable());
    let Some(function) = hook.and_then(|hook| Function::from_value(hook.0.restore(ctx))) else {
        return Some(error);
    };
    let origin = match origin {
        Origin::Exception => "uncaughtException",
        Origin::Rejection => "unhandledRejection",
    };
    let called = origin
        .into_js(ctx)
        .and_then(|origin| function.call(&[error, origin, promise.cloned().unwrap_or(ctx.undefined())]));
    match called {
        Ok(_) => None,
        Err(Thrown { .. }) => Some(ctx.catch()),
    }
}

/// Report `error`, of `origin`: the [`FaultHook`] sees it first, and then the fault function of the host gets what the
/// hook did not handle.
pub(crate) fn report<'js>(ctx: Ctx<'js>, error: Value<'js>, origin: Origin, promise: Option<&Value<'js>>) {
    if let Some(error) = offer(ctx, error, origin, promise) {
        fault(ctx, &error);
    }
}

/// Give `error` to the fault function of the host, past the hook. An uncatchable error goes nowhere.
pub(crate) fn fault<'js>(ctx: Ctx<'js>, error: &Value<'js>) {
    if let Error::Script(error) = error_of(ctx, error)
        && let Some(reporter) = ctx.userdata::<Reporter>()
    {
        reporter.fault(error);
    }
}

/// Report `error`, a throw that no JavaScript caught, such as the throw of a listener that a native calls, as the
/// engine reports the throw of a callback.
pub fn report_uncaught<'js>(ctx: Ctx<'js>, error: Value<'js>) {
    report(ctx, error, Origin::Exception, None);
}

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
            Self::Unsettled => f.write_str("the promise never settled: the event loop has nothing left to do"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Script(error) => error.source(),
            Self::Stopped | Self::Unsettled => None,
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
                stack: text_of(ctx, &error, "stack").and_then(|stack| frames_of(&stack)),
            },
            None => Self {
                name: None,
                message: string_form(ctx, value),
                stack: None,
            },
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

/// The frames of `stack`, without the line of the name and the message before them, or `None` without a frame.
fn frames_of(stack: &str) -> Option<String> {
    let start = if stack.trim_start().starts_with("at ") {
        0
    } else {
        stack.find("\n    at ")? + 1
    };
    let frames = &stack[start..];
    (!frames.trim().is_empty()).then(|| frames.to_owned())
}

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

/// The getter of `Error.prototype.stack` that puts `Name: message` before the frames, as V8 does for Node, and the same
/// line for `Error.captureStackTrace`. QuickJS-NG keeps only the frames, so the getter adds the line when a program
/// reads the stack, and an error that nobody reads costs nothing more. A stack that a program sets is an own property,
/// as in Node.
const STACK_HEADER: &str = r#"(() => {
  const { get } = Object.getOwnPropertyDescriptor(Error.prototype, "stack");
  const frames = (stack) => typeof stack === "string" && (stack === "" || /^\s+at /.test(stack));
  const head = (error) => {
    const name = error.name === undefined ? "Error" : String(error.name);
    const message = error.message === undefined ? "" : String(error.message);
    return name === "" ? message : message === "" ? name : `${name}: ${message}`;
  };
  const withHead = (error, stack) => (stack === "" ? head(error) : `${head(error)}\n${stack}`);
  Object.defineProperty(Error.prototype, "stack", {
    configurable: true,
    get() {
      const stack = Reflect.apply(get, this, []);
      return frames(stack) ? withHead(this, stack) : stack;
    },
    set(value) {
      Object.defineProperty(this, "stack", { value, writable: true, enumerable: false, configurable: true });
    },
  });
  const capture = Error.captureStackTrace;
  Object.defineProperty(Error, "captureStackTrace", {
    writable: true,
    configurable: true,
    value: function captureStackTrace(target, ...rest) {
      Reflect.apply(capture, Error, [target, ...rest]);
      const stack = Object.getOwnPropertyDescriptor(target, "stack")?.value;
      if (frames(stack)) {
        Object.defineProperty(target, "stack", {
          value: withHead(target, stack), writable: true, enumerable: false, configurable: true,
        });
      }
    },
  });
})();"#;

/// Make `Error.prototype.stack` give the line of the name and the message before the frames.
pub(crate) fn install_stack_header(ctx: Ctx<'_>) -> Result<(), Thrown> {
    ctx.eval(STACK_HEADER, "kvik:internal/stack").map(drop)
}

/// Add the global `reportError(error)` of the web: it reports `error` as a fault without a throw.
pub(crate) fn install_report_error(ctx: Ctx<'_>) -> Result<(), Thrown> {
    let report = Function::new(ctx, "reportError", 1, |ctx, args| {
        report_uncaught(ctx, args.value(0));
        Ok(ctx.undefined())
    })?;
    ctx.globals().set("reportError", report)
}
