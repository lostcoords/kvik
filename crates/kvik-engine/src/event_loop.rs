//! The event loop of Node, as queues that the host turns.
//!
//! The engine runs no thread and waits for nothing: it keeps the queues, and [`Engine::turn`] runs one iteration of
//! the loop without blocking. The host sleeps between turns, until the deadline of [`Turn::Wait`] or until the waker
//! of [`Engine::set_waker`] fires, and waits as its runtime does.
//!
//! - A **macrotask** is a callback that the loop calls: a timer, an immediate, a task, a close callback. After each
//!   one, a **checkpoint** runs: while a tick was requested or a job waits, call the tick hook, then run every job of
//!   the engine. When both are empty, the loop reports the promises that are still rejected with no handler. Only the
//!   outermost entry into JavaScript runs a checkpoint, so native code that calls back into JavaScript never sees the
//!   jobs of the script run under it.
//! - The **tick hook** is a JavaScript function that runs the `process.nextTick` queue. JavaScript asks for it with
//!   [`Ctx::request_ticks`]. A tick that was requested runs before the jobs, as in Node. The top level of an ES module
//!   runs inside a job ([`Ctx::run_main`]), so its promises run before its ticks.
//! - A **turn** runs the phases of Node in order: the timers that are due, the posted and queued tasks, the
//!   immediates that were queued before the phase began, and the close callbacks.
//! - A **handle** keeps the loop alive: a timer, or a [`Hold`] that the host owns for a socket, a child process, or a
//!   server. A timer or a hold that was unreferenced does not. Queued work keeps the loop alive until it ran.
//! - Another thread talks to the loop with a [`Poster`], or with a [`Completion`] that carries the result of its work
//!   back to a closure that holds JavaScript values.
//!
//! An exception that no JavaScript catches goes to the hook of [`Engine::set_uncaught`], and the host decides: Node
//! prints it and exits, so the host calls [`Ctx::stop_loop`]. The CJS entry point is a macrotask:
//! [`Ctx::macrotask`] around the evaluation of its script.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::convert::{FromJs, IntoJs};
use crate::ctx::Ctx;
use crate::engine::Engine;
use crate::error::Result;
use crate::function::Function;
use crate::hooks::JobResult;
use crate::object::Object;
use crate::persistent::Persistent;
use crate::value::Value;

/// The hook of an exception that no JavaScript catches.
type UncaughtFn = dyn for<'v> Fn(Ctx<'v>, Value<'v>);

/// The hook of a promise that is rejected with no handler, with the promise and the reason.
type UnhandledFn = dyn for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>) -> Result<()>;

/// A callback of the engine thread.
type Task = Box<dyn for<'v> FnOnce(Ctx<'v>) -> Result<()>>;

/// A callback that another thread posts.
type PostedTask = Box<dyn for<'v> FnOnce(Ctx<'v>) -> Result<()> + Send>;

/// The function that wakes the host.
type Waker = Arc<dyn Fn() + Send + Sync>;

/// What a [`Engine::turn`] leaves to the host.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Nothing keeps the loop alive: no referenced timer, no hold, and no queued work. The host ends the loop.
    Done,
    /// Work waits in a queue: an immediate, a task, a close callback, or a post. The host turns again and does not
    /// sleep.
    Ready,
    /// The loop is alive and idle. The host sleeps until the deadline of the next timer, and with `None` until the
    /// waker fires, and then turns again. The next timer can be an unreferenced one: it still fires while the loop
    /// is alive.
    Wait(Option<Instant>),
}

/// What other threads share with the loop: the posted tasks, the waker, and the count of the holds. One lock guards
/// them all, so the loop reads the queue and the holds at one time: a worker that posts and then drops its hold cannot
/// fall between the two reads.
#[derive(Default)]
struct Inbox {
    queue: Mutex<Queue>,
}

