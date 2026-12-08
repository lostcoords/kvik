//! The event loop of Node, as queues that the host turns.
//!
//! The engine runs no thread and waits for nothing: it keeps the queues, and [`Engine::turn`] runs one iteration of
//! the loop without blocking. The host sleeps between turns, until the deadline of [`Turn::Wait`] or until the waker
//! of [`Engine::set_waker`] fires. Everything runs on the thread of the engine; only a [`Completion`] and the waker cross
//! threads, so a blocking thread sends its result straight to the loop.
//!
//! - A **macrotask** is a callback that the loop calls: a timer, a completion, an immediate. After each one, a
//!   **checkpoint** runs: while a tick or a job waits, run every tick, then run every job of the
//!   engine. When both are empty, the loop reports the promises that are still rejected with no handler. Only the
//!   outermost entry into JavaScript runs a checkpoint, so native code that calls back into JavaScript never sees the
//!   jobs of the script run under it.
//! - A **tick** is a callback of `process.nextTick` ([`Ctx::next_tick`]). The ticks run before the jobs, as in Node,
//!   and a tick that a tick queues runs in the same drain. The top level of an ES module runs inside a job
//!   ([`Ctx::run_main`]), so its promises run before its ticks.
//! - A **turn** runs the phases of Node in order: the timers that are due, the completions, and the immediates that
//!   were queued before the phase began.
//! - A **handle** keeps the loop alive: a timer, an immediate, or a [`Hold`] that the host owns for a socket, a child
//!   process, or a terminal. One that was unreferenced does not. A completion holds one until it runs.
//!
//! An exception that no JavaScript catches goes to the hook of [`Engine::set_uncaught`], and the host decides: Node
//! prints it and exits.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::convert::{FromJs, IntoJs};
use crate::ctx::Ctx;
use crate::engine::Engine;
use crate::error::Result;
use crate::function::Function;
use crate::hooks::JobResult;
use crate::persistent::Persistent;
use crate::value::Value;

/// The hook of an exception that no JavaScript catches.
type UncaughtFn = dyn for<'v> Fn(Ctx<'v>, Value<'v>);

/// The hook of a promise that is rejected with no handler, with the promise and the reason.
type UnhandledFn = dyn for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>) -> Result<()>;

/// The closure of a completion, which waits for its value on the thread of the engine.
type Finish = Box<dyn for<'v> FnOnce(Ctx<'v>, Box<dyn Any + Send>) -> Result<()>>;

/// The end of a completion that the inbox keeps: its id, and its value, or `None` when it dropped.
type End = (u64, Option<Box<dyn Any + Send>>);

/// A completion that waits: its closure, the hold that keeps the loop alive for it, and the async context of the start
/// of its work.
type Waiting = (Finish, Hold, Option<Persistent>);

/// The host's wake, which any thread calls.
type Waker = Arc<dyn Fn() + Send + Sync>;

/// What a [`Engine::turn`] leaves to the host.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Nothing keeps the loop alive: no timer, no hold, and no queued work. The host ends the loop.
    Done,
    /// Work waits in a queue: an immediate or a completion. The host turns again and does not sleep.
    Ready,
    /// The loop is alive and idle. The host sleeps until the deadline of the next timer, and with `None` until the
    /// waker fires, and then turns again.
    Wait(Option<Instant>),
}

/// What the completions send from any thread: the value of each completion, or `None` for one that dropped, by its id.
#[derive(Default)]
struct Inbox {
    done: Mutex<VecDeque<End>>,
    waker: Mutex<Option<Waker>>,
}

impl Inbox {
    fn wake(&self) {
        let waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(waker) = waker {
            waker();
        }
    }

    /// Send the end of the completion `id`, and wake the host when the inbox was empty: a host that wakes takes all of
    /// it. The end of a gone engine drops with the inbox.
    fn send(&self, id: u64, value: Option<Box<dyn Any + Send>>) {
        let first = {
            let mut done = self.done.lock().unwrap_or_else(PoisonError::into_inner);
            done.push_back((id, value));
            done.len() == 1
        };
        if first {
            self.wake();
        }
    }

