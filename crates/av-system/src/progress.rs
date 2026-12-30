//! How far a program has come: a tree of weighted tasks.
//!
//! A program's [`root`] is the whole of its work. A task is split into the steps it goes
//! through, each with a weight for how long it takes compared with the others; a step that
//! counts items (views, pairs, cells) is given a total and counted up. Steps can be split
//! again, so a long step reports progress of its own while the whole moves on smoothly.
//!
//! ```
//! # use av_system::progress::Progress;
//! let progress = Progress::new("featureExtraction");
//! let [load, extract] = progress.steps([("Load the views", 1.0), ("Extract", 9.0)]);
//! load.start();
//! load.finish();
//! extract.start();
//! extract.set_total(4);
//! extract.add(1); // from any thread
//! assert_eq!(progress.fraction(), 0.1 + 0.9 * 0.25);
//! ```
//!
//! Updating is a relaxed atomic addition, so counting inside a parallel loop costs next to
//! nothing. Nothing is reported from here: whoever watches (`av-telemetry`) takes a
//! [`Snapshot`] when it wants one.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where a task is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Finished,
}

impl State {
    fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Waiting,
            1 => Self::Running,
            _ => Self::Finished,
        }
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_micros() as u64)
}

struct Task {
    name: String,
    weight: f64,
    done: AtomicU64,
    total: AtomicU64,
    state: AtomicU8,
    /// Microseconds since the Unix epoch; 0 before.
    started: AtomicU64,
    finished: AtomicU64,
    children: Mutex<Vec<Arc<Task>>>,
}

impl Task {
    fn new(name: &str, weight: f64) -> Arc<Self> {
        Arc::new(Self {
            name: name.to_owned(),
            weight: if weight.is_finite() {
                weight.max(0.0)
            } else {
                0.0
            },
            done: AtomicU64::new(0),
            total: AtomicU64::new(0),
            state: AtomicU8::new(0),
            started: AtomicU64::new(0),
            finished: AtomicU64::new(0),
            children: Mutex::new(Vec::new()),
        })
    }

    fn state(&self) -> State {
        State::from_u8(self.state.load(Ordering::Relaxed))
    }

    fn children(&self) -> Vec<Arc<Task>> {
        self.children.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

/// A task of the tree: cheap to clone and to share between threads.
#[derive(Clone)]
pub struct Progress(Arc<Task>);

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("name", &self.0.name)
            .field("fraction", &self.fraction())
            .finish()
    }
}

/// The program's progress: what `av-telemetry` reports. Running, from the first call.
pub fn root() -> &'static Progress {
    static ROOT: OnceLock<Progress> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = Progress::new("");
        root.start();
        root
    })
}

impl Progress {
    /// A tree of its own, not the program's [`root`]: for tests and for work done twice.
    pub fn new(name: &str) -> Self {
        Self(Task::new(name, 1.0))
    }

    /// Splits this task into steps, which wait until started. The weights say how long each
    /// takes compared with the others; only their ratios matter.
    pub fn steps<const N: usize>(&self, steps: [(&str, f64); N]) -> [Progress; N] {
        steps.map(|(name, weight)| self.step(name, weight))
    }

    /// Adds one step. Adding steps while others run moves the fraction back: declare them
    /// together, with [`steps`](Self::steps), where the steps are known beforehand.
    pub fn step(&self, name: &str, weight: f64) -> Progress {
        let task = Task::new(name, weight);
        if let Ok(mut children) = self.0.children.lock() {
            children.push(task.clone());
        }
        Progress(task)
    }

    /// Marks the task running. Finished tasks stay finished.
    pub fn start(&self) -> &Self {
        let state = &self.0.state;
        if (state.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed)).is_ok() {
            self.0.started.store(now(), Ordering::Relaxed);
        }
        self
    }

    /// Marks the task, and the steps it has, finished.
    pub fn finish(&self) {
        if self.0.state.swap(2, Ordering::Relaxed) != 2 {
            self.0.finished.store(now(), Ordering::Relaxed);
        }
        for child in self.0.children() {
            Progress(child).finish();
        }
    }

    /// Goes on from this task, now finished, to the one after it.
    pub fn then(&self, next: &Progress) {
        self.finish();
        next.start();
    }

    /// The number of items this task counts.
    pub fn set_total(&self, total: u64) {
        self.0.total.store(total, Ordering::Relaxed);
    }

    /// Counts items done.
    pub fn add(&self, items: u64) {
        self.0.done.fetch_add(items, Ordering::Relaxed);
    }

    /// Sets the number of items done.
    pub fn set(&self, done: u64) {
        self.0.done.store(done, Ordering::Relaxed);
    }

    pub fn state(&self) -> State {
        self.0.state()
    }

    /// How much of the task is done, from 0 to 1: all of it once finished; otherwise the
    /// steps' fractions by their weights, or the items counted.
    pub fn fraction(&self) -> f64 {
        fraction(&self.0, &self.0.children())
    }

    /// The task and its steps as they are now.
    pub fn snapshot(&self) -> Snapshot {
        snapshot(&self.0)
    }
}