/// The state of the inbox that its lock guards.
#[derive(Default)]
struct Queue {
    tasks: Vec<PostedTask>,
    waker: Option<Waker>,
    /// How many holds are referenced.
    holds: usize,
    /// The engine is gone: a post is refused.
    closed: bool,
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue `task`, and wake the host when the queue was empty: a host that wakes drains all of it. A refused task
    /// drops after the lock is released, because a task can own a [`Hold`], whose drop takes the lock.
    fn post(&self, task: PostedTask) -> bool {
        let waker = {
            let mut queue = self.lock();
            if queue.closed {
                return false;
            }
            let first = queue.tasks.is_empty();
            queue.tasks.push(task);
            if first { queue.waker.clone() } else { None }
        };
        if let Some(waker) = waker {
            waker();
        }
        true
    }

    /// Count one more referenced hold.
    fn acquire(&self) {
        self.lock().holds += 1;
    }

    /// Count one less referenced hold, and wake the host after the last one: the loop can end.
    fn release(&self) {
        let waker = {
            let mut queue = self.lock();
            queue.holds -= 1;
            if queue.holds == 0 { queue.waker.clone() } else { None }
        };
        if let Some(waker) = waker {
            waker();
        }
    }

    fn take(&self) -> Vec<PostedTask> {
        std::mem::take(&mut self.lock().tasks)
    }

    /// Refuse each later post, and give back the tasks that wait and the waker, which drop after the lock: a waker
    /// that a handle holds would keep its own inbox alive.
    fn close(&self) -> (Vec<PostedTask>, Option<Waker>) {
        let mut queue = self.lock();
        queue.closed = true;
        (std::mem::take(&mut queue.tasks), queue.waker.take())
    }
}

/// The handle that other threads post tasks with. It is `Send`, `Sync`, and `Clone`.
#[derive(Clone)]
pub struct Poster {
    inbox: Arc<Inbox>,
}

impl Poster {
    /// Queue `task` to run on the engine thread, in the next turn, as a macrotask. It runs with the other tasks
    /// that wait, in the order of the posts. The first post after the host drained the queue fires the waker.
    ///
    /// The task gives no value to its poster: to settle a promise, keep its resolvers in a [`Completion`].
    ///
    /// Returns `false`, and drops `task`, when the engine is gone.
    pub fn post(&self, task: impl for<'v> FnOnce(Ctx<'v>) -> Result<()> + Send + 'static) -> bool {
        self.inbox.post(Box::new(task))
    }
}

impl fmt::Debug for Poster {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Poster").finish_non_exhaustive()
    }
}

/// A handle that keeps the loop alive until it drops: for a socket, a child process, or a server that the host owns.
/// It is `Send`: a worker thread can carry it and drop it at the end of its work.
#[must_use = "a hold that drops at once keeps nothing alive"]
pub struct Hold {
    inbox: Arc<Inbox>,
    refed: bool,
}

impl Hold {
    fn new(inbox: Arc<Inbox>) -> Self {
        inbox.acquire();
        Self { inbox, refed: true }
    }

    /// Make the hold keep the loop alive again, as `ref` does in Node.
    pub fn reference(&mut self) {
        if !self.refed {
            self.refed = true;
            self.inbox.acquire();
        }
    }

