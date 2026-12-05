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
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::ctx::Ctx;
use crate::engine::{Engine, shared};
use crate::error::Result;
use crate::function::Function;
use crate::hooks::JobResult;
use crate::object::Object;
use crate::persistent::Persistent;
use crate::value::Value;

/// The hook of an exception that no JavaScript catches.
pub(crate) type UncaughtFn = dyn for<'v> Fn(Ctx<'v>, Value<'v>);

/// The hook of a promise that is rejected with no handler, with the promise and the reason.
pub(crate) type UnhandledFn = dyn for<'v> Fn(Ctx<'v>, &Value<'v>, &Value<'v>) -> Result<()>;

/// A callback of the engine thread.
type Task = Box<dyn for<'v> FnOnce(Ctx<'v>) -> Result<()>>;

/// A callback that another thread posts.
type PostedTask = Box<dyn for<'v> FnOnce(Ctx<'v>) -> Result<()> + Send>;

/// The function that wakes the host.
type Waker = Arc<dyn Fn() + Send + Sync>;

/// How long a delay that does not fit the clock waits instead.
const FAR: Duration = Duration::from_hours(8760);

/// What a [`Engine::turn`] leaves to the host.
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

/// A timer of [`Ctx::set_timer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerId(u64);

impl TimerId {
    /// The number of the timer, to hand it to JavaScript.
    pub fn get(self) -> u64 {
        self.0
    }

    /// The timer with the number `number`, which [`TimerId::get`] gave. A number that names no timer does nothing.
    pub fn from_number(number: u64) -> Self {
        Self(number)
    }
}

/// An immediate of [`Ctx::set_immediate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImmediateId(u64);

impl ImmediateId {
    /// The number of the immediate, to hand it to JavaScript.
    pub fn get(self) -> u64 {
        self.0
    }

    /// The immediate with the number `number`, which [`ImmediateId::get`] gave. A number that names no immediate
    /// does nothing.
    pub fn from_number(number: u64) -> Self {
        Self(number)
    }
}

/// What other threads share with the loop: the posted tasks, the waker, and the count of the holds.
#[derive(Default)]
struct Inbox {
    queue: Mutex<Queue>,
    /// How many holds are referenced.
    holds: AtomicUsize,
}