    fn take(&self) -> VecDeque<End> {
        std::mem::take(&mut *self.done.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn is_empty(&self) -> bool {
        self.done.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }
}

/// What the holds and the completions share with the loop: the holds live outside the borrow of the engine, in the
/// futures of the host, and the completions wait in `pending` on the thread of the engine.
#[derive(Default)]
struct Queue {
    inbox: Arc<Inbox>,
    /// The completions that wait, by id.
    pending: RefCell<HashMap<u64, Waiting>>,
    next_id: Cell<u64>,
    /// How many holds are referenced.
    holds: Cell<usize>,
}

impl Queue {
    /// Count one less referenced hold, and wake the host after the last one: the loop can end.
    fn release(&self) {
        self.holds.set(self.holds.get() - 1);
        if self.holds.get() == 0 {
            self.inbox.wake();
        }
    }
}

/// A handle that keeps the loop alive until it drops: for a socket, a child process, or a terminal that the host owns.
#[must_use = "a hold that drops at once keeps nothing alive"]
pub struct Hold {
    queue: Rc<Queue>,
    refed: bool,
}

impl Hold {
    /// Make the hold keep the loop alive again, as `ref` does in Node.
    pub fn reference(&mut self) {
        if !self.refed {
            self.refed = true;
            self.queue.holds.set(self.queue.holds.get() + 1);
        }
    }

    /// Let the loop end while the hold lives, as `unref` does in Node.
    pub fn unreference(&mut self) {
        if self.refed {
            self.refed = false;
            self.queue.release();
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.refed {
            self.queue.release();
        }
    }
}

impl fmt::Debug for Hold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hold")
            .field("refed", &self.refed)
            .finish_non_exhaustive()
    }
}

/// The way back of work that runs outside the engine, on any thread: a closure waits on the thread of the engine for a
/// value of type `T`, and the loop stays alive until the value comes. [`Ctx::completion`] makes it. A completion that
/// drops without [`complete`](Self::complete) cancels the closure.
#[must_use = "a completion that drops cancels its closure"]
pub struct Completion<T> {
    id: u64,
    inbox: Option<Arc<Inbox>>,
    value: PhantomData<fn(T)>,
}

/// The id of a [`Completion`], for [`Ctx::reference_completion`] while the completion is away on another thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompletionId(u64);

impl<T: Send + 'static> Completion<T> {
    /// The id of the completion.
    pub fn id(&self) -> CompletionId {
        CompletionId(self.id)
    }

    /// Give `value` to the closure, which runs in the next turn as a macrotask. Nothing runs when the engine is gone.
    pub fn complete(mut self, value: T) {
        if let Some(inbox) = self.inbox.take() {
            inbox.send(self.id, Some(Box::new(value)));
        }
    }
}

impl<T> Drop for Completion<T> {
    fn drop(&mut self) {
        if let Some(inbox) = self.inbox.take() {
            inbox.send(self.id, None);
        }
    }
}

impl<T> fmt::Debug for Completion<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Completion")
            .field("id", &self.id)
            .field("pending", &self.inbox.is_some())
            .finish_non_exhaustive()
    }
}

/// The id of a timer, which JavaScript holds as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

/// The id of an immediate, which JavaScript holds as a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImmediateId(u64);