    /// Let the loop end while the hold lives, as `unref` does in Node.
    pub fn unreference(&mut self) {
        if self.refed {
            self.refed = false;
            self.inbox.release();
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if self.refed {
            self.inbox.release();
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

/// What a [`Completion`] needs to finish: its closure, and the hold that keeps the loop alive until then.
struct Armed {
    id: u64,
    hold: Hold,
}

/// The way back of a worker: a closure of the engine thread waits for a value of type `T`, and the loop stays alive
/// until the value comes. It is `Send`: `T` crosses the thread only in [`complete`](Self::complete).
///
/// [`Ctx::completion`] makes it on the engine thread, with the closure that settles a promise. A worker thread calls
/// [`Completion::complete`]. A completion that drops without it cancels the closure.
#[must_use = "a completion that drops cancels its closure"]
pub struct Completion<T> {
    armed: Option<Armed>,
    _value: PhantomData<fn(T)>,
}

impl<T: Send + 'static> Completion<T> {
    /// Give `value` to the closure, which runs on the engine thread in the next turn as a macrotask.
    ///
    /// Returns `false` when the engine is gone.
    pub fn complete(mut self, value: T) -> bool {
        self.finish(Some(Box::new(value)))
    }
}

impl<T> Completion<T> {
    /// Post the end of the completion: the closure runs with `value`, or drops without one.
    fn finish(&mut self, value: Option<Box<dyn Any + Send>>) -> bool {
        let Some(armed) = self.armed.take() else {
            return false;
        };
        let inbox = Arc::clone(&armed.hold.inbox);
        inbox.post(Box::new(move |ctx| {
            let _hold = armed.hold;
            let finish = state(ctx).completions.borrow_mut().pending.remove(&armed.id);
            match finish.zip(value) {
                Some((finish, value)) => finish(ctx, value),
                None => Ok(()),
            }
        }))
    }
}

impl<T> Drop for Completion<T> {
    fn drop(&mut self) {
        self.finish(None);
    }
}

impl<T> fmt::Debug for Completion<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Completion")
            .field("pending", &self.armed.is_some())
            .finish()
    }
}

/// The closure of a [`Completion`], with the type of its value erased.
type Finish = Box<dyn for<'v> FnOnce(Ctx<'v>, Box<dyn Any + Send>) -> Result<()>>;

/// The closures of the completions that wait.
#[derive(Default)]
struct Completions {
    next: u64,
    pending: HashMap<u64, Finish>,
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
    callback: Persistent<Function<'static>>,
    delay: Duration,
    repeat: bool,
    refed: bool,
    /// The last arming of the timer, which is the live one: a due list that holds another number is stale.
    seq: u64,
    deadline: Instant,
}

/// The timers: the table of the timers themselves, and their deadlines in order, by deadline and then by arming.
#[derive(Default)]
struct Timers {
    entries: HashMap<u64, Timer>,
    queue: BTreeMap<(Instant, u64), u64>,
    next_id: u64,
    next_seq: u64,
    /// How many timers are referenced.
    refed: usize,
}

impl Timers {
    fn insert(&mut self, callback: Persistent<Function<'static>>, delay: Duration, repeat: bool) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let timer = Timer {
            callback,
            delay,
            repeat,
            refed: true,
            seq: 0,
            deadline: Instant::now(),
        };
        self.entries.insert(id, timer);
        self.refed += 1;
        self.arm(id);
        id
    }

    /// Start the delay of the timer `id` now.
    fn arm(&mut self, id: u64) {
        let Some(timer) = self.entries.get_mut(&id) else {
            return;
        };
        self.queue.remove(&(timer.deadline, timer.seq));
        self.next_seq += 1;
        timer.seq = self.next_seq;
        timer.deadline = Instant::now() + timer.delay;
        self.queue.insert((timer.deadline, timer.seq), id);
    }

    fn remove(&mut self, id: u64) -> Option<Timer> {
        let timer = self.entries.remove(&id)?;
        self.queue.remove(&(timer.deadline, timer.seq));
        if timer.refed {
            self.refed -= 1;
        }
        Some(timer)
    }

    fn set_refed(&mut self, id: u64, refed: bool) {
        let Some(timer) = self.entries.get_mut(&id) else {
            return;
        };
        if timer.refed != refed {
            timer.refed = refed;
            if refed {
                self.refed += 1;
            } else {
                self.refed -= 1;
            }
        }
    }

    /// Take the timers that are due at `now`, in the order of their deadlines, with the arming of each.
    fn take_due(&mut self, now: Instant) -> Vec<(u64, u64)> {
        let mut due = Vec::new();
        while let Some(entry) = self.queue.first_entry()
            && entry.key().0 <= now
        {
            let ((_, seq), id) = entry.remove_entry();
            due.push((id, seq));
        }
        due
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.queue.first_key_value().map(|(&(deadline, _), _)| deadline)
    }

    /// The timer `id` ran its callback that came from the arming `seq`: a repeating timer waits again, and any other
    /// leaves the table, which this gives back. A timer that the callback cleared or refreshed stays as it is.
    fn finish(&mut self, id: u64, seq: u64) -> Option<Timer> {
        let timer = self.entries.get(&id).filter(|timer| timer.seq == seq)?;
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
    queue: BTreeMap<u64, Persistent<Function<'static>>>,
}

