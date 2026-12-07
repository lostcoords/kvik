//! The blocking work of the natives: one queue, and at most [`RUNNERS`] blocking tasks of tokio that drain it, as the 4
//! threads of libuv. The first job of a turn of the loop starts at once, and the later ones wait until the drive task
//! ends the turn: a burst of jobs pays the lock and the wake of the tokio pool once per runner, and not once per job.
//! As in Node, 4 jobs that block for good, such as reads of a pipe with no writer, hold every runner.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most runners at once: the 4 threads of the pool of libuv.
const RUNNERS: usize = 4;

/// A job of blocking work.
type Job = Box<dyn FnOnce() + Send>;

/// The jobs that wait for a runner, and how many runners drain them.
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    runners: usize,
}

/// The blocking work of one runtime.
#[derive(Default)]
pub(crate) struct Workers {
    queue: Arc<Mutex<Queue>>,
    /// The jobs of the turn that runs, on the engine thread.
    batch: RefCell<Vec<Job>>,
    /// The turn that runs started a job already.
    started: Cell<bool>,
}

impl Workers {
    /// Start `job` when it is the first of the turn, and else keep it until the turn ends.
    ///
    /// # Panics
    ///
    /// Panics outside a tokio runtime.
    pub(crate) fn run(&self, job: Job) {
        self.batch.borrow_mut().push(job);
        if !self.started.replace(true) {
            self.flush();
        }
    }

    /// End the turn: start the jobs that it kept.
    ///
    /// # Panics
    ///
    /// Panics outside a tokio runtime.
    pub(crate) fn end_turn(&self) {
        self.started.set(false);
        self.flush();
    }

    /// Queue the jobs that wait, and start a runner for each, up to [`RUNNERS`].
    fn flush(&self) {
        let batch = self.batch.take();
        if batch.is_empty() {
            return;
        }
        let start = {
            let mut queue = lock(&self.queue);
            let start = batch.len().min(RUNNERS - queue.runners);
            queue.jobs.extend(batch);
            queue.runners += start;
            start
        };
        for _ in 0..start {
            let queue = Arc::clone(&self.queue);
            tokio::task::spawn_blocking(move || drain(&queue));
        }
    }
}

impl Drop for Workers {
    /// Drop the jobs that wait: a runner of a gone runtime ends after the job it runs.
    fn drop(&mut self) {
        let jobs = std::mem::take(&mut lock(&self.queue).jobs);
        drop(jobs);
    }
}

/// Run each job of `queue` until none waits. A job that panics ends alone: its completion drops, and its promise
/// rejects.
fn drain(queue: &Mutex<Queue>) {
    loop {
        let job = {
            let mut queue = lock(queue);
            let Some(job) = queue.jobs.pop_front() else {
                queue.runners -= 1;
                return;
            };
            job
        };
        _ = catch_unwind(AssertUnwindSafe(job));
    }
}

fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}