/// Convert an id to a JavaScript number and back: a whole number below 2^53.
macro_rules! id_number {
    ($($id:ident),*) => {$(
        impl<'js> IntoJs<'js> for $id {
            fn into_js(self, ctx: Ctx<'js>) -> Result<Value<'js>> {
                self.0.into_js(ctx)
            }
        }

        impl<'js> FromJs<'js> for $id {
            fn from_js(value: &Value<'js>) -> Result<Self> {
                u64::from_js(value).map(Self)
            }
        }
    )*};
}

id_number!(TimerId, ImmediateId);

/// A timer that waits or runs.
struct Timer {
    callback: Persistent,
    /// The async context of the set, which each run of the callback sees.
    context: Option<Persistent>,
    delay: Duration,
    repeat: bool,
    /// The last arming of the timer, which orders timers of one deadline as Node does: by the time of their arming.
    seq: u64,
    deadline: Instant,
}

/// The clock of the timers, which the host sets with [`Engine::set_clock`].
#[derive(Clone, Copy)]
struct Clock(fn() -> Instant);

impl Default for Clock {
    fn default() -> Self {
        Self(Instant::now)
    }
}

/// The timers: the table of the timers themselves, and their deadlines in order, by deadline and then by arming.
#[derive(Default)]
struct Timers {
    entries: HashMap<u64, Timer>,
    queue: BTreeMap<(Instant, u64), u64>,
    /// The timers that do not keep the loop alive, as `unref` makes them in Node.
    unreferenced: HashSet<u64>,
    next_id: u64,
    next_seq: u64,
    clock: Clock,
}

impl Timers {
    fn now(&self) -> Instant {
        (self.clock.0)()
    }

    fn insert(&mut self, callback: Persistent, context: Option<Persistent>, delay: Duration, repeat: bool) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let timer = Timer {
            callback,
            context,
            delay,
            repeat,
            seq: 0,
            deadline: self.now(),
        };
        self.entries.insert(id, timer);
        self.arm(id);
        id
    }

    /// Start the delay of the timer `id` now.
    fn arm(&mut self, id: u64) {
        let now = self.now();
        let Some(timer) = self.entries.get_mut(&id) else {
            return;
        };
        self.queue.remove(&(timer.deadline, timer.seq));
        self.next_seq += 1;
        timer.seq = self.next_seq;
        timer.deadline = now + timer.delay;
        self.queue.insert((timer.deadline, timer.seq), id);
    }

    fn remove(&mut self, id: u64) -> Option<Timer> {
        let timer = self.entries.remove(&id)?;
        self.queue.remove(&(timer.deadline, timer.seq));
        self.unreferenced.remove(&id);
        Some(timer)
    }

    /// Take the timers that are due at `now`, in the order of their deadlines.
    fn take_due(&mut self, now: Instant) -> Vec<u64> {
        let mut due = Vec::new();
        while let Some(entry) = self.queue.first_entry()
            && entry.key().0 <= now
        {
            due.push(entry.remove());
        }
        due
    }

    /// The timer `id` ran its callback: a repeating timer waits again, and any other leaves the table, which this gives
    /// back. A timer that the callback cleared is gone already.
    fn finish(&mut self, id: u64) -> Option<Timer> {
        let timer = self.entries.get(&id)?;
        if timer.repeat {
            self.arm(id);
            None
        } else {
            self.remove(id)
        }
    }
}

/// The immediates that wait, by the order in which they were set.
#[derive(Default)]
struct Immediates {
    next: u64,
    /// Each callback with the async context of its set.
    queue: BTreeMap<u64, (Persistent, Option<Persistent>)>,
    /// The immediates that do not keep the loop alive, as `unref` makes them in Node.
    unreferenced: HashSet<u64>,
}

/// A promise that was rejected with no handler, and has none yet.
struct Rejection {
    promise: Persistent,
    reason: Persistent,
}

/// The state of the event loop, in the shared state of the runtime.
#[derive(Default)]
pub(crate) struct EventLoop {
    queue: Rc<Queue>,
    /// How many entries into JavaScript are open. Only the exit of the last one runs a checkpoint.
    depth: Cell<u32>,
    /// The ticks, each with the async context of its queue.
    ticks: RefCell<VecDeque<(Persistent, Option<Persistent>)>>,
    /// The async context of the running code: see [`Ctx::async_context`].
    context: RefCell<Option<Persistent>>,
    uncaught: RefCell<Option<Rc<UncaughtFn>>>,
    unhandled: RefCell<Option<Rc<UnhandledFn>>>,
    timers: RefCell<Timers>,
    immediates: RefCell<Immediates>,
    rejections: RefCell<Vec<Rejection>>,
}

impl EventLoop {
    /// Keep the rejection of `promise` until the checkpoint reports it, and forget it when a handler comes first.
    pub(crate) fn track_rejection(&self, promise: &Value<'_>, reason: &Value<'_>, handled: bool) {
        if handled {
            let forgotten = {
                let mut rejections = self.rejections.borrow_mut();
                let position = rejections.iter().position(|kept| kept.promise.is(promise));
                position.map(|position| rejections.remove(position))
            };
            drop(forgotten);
        } else {
            self.rejections.borrow_mut().push(Rejection {
                promise: Persistent::save(promise),
                reason: Persistent::save(reason),
            });
        }
    }