/// The state of the inbox that its lock guards.
#[derive(Default)]
struct Queue {
    tasks: Vec<PostedTask>,
    waker: Option<Waker>,
    /// The engine is gone: a post is refused.
    closed: bool,
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue `task`, and wake the host when the queue was empty: a host that wakes drains all of it. A refused task
    /// drops outside the lock.
    fn post(&self, task: PostedTask) -> bool {
        let waker = {
            let mut queue = self.lock();
            if queue.closed {
                drop(queue);
                drop(task);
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

    fn wake(&self) {
        let waker = self.lock().waker.clone();
        if let Some(waker) = waker {
            waker();
        }
    }

    fn take(&self) -> Vec<PostedTask> {
        std::mem::take(&mut self.lock().tasks)
    }

    fn is_empty(&self) -> bool {
        self.lock().tasks.is_empty()
    }

    /// Refuse each later post, and give back the tasks that wait.
    fn close(&self) -> Vec<PostedTask> {
        let mut queue = self.lock();
        queue.closed = true;
        std::mem::take(&mut queue.tasks)
    }

    fn release(&self) {
        if self.holds.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.wake();
        }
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
    /// The task gives no value to its poster: to settle a promise, keep its resolvers in a [`Completion`], which
    /// runs a closure of the engine thread with the result of the work.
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
pub struct Hold {
    inbox: Arc<Inbox>,
    refed: bool,
}

impl Hold {
    fn new(inbox: Arc<Inbox>) -> Self {
        inbox.holds.fetch_add(1, Ordering::AcqRel);
        Self { inbox, refed: true }
    }

    /// Whether the hold keeps the loop alive. It does until [`Hold::set_ref`] says otherwise.
    pub fn is_refed(&self) -> bool {
        self.refed
    }

    /// Make the hold keep the loop alive, or not, as `unref` and `ref` do in Node.
    pub fn set_ref(&mut self, refed: bool) {
        if refed == self.refed {
            return;
        }
        self.refed = refed;
        if refed {
            self.inbox.holds.fetch_add(1, Ordering::AcqRel);
        } else {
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
    poster: Poster,
    hold: Hold,
}

/// The way back of a worker: a closure of the engine thread waits for a value of type `T`, and the loop stays alive
/// until the value comes. It is `Send` when `T` is.
///
/// [`Ctx::completion`] makes it on the engine thread, with the closure that settles a promise. A worker thread calls
/// [`Completion::complete`]. A completion that drops without it cancels the closure.
pub struct Completion<T> {
    armed: Option<Armed>,
    _value: PhantomData<fn(T)>,
}

impl<T: Send + 'static> Completion<T> {
    /// Give `value` to the closure, which runs on the engine thread in the next turn as a macrotask.
    ///
    /// Returns `false` when the engine is gone.
    pub fn complete(mut self, value: T) -> bool {
        let Some(Armed { id, poster, hold }) = self.armed.take() else {
            return false;
        };
        poster.post(move |ctx| {
            let _hold = hold;
            let finish = state(ctx).completions.borrow_mut().pending.remove(&id);
            match finish {
                Some(finish) => finish(ctx, Box::new(value)),
                None => Ok(()),
            }
        })
    }
}

impl<T> Drop for Completion<T> {
    fn drop(&mut self) {
        if let Some(Armed { id, poster, hold }) = self.armed.take() {
            poster.post(move |ctx| {
                let _hold = hold;
                let finish = state(ctx).completions.borrow_mut().pending.remove(&id);
                drop(finish);
                Ok(())
            });
        }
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

/// A timer that waits or runs.
struct Timer {
    callback: Persistent,
    delay: Duration,
    repeat: bool,
    refed: bool,
    /// Which arming of the timer is the live one: the entries of the heap with another number are stale.
    seq: u64,
    /// The heap holds a live entry for the timer.
    armed: bool,
}

/// The timers: a heap by deadline and then by arming, and the table of the timers themselves. A clear or a refresh
/// leaves a stale entry in the heap, which the heap skips when it reaches it, and which a rebuild drops when stale
/// entries outnumber the timers.
#[derive(Default)]
struct Timers {
    entries: HashMap<TimerId, Timer>,
    heap: BinaryHeap<Reverse<(Instant, u64, TimerId)>>,
    next_id: u64,
    next_seq: u64,
    /// How many timers are referenced.
    refed: usize,
    /// How many stale entries the heap holds.
    stale: usize,
}

impl Timers {
    fn insert(&mut self, callback: Persistent, delay: Duration, repeat: bool) -> TimerId {
        self.next_id += 1;
        let id = TimerId(self.next_id);
        let timer = Timer {
            callback,
            delay,
            repeat,
            refed: true,
            seq: 0,
            armed: false,
        };
        self.entries.insert(id, timer);
        self.refed += 1;
        self.arm(id);
        id
    }

    /// Start the delay of the timer `id` now.
    fn arm(&mut self, id: TimerId) {
        let Some(timer) = self.entries.get_mut(&id) else {
            return;
        };
        if timer.armed {
            self.stale += 1;
        }
        self.next_seq += 1;
        timer.seq = self.next_seq;
        timer.armed = true;
        let now = Instant::now();
        let deadline = now
            .checked_add(timer.delay)
            .or_else(|| now.checked_add(FAR))
            .unwrap_or(now);
        self.heap.push(Reverse((deadline, timer.seq, id)));
        if self.stale > 64 && self.stale > self.entries.len() {
            let entries = &self.entries;
            self.heap
                .retain(|Reverse((_, seq, id))| entries.get(id).is_some_and(|timer| timer.armed && timer.seq == *seq));
            self.stale = 0;
        }
    }

    fn remove(&mut self, id: TimerId) -> Option<Timer> {
        let timer = self.entries.remove(&id)?;
        if timer.armed {
            self.stale += 1;
        }
        if timer.refed {
            self.refed -= 1;
        }
        Some(timer)
    }

    fn set_ref(&mut self, id: TimerId, refed: bool) {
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

    /// Drop the stale entries at the top of the heap.
    fn skip_stale(&mut self) {
        while let Some(&Reverse((_, seq, id))) = self.heap.peek() {
            if self
                .entries
                .get(&id)
                .is_some_and(|timer| timer.armed && timer.seq == seq)
            {
                return;
            }
            self.heap.pop();
            self.stale = self.stale.saturating_sub(1);
        }
    }

    /// Take the timers that are due at `now`, in the order of their deadlines.
    fn take_due(&mut self, now: Instant) -> Vec<(TimerId, u64)> {
        let mut due = Vec::new();
        loop {
            self.skip_stale();
            let Some(&Reverse((deadline, seq, id))) = self.heap.peek() else {
                return due;
            };
            if deadline > now {
                return due;
            }
            self.heap.pop();
            if let Some(timer) = self.entries.get_mut(&id) {
                timer.armed = false;
            }
            due.push((id, seq));
        }
    }

    fn next_deadline(&mut self) -> Option<Instant> {
        self.skip_stale();
        self.heap.peek().map(|Reverse((deadline, ..))| *deadline)
    }

    /// The timer `id` ran its callback that came from the arming `seq`: a repeating timer waits again, and any other
    /// leaves the table, which this gives back. A timer that the callback cleared or refreshed stays as it is.
    fn finish(&mut self, id: TimerId, seq: u64) -> Option<Timer> {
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
    queue: BTreeMap<u64, Persistent>,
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
    tick_hook: RefCell<Option<Persistent>>,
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
        let mut rejections = self.rejections.borrow_mut();
        if handled {
            if let Some(position) = rejections.iter().position(|kept| kept.promise.is(promise)) {
                let forgotten = rejections.swap_remove(position);
                drop(rejections);
                drop(forgotten);
            }
        } else {
            rejections.push(Rejection {
                promise: Persistent::save(promise),
                reason: Persistent::save(reason),
            });
        }
    }

    /// Drop everything that the loop keeps, while the runtime is alive: a persistent freed after the runtime frees
    /// nothing. Each queue leaves its borrow before its entries drop, because a finalizer can run.
    pub(crate) fn clear(&self) {
        let posted = self.inbox.close();
        let timers = std::mem::take(&mut *self.timers.borrow_mut());
        let immediates = std::mem::take(&mut *self.immediates.borrow_mut());
        let tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        let closers = std::mem::take(&mut *self.closers.borrow_mut());
        let rejections = std::mem::take(&mut *self.rejections.borrow_mut());
        let completions = std::mem::take(&mut *self.completions.borrow_mut());
        let tick_hook = self.tick_hook.borrow_mut().take();
        drop((
            posted,
            timers,
            immediates,
            tasks,
            closers,
            rejections,
            completions,
            tick_hook,
        ));
    }

    /// What the host does after a turn.
    fn status(&self) -> Turn {
        if self.stopped.get() {
            return Turn::Done;
        }
        let queued = !self.immediates.borrow().queue.is_empty()
            || !self.tasks.borrow().is_empty()
            || !self.closers.borrow().is_empty()
            || !self.inbox.is_empty();
        if queued {
            return Turn::Ready;
        }
        let mut timers = self.timers.borrow_mut();
        if timers.refed == 0 && self.inbox.holds.load(Ordering::Acquire) == 0 {
            return Turn::Done;
        }
        Turn::Wait(timers.next_deadline())
    }
}

/// The event loop of the engine of `ctx`.
fn state(ctx: Ctx<'_>) -> &EventLoop {
    // SAFETY: the shared state lives as long as the engine, which `'js` borrows.
    unsafe { &shared(ctx.as_ptr()).event_loop }
}

/// An entry into JavaScript from the host. The exit of the outermost one runs the checkpoint.
struct Entered<'js> {
    ctx: Ctx<'js>,
}

impl<'js> Entered<'js> {
    fn new(ctx: Ctx<'js>) -> Self {
        let state = state(ctx);
        state.depth.set(state.depth.get() + 1);
        Self { ctx }
    }
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        let state = state(self.ctx);
        let depth = state.depth.get() - 1;
        state.depth.set(depth);
        if depth == 0 {
            checkpoint(self.ctx);
        }
    }
}

/// Run the ticks and the jobs until none is left, and then report the unhandled rejections, and run what the report
/// started. A stopped loop runs nothing.
fn checkpoint(ctx: Ctx<'_>) {
    let state = state(ctx);
    state.depth.set(1);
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
    state.depth.set(0);
}

fn run_tick_hook(ctx: Ctx<'_>) {
    let hook = state(ctx).tick_hook.borrow().as_ref().map(|hook| hook.restore(ctx));
    if let Some(hook) = hook.and_then(Function::from_value)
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
    let rejections = std::mem::take(&mut *state.rejections.borrow_mut());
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
        debug_assert_eq!(state.depth.get(), 0, "the host turns the loop outside JavaScript");
        if !state.stopped.get() {
            run_timers(ctx);
            run_all(ctx, state.inbox.take());
            let tasks = std::mem::take(&mut *state.tasks.borrow_mut());
            run_all(ctx, tasks);
            run_immediates(ctx);
            let closers = std::mem::take(&mut *state.closers.borrow_mut());
            run_all(ctx, closers);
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

    /// The poster of the engine.
    pub fn poster(&self) -> Poster {
        self.ctx().poster()
    }

    /// A new referenced hold of the loop.
    pub fn hold(&self) -> Hold {
        self.ctx().hold()
    }

    /// Stop the loop, as [`Ctx::stop_loop`] does.
    pub fn stop_loop(&self) {
        self.ctx().stop_loop();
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
        let Some(callback) = callback.and_then(Function::from_value) else {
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
        let next = {
            let mut immediates = state.immediates.borrow_mut();
            match immediates.queue.first_key_value() {
                Some((&key, _)) if key < barrier => immediates.queue.pop_first().map(|(_, callback)| callback),
                _ => None,
            }
        };
        let Some(callback) = next else { return };
        let Some(function) = Function::from_value(callback.restore(ctx)) else {
            continue;
        };
        drop(callback);
        ctx.macrotask(|| function.call(&[]).map(drop));
    }
}

impl<'js> Ctx<'js> {
    /// The poster of the engine, for the threads that work for it.
    pub fn poster(self) -> Poster {
        Poster {
            inbox: Arc::clone(&state(self).inbox),
        }
    }

    /// A new referenced hold of the loop: the loop stays alive until the hold drops or [`Hold::set_ref`] unreferences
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
        let hook = Persistent::save(hook);
        let replaced = state(self).tick_hook.borrow_mut().replace(hook);
        drop(replaced);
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
        let entered = Entered::new(self);
        if f().is_err() {
            report_thrown(self);
        }
        drop(entered);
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

    /// Call `callback` with no argument after `delay`, as a macrotask in the timers phase, and every `delay` after
    /// that when `repeat` is true. The timer is referenced. The caller clamps the delay as its API says: Node makes
    /// it at least a millisecond.
    pub fn set_timer(self, callback: &Function<'js>, delay: Duration, repeat: bool) -> TimerId {
        let callback = Persistent::save(callback);
        state(self).timers.borrow_mut().insert(callback, delay, repeat)
    }

    /// Cancel the timer `id`. A timer that ran or was cleared before does nothing.
    pub fn clear_timer(self, id: TimerId) {
        let removed = state(self).timers.borrow_mut().remove(id);
        drop(removed);
    }

    /// Make the timer `id` keep the loop alive, or not.
    pub fn set_timer_ref(self, id: TimerId, refed: bool) {
        state(self).timers.borrow_mut().set_ref(id, refed);
    }

    /// Start the delay of the timer `id` again. A timer that finished and left the loop does nothing.
    pub fn refresh_timer(self, id: TimerId) {
        state(self).timers.borrow_mut().arm(id);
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
            Err(_) => Err(ctx.throw_type_error("a completion got a value of another type")),
        });
        let id = {
            let mut completions = state(self).completions.borrow_mut();
            completions.next += 1;
            let id = completions.next;
            completions.pending.insert(id, finish);
            id
        };
        Completion {
            armed: Some(Armed {
                id,
                poster: self.poster(),
                hold: self.hold(),
            }),
            _value: PhantomData,
        }
    }
}