impl Immediates {
    /// Take the first immediate that was set before `barrier`.
    fn pop_before(&mut self, barrier: u64) -> Option<Persistent<Function<'static>>> {
        let entry = self.queue.first_entry()?;
        (*entry.key() < barrier).then(|| entry.remove())
    }
}

/// A promise that was rejected with no handler, and has none yet.
struct Rejection {
    promise: Persistent,
    reason: Persistent,
}

/// The state of the event loop, in the shared state of the runtime. The engine thread is the only one that uses it,
/// except the inbox.
#[derive(Default)]
pub(crate) struct EventLoop {
    inbox: Arc<Inbox>,
    /// How many entries into JavaScript are open. Only the exit of the last one runs a checkpoint.
    depth: Cell<u32>,
    ticks_requested: Cell<bool>,
    stopped: Cell<bool>,
    tick_hook: RefCell<Option<Persistent<Function<'static>>>>,
    uncaught: RefCell<Option<Rc<UncaughtFn>>>,
    unhandled: RefCell<Option<Rc<UnhandledFn>>>,
    timers: RefCell<Timers>,
    immediates: RefCell<Immediates>,
    tasks: RefCell<VecDeque<Task>>,
    closers: RefCell<VecDeque<Task>>,
    rejections: RefCell<Vec<Rejection>>,
    completions: RefCell<Completions>,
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
            self.inbox.close(),
            self.timers.take(),
            self.immediates.take(),
            self.tasks.take(),
            self.closers.take(),
            self.rejections.take(),
            self.completions.take(),
            self.tick_hook.take(),
        );
        drop(kept);
    }

    /// What the host does after a turn.
    fn status(&self) -> Turn {
        if self.stopped.get() {
            return Turn::Done;
        }
        let (posted, held) = {
            let queue = self.inbox.lock();
            (!queue.tasks.is_empty(), queue.holds > 0)
        };
        let queued = posted
            || !self.immediates.borrow().queue.is_empty()
            || !self.tasks.borrow().is_empty()
            || !self.closers.borrow().is_empty();
        if queued {
            return Turn::Ready;
        }
        let timers = self.timers.borrow();
        if timers.refed == 0 && !held {
            return Turn::Done;
        }
        Turn::Wait(timers.next_deadline())
    }
}

/// The event loop of the engine of `ctx`.
fn state(ctx: Ctx<'_>) -> &EventLoop {
    &ctx.shared().event_loop
}

/// Run the ticks and the jobs until none is left, and then report the unhandled rejections, and run what the report
/// started. A stopped loop runs nothing.
fn checkpoint(ctx: Ctx<'_>) {
    let state = state(ctx);
    let _entry = Entry::open(&state.depth);
    while !state.stopped.get() {
        if state.ticks_requested.replace(false) {
            run_tick_hook(ctx);
        }
        drain_jobs(ctx);
        if state.ticks_requested.get() {
            continue;
        }
        if !report_rejections(ctx) {
            break;
        }
    }
}

/// One open entry into JavaScript. Its drop closes it, also when a panic unwinds, so a caught panic does not leave
/// every later macrotask nested.
struct Entry<'a>(&'a Cell<u32>);