    /// Drop everything that the loop keeps, while the runtime is alive: a persistent freed after the runtime frees
    /// nothing. Each queue leaves its borrow before its entries drop, because a finalizer can run.
    pub(crate) fn clear(&self) {
        let kept = (
            self.queue.inbox.take(),
            self.queue.pending.take(),
            self.queue
                .inbox
                .waker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
            self.timers.take(),
            self.immediates.take(),
            self.rejections.take(),
            self.ticks.take(),
            self.context.take(),
        );
        drop(kept);
    }

    /// What the host does after a turn.
    fn status(&self) -> Turn {
        if !self.queue.inbox.is_empty() {
            return Turn::Ready;
        }
        let timers = self.timers.borrow();
        let immediates = self.immediates.borrow();
        if timers.entries.len() == timers.unreferenced.len()
            && immediates.queue.len() == immediates.unreferenced.len()
            && self.queue.holds.get() == 0
        {
            return Turn::Done;
        }
        if !immediates.queue.is_empty() {
            return Turn::Ready;
        }
        Turn::Wait(timers.queue.first_key_value().map(|(&(deadline, _), _)| deadline))
    }
}

/// The event loop of the engine of `ctx`.
fn state(ctx: Ctx<'_>) -> &EventLoop {
    &ctx.shared().event_loop
}

/// Run the ticks and the jobs until none is left, and then report the unhandled rejections, and run what the report
/// started. A job that enters an async context leaves it at its end.
fn checkpoint(ctx: Ctx<'_>) {
    let state = state(ctx);
    let outer = captured(ctx);
    state.depth.set(state.depth.get() + 1);
    loop {
        loop {
            let tick = state.ticks.borrow_mut().pop_front();
            let Some((tick, context)) = tick else {
                break;
            };
            let function = Function::from_value_unchecked(tick.restore(ctx));
            drop(tick);
            if in_context(ctx, context, || function.call(&[])).is_err() {
                report_uncaught(ctx, ctx.catch());
            }
        }
        loop {
            let result = ctx.run_job();
            let entered = state.context.replace(outer.clone());
            drop(entered);
            match result {
                JobResult::Idle => break,
                JobResult::Ran => {}
                JobResult::Threw(error) => report_uncaught(ctx, error),
            }
        }
        if state.ticks.borrow().is_empty() && !report_rejections(ctx) {
            break;
        }
    }
    state.depth.set(state.depth.get() - 1);
}

/// Report each rejection that is still unhandled to the hook of the host, and say whether there was any.
fn report_rejections(ctx: Ctx<'_>) -> bool {
    let state = state(ctx);
    let rejections = state.rejections.take();
    if rejections.is_empty() {
        return false;
    }
    let hook = state.unhandled.borrow().clone();
    for rejection in rejections {
        if let Some(hook) = &hook
            && hook(ctx, &rejection.promise.restore(ctx), &rejection.reason.restore(ctx)).is_err()
        {
            report_uncaught(ctx, ctx.catch());
        }
    }
    true
}

/// Give `error` to the hook of the host, or drop it when it has none.
fn report_uncaught<'v>(ctx: Ctx<'v>, error: Value<'v>) {
    let hook = state(ctx).uncaught.borrow().clone();
    if let Some(hook) = hook {
        hook(ctx, error);
    }
}

/// Run `f`, a callback of the loop, as a macrotask: its throw goes to the hook of [`Engine::set_uncaught`] before the
/// checkpoint, as Node reports an uncaught exception.
fn callback(ctx: Ctx<'_>, context: Option<Persistent>, f: impl FnOnce() -> Result<()>) {
    ctx.macrotask(|| {
        if in_context(ctx, context, f).is_err() {
            report_uncaught(ctx, ctx.catch());
        }
    });
}

/// The async context of now, for a callback that is set now.
fn captured(ctx: Ctx<'_>) -> Option<Persistent> {
    state(ctx).context.borrow().clone()
}

