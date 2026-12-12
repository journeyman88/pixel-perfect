// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The loop of `pixel-perfect watch`, independent of the file watcher.
//!
//! The CLI feeds [`Signal`]s into a channel: [`Signal::Changed`] when the file
//! watcher reports an event for the worksheet (see [`concerns`]), and
//! [`Signal::Stop`] on Ctrl+C. [`run`] turns them into renders, one at a
//! time, so tests can drive it with a plain channel and no real watcher.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Something the watch loop reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// The worksheet may have changed, been replaced or been removed.
    Changed,
    /// Stop watching (Ctrl+C).
    Stop,
}

/// What the watch loop does, provided by the caller.
pub trait Session {
    /// Whether the worksheet currently exists.
    fn exists(&self) -> bool;
    /// Renders the worksheet and reports the outcome.
    fn render(&mut self);
    /// Reports that the worksheet is missing.
    fn missing(&mut self);
}

/// True if an event on `paths` concerns the worksheet called `name`. Events
/// on other files of the watched directory, such as the render's own
/// `manifest.json`, are ignored.
pub fn concerns(name: &OsStr, paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| p.file_name() == Some(name))
}

/// Renders once, then once more after each burst of changes, until a
/// [`Signal::Stop`] arrives or the channel is closed.
///
/// After a [`Signal::Changed`], the loop waits until no further change
/// arrives for `quiet`, then renders once: a burst gives a single render,
/// after its last change. Every change restarts the quiet interval but not
/// the deadline, `max_wait` after the first change of the burst, so changes
/// that never pause still give a render at least every `max_wait`. Changes
/// that arrive during a render stay queued and start the next burst. A
/// [`Signal::Stop`] while waiting returns at once, without rendering.
///
/// When the worksheet does not exist, [`Session::missing`] is called once,
/// and the next render happens when it exists again.
pub fn run(
    signals: &Receiver<Signal>,
    quiet: Duration,
    max_wait: Duration,
    session: &mut impl Session,
) {
    session.render();
    let mut reported_missing = false;
    while let Ok(first) = signals.recv() {
        if first == Signal::Stop {
            return;
        }
        let deadline = Instant::now() + max_wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match signals.recv_timeout(quiet.min(left)) {
                Ok(Signal::Stop) => return,
                Ok(Signal::Changed) => continue,
                Err(RecvTimeoutError::Timeout) => break,
                // The senders are gone: render what changed, then the outer
                // `recv` ends the loop.
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if session.exists() {
            reported_missing = false;
            session.render();
        } else if !reported_missing {
            reported_missing = true;
            session.missing();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::Path;
    use std::sync::mpsc::{Sender, channel};

    // Threads can wake up much later than asked on a busy machine. So, where
    // possible, the sessions send the signals themselves, at a known point of
    // the loop; where a test needs real time, it compares measured times.

    /// A session whose worksheet always exists, logging calls.
    struct Log {
        calls: Vec<&'static str>,
    }

    impl Session for Log {
        fn exists(&self) -> bool {
            true
        }
        fn render(&mut self) {
            self.calls.push("render");
        }
        fn missing(&mut self) {
            self.calls.push("missing");
        }
    }

    fn log() -> Log {
        Log { calls: Vec::new() }
    }

    /// A session whose worksheet always exists, calling a function at each
    /// render.
    struct OnRender<F: FnMut()>(F);

    impl<F: FnMut()> Session for OnRender<F> {
        fn exists(&self) -> bool {
            true
        }
        fn render(&mut self) {
            (self.0)();
        }
        fn missing(&mut self) {
            unreachable!("the worksheet exists");
        }
    }

    /// Intervals for the tests that do not depend on timing: changes sent
    /// together are always within `SHORT`, and `LONG` is never reached.
    const SHORT: Duration = Duration::from_millis(5);
    const LONG: Duration = Duration::from_secs(10);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_burst_spread_over_time_gives_one_render_after_it() {
        // Far longer than the pauses between the changes, even late ones.
        let quiet = ms(1000);
        let (tx, rx) = channel();
        let start = Instant::now();
        let changes = tx.clone();
        let sender = std::thread::spawn(move || {
            let mut last = Duration::ZERO;
            for _ in 0..5 {
                std::thread::sleep(ms(20));
                last = start.elapsed();
                changes.send(Signal::Changed).unwrap();
            }
            last
        });
        let mut renders = Vec::new();
        let mut session = OnRender(|| {
            renders.push(start.elapsed());
            if renders.len() == 2 {
                tx.send(Signal::Stop).unwrap();
            }
        });
        run(&rx, quiet, LONG, &mut session);
        let last = sender.join().unwrap();
        assert_eq!(
            renders.len(),
            2,
            "one at start, one for the burst: {renders:?}"
        );
        // Every change restarts the quiet interval, so the render follows
        // the last one by at least that.
        assert!(
            renders[1] >= last + quiet,
            "last change {last:?}, renders {renders:?}"
        );
    }

    #[test]
    fn changes_that_never_pause_still_render_within_the_maximum_wait() {
        // At least 1 s of changes about 20 ms apart, never pausing for the
        // quiet interval. The assertions use the times the changes were
        // actually sent; `late` is how late a render may start.
        let (quiet, max_wait, late) = (ms(50), ms(300), ms(250));
        let (tx, rx) = channel();
        let start = Instant::now();
        let sender = std::thread::spawn(move || {
            let mut sent = Vec::new();
            for _ in 0..50 {
                sent.push(start.elapsed());
                tx.send(Signal::Changed).unwrap();
                std::thread::sleep(ms(20));
            }
            // Dropping `tx` ends the loop once every change is handled.
            sent
        });
        let mut renders = Vec::new();
        run(
            &rx,
            quiet,
            max_wait,
            &mut OnRender(|| renders.push(start.elapsed())),
        );
        let sent = sender.join().unwrap();
        let renders = &renders[1..];
        let last = *sent.last().unwrap();
        let during = renders.iter().filter(|&&t| t < last).count();
        assert!(during >= 2, "renders during the stream: {renders:?}");
        // Every change is followed by a render within the maximum wait.
        for &change in &sent {
            assert!(
                renders
                    .iter()
                    .any(|&t| t > change && t <= change + max_wait + late),
                "no render within the maximum wait after the change at \
                 {change:?}: changes {sent:?}, renders {renders:?}"
            );
        }
    }

    #[test]
    fn stop_while_waiting_does_not_render() {
        let (tx, rx) = channel();
        let start = Instant::now();
        let sender = std::thread::spawn(move || {
            tx.send(Signal::Changed).unwrap();
            std::thread::sleep(ms(50));
            tx.send(Signal::Stop).unwrap();
        });
        let mut session = log();
        run(&rx, LONG, LONG, &mut session);
        sender.join().unwrap();
        assert_eq!(session.calls, ["render"], "only the render at start");
        assert!(start.elapsed() < LONG / 2, "returns at once");
    }

    #[test]
    fn a_change_during_a_render_gives_one_more_render() {
        let (tx, rx) = channel();
        tx.send(Signal::Changed).unwrap();
        let mut signals = Some(tx);
        let mut renders = 0;
        let mut session = OnRender(|| {
            renders += 1;
            if renders == 2 {
                // Dropping the sender ends the loop once the change is handled.
                let signals = signals.take().unwrap();
                signals.send(Signal::Changed).unwrap();
            }
        });
        run(&rx, SHORT, LONG, &mut session);
        assert_eq!(renders, 3, "start, the first change, the change during it");
    }

    #[test]
    fn only_events_on_the_worksheet_concern_it() {
        let name = OsStr::new("hero.json");
        assert!(concerns(name, &[PathBuf::from("/work/hero.json")]));
        assert!(concerns(
            name,
            &[
                PathBuf::from("/work/hero.json.tmp"),
                PathBuf::from("/work/hero.json")
            ]
        ));
        for other in [
            "/work/manifest.json",
            "/work/sprites/hero.png",
            "/work/hero.json.tmp",
            "/work",
        ] {
            assert!(!concerns(name, &[Path::new(other).to_owned()]), "{other}");
        }
        assert!(!concerns(name, &[]));
    }

    #[test]
    fn renders_at_start_and_stops() {
        let (tx, rx) = channel();
        tx.send(Signal::Stop).unwrap();
        let mut session = log();
        run(&rx, SHORT, LONG, &mut session);
        assert_eq!(session.calls, ["render"]);
    }

    #[test]
    fn a_burst_gives_one_render() {
        let (tx, rx) = channel();
        for _ in 0..3 {
            tx.send(Signal::Changed).unwrap();
        }
        drop(tx);
        let mut session = log();
        run(&rx, SHORT, LONG, &mut session);
        assert_eq!(session.calls, ["render", "render"]);
    }

    #[test]
    fn stop_wins_over_queued_changes() {
        let (tx, rx) = channel();
        tx.send(Signal::Changed).unwrap();
        tx.send(Signal::Stop).unwrap();
        tx.send(Signal::Changed).unwrap();
        let mut session = log();
        run(&rx, SHORT, LONG, &mut session);
        assert_eq!(session.calls, ["render"]);
    }

    /// A session whose worksheet is missing the first two times the loop
    /// looks for it, then is back. Each time, it sends the next signal, so
    /// every change is handled on its own, as when they are far apart in time.
    struct Removed {
        calls: Vec<&'static str>,
        checks: Cell<usize>,
        signals: Sender<Signal>,
    }

    impl Session for Removed {
        fn exists(&self) -> bool {
            self.checks.set(self.checks.get() + 1);
            let back = self.checks.get() > 2;
            let next = if back { Signal::Stop } else { Signal::Changed };
            self.signals.send(next).unwrap();
            back
        }
        fn render(&mut self) {
            self.calls.push("render");
        }
        fn missing(&mut self) {
            self.calls.push("missing");
        }
    }

    #[test]
    fn removal_is_reported_once_then_renders_when_back() {
        let (tx, rx) = channel();
        tx.send(Signal::Changed).unwrap();
        let mut session = Removed {
            calls: Vec::new(),
            checks: Cell::new(0),
            signals: tx,
        };
        run(&rx, SHORT, LONG, &mut session);
        assert_eq!(session.checks.get(), 3);
        assert_eq!(session.calls, ["render", "missing", "render"]);
    }
}