impl<'a> Entry<'a> {
    fn open(depth: &'a Cell<u32>) -> Self {
        depth.set(depth.get() + 1);
        Self(depth)
    }
}

impl Drop for Entry<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

fn run_tick_hook(ctx: Ctx<'_>) {
    let hook = state(ctx).tick_hook.borrow().as_ref().map(|hook| hook.restore(ctx));
    if let Some(hook) = hook
        && hook.call(&[]).is_err()
    {
        report_thrown(ctx);
    }
}

fn drain_jobs(ctx: Ctx<'_>) {
    let state = state(ctx);
    while !state.stopped.get() {
        match ctx.run_job() {
            JobResult::Idle => return,
            JobResult::Ran => {}
            JobResult::Threw(error) => report_uncaught(ctx, error),
        }
    }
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
        if state.stopped.get() {
            break;
        }
        if let Some(hook) = &hook
            && hook(ctx, &rejection.promise.restore(ctx), &rejection.reason.restore(ctx)).is_err()
        {
            report_thrown(ctx);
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

/// Report the exception that waits in the context.
fn report_thrown(ctx: Ctx<'_>) {
    report_uncaught(ctx, ctx.catch());
}

/// Run each task of `tasks` as a macrotask, until the host stops the loop. The tasks that remain drop.
fn run_all<T>(ctx: Ctx<'_>, tasks: impl IntoIterator<Item = T>)
where
    T: for<'v> FnOnce(Ctx<'v>) -> Result<()>,
{
    for task in tasks {
        if state(ctx).stopped.get() {
            return;
        }
        ctx.macrotask(|| task(ctx));
    }
}

/// Run each timer that is due.
fn run_timers(ctx: Ctx<'_>) {
    let state = state(ctx);
    let due = state.timers.borrow_mut().take_due(Instant::now());
    for (id, seq) in due {
        if state.stopped.get() {
            return;
        }
        let callback = {
            let timers = state.timers.borrow();
            let timer = timers.entries.get(&id).filter(|timer| timer.seq == seq);
            timer.map(|timer| timer.callback.restore(ctx))
        };
        let Some(callback) = callback else {
            continue;
        };
        ctx.macrotask(|| {
            let result = callback.call(&[]).map(drop);
            let finished = state.timers.borrow_mut().finish(id, seq);
            drop(finished);
            result
        });
    }
}

/// Run each immediate that waited when the phase began.
fn run_immediates(ctx: Ctx<'_>) {
    let state = state(ctx);
    let barrier = state.immediates.borrow().next;
    loop {
        if state.stopped.get() {
            return;
        }
        let Some(callback) = state.immediates.borrow_mut().pop_before(barrier) else {
            return;
        };
        let function = callback.restore(ctx);
        ctx.macrotask(|| function.call(&[]).map(drop));
    }
}

impl Engine {
    /// Run one iteration of the loop without blocking, with the phases of Node: the timers that are due, the posted
    /// tasks and then the queued tasks, the immediates that were queued before the phase began, and the close
    /// callbacks. Each callback is a macrotask with a checkpoint after it. A timer or a task that a callback adds
    /// waits for the next turn, and so does the immediate that an immediate adds.
    ///
    /// Call it from the host, outside JavaScript. A stopped loop does nothing and gives [`Turn::Done`].
    pub fn turn(&self) -> Turn {
        let ctx = self.ctx();
        let state = state(ctx);
        if !state.stopped.get() {
            run_timers(ctx);
            run_all(ctx, state.inbox.take());
            run_all(ctx, state.tasks.take());
            run_immediates(ctx);
            run_all(ctx, state.closers.take());
        }
        state.status()
    }

    /// Call `f` for an exception that no JavaScript catches: a macrotask, a tick, or a job of
    /// [`Ctx::enqueue_job`] that threw, or the main module that failed. Without a hook, the loop drops the exception
    /// and goes on; a host that does not want that sets a hook that calls [`Ctx::stop_loop`]. A later call replaces
    /// `f`.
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

    /// Call `waker` from the thread of a [`Poster`], when a post finds the queue empty, and when the last
    /// referenced [`Hold`] drops or unreferences. The host makes its wait end, and turns the loop. A post that comes
    /// while the host is not waiting must not be lost: the waker sets a flag that the wait reads. A later call
    /// replaces `waker`.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        state(self.ctx()).inbox.lock().waker = Some(Arc::new(waker));
    }
}

impl<'js> Ctx<'js> {
    /// The poster of the engine, for the threads that work for it.
    pub fn poster(self) -> Poster {
        Poster {
            inbox: Arc::clone(&state(self).inbox),
        }
    }

    /// A new referenced hold of the loop: the loop stays alive until the hold drops or [`Hold::unreference`] unreferences
    /// it.
    pub fn hold(self) -> Hold {
        Hold::new(Arc::clone(&state(self).inbox))
    }

    /// Stop the loop for good: [`Engine::turn`] does nothing and gives [`Turn::Done`], and the checkpoint that
    /// runs gives up its ticks and its jobs. It is how a host ends the process on an uncaught exception.
    pub fn stop_loop(self) {
        state(self).stopped.set(true);
    }

    /// Set the function that runs the `process.nextTick` queue: [`Ctx::request_ticks`] makes the next checkpoint
    /// call it, before the jobs. It runs the whole queue and returns. A later call replaces the hook.
    pub fn set_tick_hook(self, hook: &Function<'js>) {
        drop(state(self).tick_hook.replace(Some(Persistent::save(hook))));
    }

    /// Ask the next checkpoint to call the tick hook. It does nothing when the queue is empty, so JavaScript asks
    /// once for each tick it queues, and again when a tick threw and left the queue with entries.
    pub fn request_ticks(self) {
        state(self).ticks_requested.set(true);
    }

    /// Run `f`, a call of JavaScript from the host, as a macrotask: an exception of `f` goes to the hook of
    /// [`Engine::set_uncaught`], and the exit runs the checkpoint when `f` is not inside another macrotask. The
    /// entry point of a CJS module is one. A native function that wants the exception of the function that it
    /// calls does not use it: it calls the function.
    pub fn macrotask(self, f: impl FnOnce() -> Result<()>) {
        let state = state(self);
        let outermost = {
            let _entry = Entry::open(&state.depth);
            if f().is_err() {
                report_thrown(self);
            }
            state.depth.get() == 1
        };
        if outermost {
            checkpoint(self);
        }
    }

    /// Start the ES module `name` as the main module ([`Ctx::import_main`]) in a job, inside a macrotask. The import
    /// of the host evaluates the top level of the module at once, so a job gives it Node's place: the checkpoint runs
    /// the top level in the drain of the jobs, and the promises of the module run before its ticks. A failure to load
    /// or to run the module goes to the hook of [`Engine::set_uncaught`], and not to the unhandled rejections.
    ///
    /// Call it from the host, outside JavaScript, so the checkpoint runs before it returns.
    pub fn run_main(self, name: &str) {
        let name = name.to_owned();
        self.macrotask(|| {
            let start = Function::new(self, "runMain", 0, move |ctx, _args| {
                let promise = ctx.import_main(&name)?;
                let on_error = Function::new(ctx, "", 1, |ctx, args| {
                    report_uncaught(ctx, args.value(0));
                    Ok(ctx.undefined())
                })?;
                let then: Function<'_> = Object::from_value(promise.clone())
                    .ok_or_else(|| ctx.throw_type_error("the import of the main module gave no promise"))?
                    .get("then")?;
                then.call_with_this(&promise, &[ctx.undefined(), on_error.into_value()])?;
                Ok(ctx.undefined())
            })?;
            self.enqueue_job(&start)
        });
    }

    /// Call `callback` with no argument after `delay`, as a macrotask in the timers phase. The timer is referenced.
    /// The caller clamps the delay as its API says, as Node does: a delay that overflows the clock panics.
    pub fn start_timer(self, callback: &Function<'js>, delay: Duration) -> TimerId {
        TimerId(
            state(self)
                .timers
                .borrow_mut()
                .insert(Persistent::save(callback), delay, false),
        )
    }

    /// Call `callback` with no argument every `delay`, as [`Ctx::start_timer`] does once.
    pub fn start_interval(self, callback: &Function<'js>, delay: Duration) -> TimerId {
        TimerId(
            state(self)
                .timers
                .borrow_mut()
                .insert(Persistent::save(callback), delay, true),
        )
    }

    /// Cancel the timer `id`. A timer that ran or was cleared before does nothing.
    pub fn clear_timer(self, id: TimerId) {
        let removed = state(self).timers.borrow_mut().remove(id.0);
        drop(removed);
    }

    /// Make the timer `id` keep the loop alive again, as `ref` does in Node.
    pub fn reference_timer(self, id: TimerId) {
        state(self).timers.borrow_mut().set_refed(id.0, true);
    }

    /// Let the loop end while the timer `id` waits, as `unref` does in Node.
    pub fn unreference_timer(self, id: TimerId) {
        state(self).timers.borrow_mut().set_refed(id.0, false);
    }

    /// Start the delay of the timer `id` again. A timer that finished and left the loop does nothing.
    pub fn refresh_timer(self, id: TimerId) {
        state(self).timers.borrow_mut().arm(id.0);
    }

    /// Call `callback` with no argument as a macrotask in the immediates phase of the next turn that has not
    /// begun, after the tasks.
    pub fn set_immediate(self, callback: &Function<'js>) -> ImmediateId {
        let callback = Persistent::save(callback);
        let mut immediates = state(self).immediates.borrow_mut();
        let id = immediates.next;
        immediates.next += 1;
        immediates.queue.insert(id, callback);
        ImmediateId(id)
    }

    /// Cancel the immediate `id`. An immediate that ran or was cleared before does nothing.
    pub fn clear_immediate(self, id: ImmediateId) {
        let removed = state(self).immediates.borrow_mut().queue.remove(&id.0);
        drop(removed);
    }

    /// Queue `task` to run on the engine thread as a macrotask, in the tasks phase of the next turn.
    pub fn queue_task(self, task: impl for<'v> FnOnce(Ctx<'v>) -> Result<()> + 'static) {
        state(self).tasks.borrow_mut().push_back(Box::new(task));
    }

    /// Queue `callback` to run as a macrotask in the close phase of the turn, after the immediates.
    pub fn queue_close(self, callback: impl for<'v> FnOnce(Ctx<'v>) -> Result<()> + 'static) {
        state(self).closers.borrow_mut().push_back(Box::new(callback));
    }

    /// A [`Completion`] for a worker: when the worker calls [`Completion::complete`] with a `T`, `finish` runs on the
    /// engine thread with it, as a macrotask. `finish` is not `Send`, so it keeps the resolvers of a promise in
    /// [`Persistent`]s. The loop stays alive until the completion completes or drops.
    pub fn completion<T: Send + 'static>(
        self,
        finish: impl for<'v> FnOnce(Ctx<'v>, T) -> Result<()> + 'static,
    ) -> Completion<T> {
        let finish: Finish = Box::new(move |ctx, value| match value.downcast::<T>() {
            Ok(value) => finish(ctx, *value),
            Err(_) => unreachable!("a completion gets the type that it was made with"),
        });
        let mut completions = state(self).completions.borrow_mut();
        completions.next += 1;
        let id = completions.next;
        completions.pending.insert(id, finish);
        Completion {
            armed: Some(Armed { id, hold: self.hold() }),
            _value: PhantomData,
        }
    }
}