/// Run `f` in the async context `context`, and come back to the context before it.
fn in_context<R>(ctx: Ctx<'_>, context: Option<Persistent>, f: impl FnOnce() -> R) -> R {
    let state = state(ctx);
    let previous = state.context.replace(context);
    let result = f();
    drop(state.context.replace(previous));
    result
}

/// Run each timer that is due.
fn run_timers(ctx: Ctx<'_>) {
    let state = state(ctx);
    let due = {
        let mut timers = state.timers.borrow_mut();
        let now = timers.now();
        timers.take_due(now)
    };
    for id in due {
        let timer = state
            .timers
            .borrow()
            .entries
            .get(&id)
            .map(|timer| (timer.callback.restore(ctx), timer.context.clone()));
        let Some((function, context)) = timer else {
            continue;
        };
        callback(ctx, context, || {
            let result = Function::from_value_unchecked(function).call(&[]).map(drop);
            let finished = state.timers.borrow_mut().finish(id);
            drop(finished);
            result
        });
    }
}

/// Run the closure of each completion that came, and drop the closure of each one that dropped.
fn run_completions(ctx: Ctx<'_>) {
    let queue = &state(ctx).queue;
    for (id, value) in queue.inbox.take() {
        let entry = queue.pending.borrow_mut().remove(&id);
        let Some((finish, hold, context)) = entry else {
            continue;
        };
        if let Some(value) = value {
            callback(ctx, context, || finish(ctx, value));
        } else {
            drop(finish);
        }
        drop(hold);
    }
}

/// Run each immediate that waited when the phase began.
fn run_immediates(ctx: Ctx<'_>) {
    let state = state(ctx);
    let barrier = state.immediates.borrow().next;
    loop {
        let kept = {
            let immediates = &mut *state.immediates.borrow_mut();
            let Some(entry) = immediates.queue.first_entry() else {
                return;
            };
            if *entry.key() >= barrier {
                return;
            }
            immediates.unreferenced.remove(entry.key());
            entry.remove()
        };
        let (kept, context) = kept;
        let function = Function::from_value_unchecked(kept.restore(ctx));
        drop(kept);
        callback(ctx, context, || function.call(&[]).map(drop));
    }
}

impl Engine {
    /// Run one iteration of the loop without blocking, with the phases of Node: the timers that are due, the
    /// completions, and the immediates that were queued before the phase began. Each callback is a macrotask with a
    /// checkpoint after it. A timer or a completion that a callback adds waits for the next turn, and so does the
    /// immediate that an immediate adds. A loop that nothing keeps alive runs nothing, as `uv_run` of libuv 1.45 and
    /// later checks before and after the timers: an unreferenced timer or immediate does not run then.
    ///
    /// Call it from the host, outside JavaScript.
    pub fn turn(&self) -> Turn {
        let ctx = self.ctx();
        if state(ctx).status() == Turn::Done {
            return Turn::Done;
        }
        run_timers(ctx);
        if state(ctx).status() == Turn::Done {
            return Turn::Done;
        }
        run_completions(ctx);
        run_immediates(ctx);
        state(ctx).status()
    }

    /// Call `f` for an exception that no JavaScript catches: a macrotask, a tick, or a job that threw, or the main
    /// module that failed. Without a hook, the loop drops the exception and goes on. A later call replaces `f`.
    pub fn set_uncaught<F>(&self, f: F)
    where
        F: for<'v> Fn(Ctx<'v>, Value<'v>) + 'static,
    {
        *state(self.ctx()).uncaught.borrow_mut() = Some(Rc::new(f));
    }