fn fraction(task: &Task, children: &[Arc<Task>]) -> f64 {
    if task.state() == State::Finished {
        return 1.0;
    }
    if children.is_empty() {
        let total = task.total.load(Ordering::Relaxed);
        let done = task.done.load(Ordering::Relaxed);
        return if total == 0 {
            0.0
        } else {
            (done as f64 / total as f64).min(1.0)
        };
    }
    let weights: f64 = children.iter().map(|c| c.weight).sum();
    let parts = children
        .iter()
        .map(|c| (c.weight, fraction(c, &c.children())));
    if weights > 0.0 {
        parts.map(|(w, f)| w * f).sum::<f64>() / weights
    } else {
        parts.map(|(_, f)| f).sum::<f64>() / children.len() as f64
    }
}

fn snapshot(task: &Task) -> Snapshot {
    let children = task.children();
    let time = |at: &AtomicU64| match at.load(Ordering::Relaxed) {
        0 => None,
        time => Some(time as f64 * 1e-6),
    };
    Snapshot {
        name: task.name.clone(),
        weight: task.weight,
        state: task.state(),
        done: task.done.load(Ordering::Relaxed),
        total: task.total.load(Ordering::Relaxed),
        started: time(&task.started),
        finished: time(&task.finished),
        fraction: fraction(task, &children),
        steps: children.iter().map(|c| snapshot(c)).collect(),
    }
}

/// A task as it was when looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub name: String,
    pub weight: f64,
    pub state: State,
    /// Items counted, and how many there are; both zero for a task that does not count.
    pub done: u64,
    pub total: u64,
    /// When it was started and finished, in seconds since the Unix epoch.
    pub started: Option<f64>,
    pub finished: Option<f64>,
    pub fraction: f64,
    pub steps: Vec<Snapshot>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_count_by_their_weights() {
        let progress = Progress::new("p");
        let [a, b] = progress.steps([("a", 1.0), ("b", 3.0)]);
        assert_eq!(progress.fraction(), 0.0);
        a.start().finish();
        assert_eq!(progress.fraction(), 0.25);
        b.start().set_total(10);
        b.add(4);
        assert!((progress.fraction() - (0.25 + 0.75 * 0.4)).abs() < 1e-12);
        b.finish();
        assert_eq!(progress.fraction(), 1.0);
    }

    #[test]
    fn nested_steps_move_the_whole() {
        let progress = Progress::new("p");
        let [load, work] = progress.steps([("load", 1.0), ("work", 1.0)]);
        load.finish();
        let [x, y] = work.steps([("x", 1.0), ("y", 1.0)]);
        x.set_total(2);
        x.add(1);
        assert_eq!(progress.fraction(), 0.5 + 0.5 * 0.25);
        y.finish();
        assert_eq!(progress.fraction(), 0.5 + 0.5 * 0.75);
    }

    #[test]
    fn one_step_follows_another() {
        let progress = Progress::new("p");
        let [a, b] = progress.steps([("a", 1.0), ("b", 1.0)]);
        a.start().then(&b);
        let steps = progress.snapshot().steps;
        assert!(steps[0].started <= steps[0].finished && steps[0].started.is_some());
        assert!(steps[1].started.is_some() && steps[1].finished.is_none());
        assert_eq!((a.state(), b.state()), (State::Finished, State::Running));
        assert_eq!(progress.fraction(), 0.5);
    }

    #[test]
    fn finishing_finishes_the_steps() {
        let progress = Progress::new("p");
        let [a] = progress.steps([("a", 1.0)]);
        a.start();
        progress.finish();
        assert_eq!(a.state(), State::Finished);
        // A finished task is not restarted.
        a.start();
        assert_eq!(a.state(), State::Finished);
    }

    #[test]
    fn counting_is_never_more_than_all() {
        let progress = Progress::new("p");
        progress.set_total(2);
        progress.add(5);
        assert_eq!(progress.fraction(), 1.0);
        let none = Progress::new("q");
        assert_eq!(none.fraction(), 0.0);
    }

    #[test]
    fn steps_without_weight_count_alike() {
        let progress = Progress::new("p");
        let [a, _b] = progress.steps([("a", 0.0), ("b", f64::NAN)]);
        a.finish();
        assert_eq!(progress.fraction(), 0.5);
    }

    #[test]
    fn snapshots_hold_the_tree() {
        let progress = Progress::new("p");
        let [a, b] = progress.steps([("a", 2.0), ("b", 1.0)]);
        a.start().set_total(3);
        a.add(3);
        let snapshot = progress.snapshot();
        assert_eq!(snapshot.steps.len(), 2);
        assert_eq!(snapshot.steps[0].state, State::Running);
        assert_eq!(snapshot.steps[0].fraction, 1.0);
        assert_eq!(snapshot.steps[1].name, "b");
        assert!((snapshot.fraction - 2.0 / 3.0).abs() < 1e-12);
        drop(b);
    }

    #[test]
    fn counting_from_many_threads() {
        let progress = Progress::new("p");
        progress.set_total(8000);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let progress = progress.clone();
                scope.spawn(move || (0..1000).for_each(|_| progress.add(1)));
            }
        });
        assert_eq!(progress.fraction(), 1.0);
    }
}
