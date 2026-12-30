//! What takes long, and what the user gets to know about it.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use super::art::Icon;
use super::{App, hints};
use crate::system::key;

/// Compressing a save needs half of it. Without optimizations, as in the tests, much more.
const STACK: usize = if cfg!(debug_assertions) { 1024 } else { 128 } * 1024;
/// How many of the games found are kept, to be shown.
const PAGE: usize = 15;
/// Frames before a window appears, so that none flashes for what is quick.
const SOON: u32 = 12;

/// Shared by the thread that works and the one that draws.
pub struct Progress {
    pub(super) kind: Kind,
    step: Mutex<Step>,
    stop: AtomicBool,
    frames: AtomicU32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Takes both screens, and shows the games as they are found.
    Reading,
    /// A window over the rest. The user may stop it or not.
    Window { can_stop: bool },
}

pub struct Step {
    pub what: &'static str,
    /// What it is at.
    pub line: String,
    /// What it is good for, if that is not clear.
    pub why: &'static str,
    pub done: usize,
    /// 0 as long as nobody can tell.
    pub total: usize,
    /// `None` as long as nobody can tell.
    pub left: Option<Duration>,
    /// The icons of the last games, and how many there are in all.
    pub icons: Vec<Icon>,
    pub games: usize,
    began: Instant,
}

impl Progress {
    fn with(kind: Kind, what: &'static str) -> Self {
        Self {
            kind,
            step: Mutex::new(Step {
                what,
                line: String::new(),
                why: "",
                done: 0,
                total: 0,
                left: None,
                icons: Vec::new(),
                games: 0,
                began: Instant::now(),
            }),
            stop: AtomicBool::new(false),
            frames: AtomicU32::new(0),
        }
    }

    pub fn reading(what: &'static str) -> Self {
        Self::with(Kind::Reading, what)
    }

    /// For what has to come to its end.
    pub fn new(what: &'static str) -> Self {
        Self::with(Kind::Window { can_stop: false }, what)
    }

    /// For what the user may stop.
    pub fn stoppable(what: &'static str) -> Self {
        Self::with(Kind::Window { can_stop: true }, what)
    }

    pub fn step(&self) -> MutexGuard<'_, Step> {
        self.step.lock().expect("no thread has failed")
    }

    /// Another part of the work begins.
    pub fn say(&self, what: &'static str) {
        let mut step = self.step();
        (step.what, step.why) = (what, "");
        step.line.clear();
        (step.done, step.total, step.left) = (0, 0, None);
        step.began = Instant::now();
    }

    /// Returns whether to go on.
    pub fn update(&self, done: usize, total: usize) -> bool {
        /// Before this, nothing can be said about the rest.
        const LEAST: Duration = Duration::from_millis(1500);
        let mut step = self.step();
        (step.done, step.total) = (done, total);
        let elapsed = step.began.elapsed();
        step.left = (elapsed > LEAST && done > 0 && total > done)
            .then(|| elapsed * (total - done) as u32 / done as u32);
        !self.is_stopped()
    }

    pub fn found(&self, icon: Icon) {
        let mut step = self.step();
        if step.games.is_multiple_of(PAGE) {
            step.icons.clear();
        }
        step.icons.push(icon);
        step.games += 1;
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Counts a frame. Returns whether there is something to show.
    pub(super) fn is_due(&self) -> bool {
        self.frames.fetch_add(1, Ordering::Relaxed) >= SOON
    }

    pub(super) fn frames(&self) -> u32 {
        self.frames.load(Ordering::Relaxed)
    }

    /// As if it had been going on for a while.
    #[doc(hidden)]
    pub fn at_once(self) -> Self {
        self.frames.store(SOON, Ordering::Relaxed);
        self
    }
}

impl App<'_> {
    /// Does something in another thread. Meanwhile the screen shows how it goes, and the user
    /// may stop it.
    pub(super) fn wait<T: Send>(
        &mut self,
        progress: &Progress,
        work: impl FnOnce(&Self) -> T + Send,
    ) -> T {
        let app = &*self;
        let can_stop = !matches!(progress.kind, Kind::Window { can_stop: false });
        let (result, is_closing) = thread::scope(|scope| {
            let worker = thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, move || work(app))
                .expect("there is memory for a thread");
            let (mut is_closing, mut was_released) = (false, false);
            while !worker.is_finished() {
                let input = app.system.input();
                is_closing |= input.is_closing;
                let hints = match progress.kind {
                    Kind::Reading => hints::reading(app.text()),
                    Kind::Window { .. } => hints::wait(app.text()),
                };
                let is_on_hint = input.stylus.is_some_and(|(x, y)| hints.at(x, y).is_some());
                // Not if that is still what began the work, such as B in the slots.
                let asks_to_stop = input.held & key::B != 0 || is_on_hint;
                was_released |= !asks_to_stop;
                if is_closing || can_stop && was_released && asks_to_stop {
                    progress.stop();
                }
                app.draw(Some(progress));
            }
            (worker.join().expect("it has not failed"), is_closing)
        });
        self.is_closing |= is_closing;
        // Whatever was held is over.
        self.gestures.ignore_stylus();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_page() {
        let progress = Progress::reading("");
        for _ in 0..33 {
            progress.found(Icon::Missing);
        }
        let step = progress.step();
        assert_eq!((step.icons.len(), step.games), (3, 33));
    }

    #[test]
    fn tells_how_long_is_left() {
        let progress = Progress::new("");
        assert!(progress.update(1, 4));
        assert_eq!(progress.step().left, None);
        progress.step().began = Instant::now() - Duration::from_secs(10);
        progress.update(1, 4);
        let left = progress.step().left.unwrap().as_secs();
        assert!((30..32).contains(&left), "{left}");
        progress.update(4, 4);
        assert_eq!(progress.step().left, None);
        // The next part has a time of its own.
        progress.say("");
        progress.update(1, 4);
        assert_eq!(progress.step().left, None);
        progress.stop();
        assert!(!progress.update(1, 4));
    }
}