    /// Call `f` with the promise and the reason of each promise that is rejected and has no handler after a
    /// checkpoint: the ticks and the jobs have run, and a handler that came in them counts. An `Err` of `f` goes to
    /// [`Engine::set_uncaught`]. Without a hook, the loop forgets the rejection. A later call replaces `f`.
    pub fn set_unhandled<F>(&self, f: F)
    where
        F: for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>) -> Result<()> + 'static,
    {
        *state(self.ctx()).unhandled.borrow_mut() = Some(Rc::new(f));
    }

    /// Read the time of the timers from `clock`, such as the clock of the runtime of the host, which a test can pause.
    /// The default is [`Instant::now`]. Set it before the first timer: a timer keeps the deadline of the clock that
    /// armed it.
    pub fn set_clock(&self, clock: fn() -> Instant) {
        state(self.ctx()).timers.borrow_mut().clock = Clock(clock);
    }

    /// Call `waker` when a completion finds the inbox empty, and when the last referenced [`Hold`] drops or
    /// unreferences: the host makes its wait end, and turns the loop. A completion calls it from its own thread. A wake that comes while the host is not
    /// waiting must not be lost, as with a permit of `tokio::sync::Notify`. A later call replaces `waker`.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        let mut slot = state(self.ctx())
            .queue
            .inbox
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *slot = Some(Arc::new(waker));
    }
}

impl<'js> Ctx<'js> {
    /// A new referenced hold of the loop: the loop stays alive until the hold drops or [`Hold::unreference`]
    /// unreferences it.
    pub fn hold(self) -> Hold {
        let queue = Rc::clone(&state(self).queue);
        queue.holds.set(queue.holds.get() + 1);
        Hold { queue, refed: true }
    }

    /// A [`Completion`] for work outside the engine, such as a future or a blocking thread: when the work calls
    /// [`Completion::complete`] with a `T`, `finish` runs with it as a macrotask. `finish` keeps the resolvers of a
    /// promise in [`Persistent`]s. The loop stays alive until the completion completes or drops.
    pub fn completion<T: Send + 'static>(
        self,
        finish: impl for<'v> FnOnce(Ctx<'v>, T) -> Result<()> + 'static,
    ) -> Completion<T> {
        let queue = &state(self).queue;
        let id = queue.next_id.get() + 1;
        queue.next_id.set(id);
        let finish: Finish = Box::new(move |ctx, value| match value.downcast::<T>() {
            Ok(value) => finish(ctx, *value),
            Err(_) => unreachable!("a completion sends the value of its type"),
        });
        queue
            .pending
            .borrow_mut()
            .insert(id, (finish, self.hold(), captured(self)));
        Completion {
            id,
            inbox: Some(Arc::clone(&queue.inbox)),
            value: PhantomData,
        }
    }

    /// Make the completion `id` keep the loop alive or not, as `ref` and `unref` of a child process of Node do. A
    /// completion that came or dropped does nothing.
    pub fn reference_completion(self, id: CompletionId, referenced: bool) {
        if let Some((_, hold, _)) = state(self).queue.pending.borrow_mut().get_mut(&id.0) {
            if referenced {
                hold.reference();
            } else {
                hold.unreference();
            }
        }
    }

    /// Whether something keeps the loop alive: a timer, a referenced hold, a completion, or an immediate, as
    /// `uv_loop_alive` of Node says after `beforeExit`.
    pub fn loop_alive(self) -> bool {
        state(self).status() != Turn::Done
    }

    /// Call `callback` with no argument in the next checkpoint, before the jobs, as `process.nextTick` does.
    pub fn next_tick(self, callback: &Function<'js>) {
        let tick = (Persistent::save(callback), captured(self));
        state(self).ticks.borrow_mut().push_back(tick);
    }

    /// The async context of the running code, which `node:async_hooks` keeps. A timer, an immediate, a tick, and a
    /// completion take the context of their set, and their callback runs in it. A job runs in no context: the engine
    /// cannot tell the context of the code that awaits.
    pub fn async_context(self) -> Option<Value<'js>> {
        state(self)
            .context
            .borrow()
            .as_ref()
            .map(|context| context.restore(self))
    }

    /// Make `context` the async context of the running code, until the callback around it ends.
    pub fn set_async_context(self, context: Option<&Value<'js>>) {
        let replaced = state(self).context.replace(context.map(Persistent::save));
        drop(replaced);
    }

    /// Run `f`, a call of JavaScript from the host, as a macrotask, and give its result: the exit runs the checkpoint
    /// when `f` is not inside another macrotask. The entry point of a CJS module is one. An `Err` of `f` leaves its
    /// exception for the caller to take.
    pub fn macrotask<R>(self, f: impl FnOnce() -> R) -> R {
        let state = state(self);
        state.depth.set(state.depth.get() + 1);
        let result = f();
        state.depth.set(state.depth.get() - 1);
        if state.depth.get() == 0 {
            checkpoint(self);
        }
        result
    }

    /// Start the ES module `name` as the main module ([`Ctx::import_main`]) in a job, inside a macrotask. The import
    /// of the host evaluates the top level of the module at once, so a job gives it Node's place: the checkpoint runs
    /// the top level in the drain of the jobs, and the promises of the module run before its ticks. A failure to load
    /// or to run the module goes to the hook of [`Engine::set_uncaught`], and not to the unhandled rejections.
    ///
    /// Call it from the host, outside JavaScript, so the checkpoint runs before it returns.
    pub fn run_main(self, name: &str) {
        let name = name.to_owned();
        callback(self, None, || {
            let start = Function::new(self, "runMain", 0, move |ctx, _args| {
                let promise = ctx.import_main(&name)?;
                let promise = crate::Promise::from_value(promise)
                    .ok_or_else(|| ctx.throw_type_error("the import of the main module gave no promise"))?;
                let fulfilled = Function::new(ctx, "", 1, |ctx, _args| Ok(ctx.undefined()))?;
                let rejected = Function::new(ctx, "", 1, |ctx, args| {
                    report_uncaught(ctx, args.value(0));
                    Ok(ctx.undefined())
                })?;
                promise.then(&fulfilled, &rejected)?;
                Ok(ctx.undefined())
            })?;
            self.enqueue_job(&start)
        });
    }

    /// Call `callback` with no argument after `delay`, as a macrotask in the timers phase. The caller clamps the
    /// delay as its API says, as Node does: a delay that overflows the clock panics.
    pub fn start_timer(self, callback: &Function<'js>, delay: Duration) -> TimerId {
        TimerId(
            state(self)
                .timers
                .borrow_mut()
                .insert(Persistent::save(callback), captured(self), delay, false),
        )
    }

    /// Call `callback` with no argument every `delay`, as [`Ctx::start_timer`] does once.
    pub fn start_interval(self, callback: &Function<'js>, delay: Duration) -> TimerId {
        TimerId(
            state(self)
                .timers
                .borrow_mut()
                .insert(Persistent::save(callback), captured(self), delay, true),
        )
    }

    /// Cancel the timer `id`. A timer that ran or was cleared before does nothing.
    pub fn clear_timer(self, id: TimerId) {
        let removed = state(self).timers.borrow_mut().remove(id.0);
        drop(removed);
    }

    /// Call `callback` with no argument as a macrotask in the immediates phase of the next turn that has not
    /// begun, after the completions.
    pub fn set_immediate(self, callback: &Function<'js>) -> ImmediateId {
        let callback = (Persistent::save(callback), captured(self));
        let mut immediates = state(self).immediates.borrow_mut();
        let id = immediates.next;
        immediates.next += 1;
        immediates.queue.insert(id, callback);
        ImmediateId(id)
    }

    /// Cancel the immediate `id`. An immediate that ran or was cleared before does nothing.
    pub fn clear_immediate(self, id: ImmediateId) {
        let mut immediates = state(self).immediates.borrow_mut();
        immediates.unreferenced.remove(&id.0);
        let removed = immediates.queue.remove(&id.0);
        drop(immediates);
        drop(removed);
    }

    /// Make the timer `id` keep the loop alive or not, as `ref` and `unref` of Node do. A timer that ran or was
    /// cleared does nothing.
    pub fn reference_timer(self, id: TimerId, referenced: bool) {
        let mut timers = state(self).timers.borrow_mut();
        if referenced {
            timers.unreferenced.remove(&id.0);
        } else if timers.entries.contains_key(&id.0) {
            timers.unreferenced.insert(id.0);
        }
    }

    /// Make the immediate `id` keep the loop alive or not, as [`Ctx::reference_timer`] does for a timer.
    pub fn reference_immediate(self, id: ImmediateId, referenced: bool) {
        let mut immediates = state(self).immediates.borrow_mut();
        if referenced {
            immediates.unreferenced.remove(&id.0);
        } else if immediates.queue.contains_key(&id.0) {
            immediates.unreferenced.insert(id.0);
        }
    }
}
