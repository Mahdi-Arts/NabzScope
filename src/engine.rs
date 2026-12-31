//! The sampling thread. The window, the recorder and the remote view all read
//! what it publishes, so nothing is ever measured twice.

use crate::linux::Sampler;
use crate::model::{Reading, Snapshot};
use crate::recorder::Writer;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Retain at most an hour at the fastest supported sampling cadence.
pub const HISTORY: usize = 14_401;
const HISTORY_BYTES: usize = 64 * 1024 * 1024;

struct HistoryEntry {
    at: Instant,
    bytes: usize,
    snapshot: Arc<Snapshot>,
}

#[derive(Default)]
struct HistoryBuffer {
    entries: VecDeque<HistoryEntry>,
    retained_bytes: usize,
}

impl HistoryBuffer {
    fn push(&mut self, snapshot: Arc<Snapshot>, at: Instant, age: Duration) {
        let bytes = history_cost(&snapshot);
        self.push_costed(snapshot, at, bytes, age, HISTORY, HISTORY_BYTES);
    }

    fn prune_age(&mut self, at: Instant, age: Duration) {
        while self.entries.front().is_some_and(|first|
            at.saturating_duration_since(first.at) > age) {
            let first = self.entries.pop_front().expect("front exists");
            self.retained_bytes -= first.bytes;
        }
    }

    fn push_costed(&mut self, snapshot: Arc<Snapshot>, at: Instant, bytes: usize,
                   age: Duration, count: usize, budget: usize) {
        // Evict old/over-budget history only. An individually oversized sample
        // remains available via latest and recording, not from the history ring.
        while let Some(first) = self.entries.front() {
            if at.saturating_duration_since(first.at) <= age
                && (bytes > budget || (self.entries.len() < count
                    && self.retained_bytes <= budget - bytes)) {
                break;
            }
            let first = self.entries.pop_front().expect("front exists");
            self.retained_bytes -= first.bytes;
        }
        if bytes <= budget && count > 0 {
            self.entries.push_back(HistoryEntry { at, bytes, snapshot });
            self.retained_bytes += bytes;
        }
    }
}

/// Conservatively estimate retained heap storage, using capacities and
/// counting shared ProcFacts against each entry. This is not total process RSS:
/// external Arc clones, allocator overhead, UI buffers and latest are separate.
fn history_cost(s: &Snapshot) -> usize {
    fn vec_cost<T>(v: &Vec<T>) -> usize {
        v.capacity().saturating_mul(std::mem::size_of::<T>())
    }
    fn opt_string(s: &Option<String>) -> usize {
        s.as_ref().map_or(0, String::capacity)
    }
    fn reading_cost(r: &Reading<f32>) -> usize {
        match r { Reading::Denied(s) => s.capacity(), _ => 0 }
    }
    let mut n = std::mem::size_of::<Snapshot>() + std::mem::size_of::<HistoryEntry>() + 64;
    let mut add = |v: usize| n = n.saturating_add(v);
    add(vec_cost(&s.cpu.cores));
    add(vec_cost(&s.disks));
    for d in &s.disks { add(d.name.capacity()); }
    add(vec_cost(&s.nets));
    for d in &s.nets { add(d.name.capacity()); }
    add(vec_cost(&s.gpus));
    for g in &s.gpus { add(g.name.capacity()); add(g.driver.capacity()); add(reading_cost(&g.busy)); }
    add(vec_cost(&s.npus));
    for g in &s.npus { add(g.name.capacity()); add(reading_cost(&g.busy)); }
    add(vec_cost(&s.temps));
    for t in &s.temps { add(t.chip.capacity()); add(t.label.capacity()); }
    add(vec_cost(&s.fans));
    for f in &s.fans { add(f.label.capacity()); }
    add(reading_cost(&s.power.watts));
    add(s.power.source.capacity());
    add(vec_cost(&s.power.domains));
    for (name, _) in &s.power.domains { add(name.capacity()); }
    add(vec_cost(&s.power.batteries));
    for b in &s.power.batteries { add(b.name.capacity()); add(b.status.capacity()); }
    for v in [&s.power.profile, &s.power.governor, &s.power.driver, &s.power.preference] {
        add(opt_string(v));
    }
    add(vec_cost(&s.procs));
    for p in &s.procs {
        add(std::mem::size_of_val(p.facts.as_ref()) + 32);
        for name in [&p.facts.name, &p.facts.cmdline, &p.facts.exe, &p.facts.user] { add(name.capacity()); }
        add(opt_string(&p.facts.app));
        for r in [&p.read_bps, &p.write_bps, &p.net_bps, &p.gpu] { add(reading_cost(r)); }
    }
    n
}

#[derive(Default)]
pub struct Shared {
    pub interval_ms: AtomicU64,
    pub include_self: AtomicBool,
    history_s: AtomicU64,
    stop: AtomicBool,
    latest: Mutex<Option<Arc<Snapshot>>>,
    history: Mutex<HistoryBuffer>,
    // The same mutex serializes condition checks, settings changes and stop.
    wait_lock: Mutex<()>,
    wait_cv: Condvar,
    recorder: Mutex<Option<Writer>>,
}

/// A panic elsewhere must not take the readings down with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// Apply new sampling preferences; wake only when the rate changes.
    /// Holding the same mutex as the waiter prevents a missed wake.
    pub fn set_sampling(&self, interval_ms: u64, include_self: bool, history_s: u32) {
        let _guard = lock(&self.wait_lock);
        let interval_ms = interval_ms.clamp(250, 10_000);
        let changed = self.interval_ms.swap(interval_ms, Relaxed) != interval_ms;
        self.include_self.store(include_self, Relaxed);
        if changed { self.wait_cv.notify_one(); }
        let history_s = history_s.clamp(30, 3600) as u64;
        // Serialize retention changes with publish and prune immediately.
        let mut history = lock(&self.history);
        self.history_s.store(history_s, Relaxed);
        history.prune_age(Instant::now(), Duration::from_secs(history_s));
    }

    fn request_stop(&self) {
        let _guard = lock(&self.wait_lock);
        self.stop.store(true, Relaxed);
        self.wait_cv.notify_all();
    }

    pub fn latest(&self) -> Option<Arc<Snapshot>> {
        lock(&self.latest).clone()
    }
    /// Conservative retained history allocation estimate; not process RSS/PSS.
    pub fn estimated_history_bytes(&self) -> usize { lock(&self.history).retained_bytes }

    pub fn history(&self) -> Vec<Arc<Snapshot>> {
        let mut history = lock(&self.history);
        let age = Duration::from_secs(self.history_s.load(Relaxed).clamp(30, 3600));
        history.prune_age(Instant::now(), age);
        history.entries.iter().map(|e| e.snapshot.clone()).collect()
    }
    /// Adds a sample as if it had just been measured.
    pub fn publish(&self, s: Snapshot) {
        let slim = Arc::new(s.slim(12));
        let mut failed = false;
        if let Some(w) = lock(&self.recorder).as_mut() {
            failed = w.push(&slim).is_err();
        }
        if failed {
            // Disk full or folder removed: stop here so the part already saved stays good.
            let _ = self.stop_recording();
        }
        {
            let mut history = lock(&self.history);
            let age = Duration::from_secs(self.history_s.load(Relaxed).clamp(30, 3600));
            history.push(slim, Instant::now(), age);
        }
        *lock(&self.latest) = Some(Arc::new(s));
    }
    pub fn start_recording(&self) -> Result<PathBuf, String> {
        let w = Writer::create(&crate::paths::recordings(), self.interval_ms.load(Relaxed)).map_err(|e| format!("Couldn't start recording: {e}"))?;
        let p = w.path.clone();
        *lock(&self.recorder) = Some(w);
        Ok(p)
    }
    pub fn stop_recording(&self) -> Option<Result<PathBuf, String>> {
        let w = lock(&self.recorder).take()?;
        Some(w.finish().map_err(|e| format!("Couldn't finish the recording: {e}")))
    }
    /// (seconds recorded, frames) while recording.
    pub fn recording(&self) -> Option<(f64, usize)> {
        lock(&self.recorder).as_ref().map(|w| (w.seconds(), w.frames))
    }
}

pub struct Engine {
    pub shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Engine {
    pub fn start(interval_ms: u64, include_self: bool, history_s: u32, wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Shared { interval_ms: interval_ms.into(), include_self: include_self.into(), history_s: (history_s.clamp(30, 3600) as u64).into(), ..Default::default() });
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("sampler".into())
            .spawn(move || {
                let mut sampler = Sampler::new();
                // Two quick samples, so the first screen has rates instead of blanks.
                sampler.sample(true);
                wait_until(&s, Instant::now(), Some(Duration::from_millis(250)));
                while !s.stop.load(Relaxed) {
                    let t = Instant::now();
                    s.publish(sampler.sample(s.include_self.load(Relaxed)));
                    wake();
                    wait_until(&s, t, None);
                }
            })
            .ok();
        Self { shared, thread }
    }
}

/// Sleep until the sample-start deadline or a stop/settings notification.
/// Recompute the current interval after each wake, so settings changes apply
/// promptly without extra samples and spurious wakes cannot shorten cadence.
/// A fixed deadline is used only for the unpublished warm-up sample.
fn wait_until(s: &Shared, start: Instant, fixed: Option<Duration>) {
    let mut guard = lock(&s.wait_lock);
    while !s.stop.load(Relaxed) {
        let every = fixed.unwrap_or_else(|| Duration::from_millis(
            s.interval_ms.load(Relaxed).clamp(250, 10_000)));
        let left = every.saturating_sub(start.elapsed());
        if left.is_zero() { break; }
        guard = s.wait_cv.wait_timeout(guard, left)
            .unwrap_or_else(|poisoned| poisoned.into_inner()).0;
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.request_stop();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let _ = self.shared.stop_recording();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_age_count_budget_and_oversized() {
        let mut h = HistoryBuffer::default();
        let t = Instant::now();
        let age = Duration::from_secs(10);
        let snap = |generation| Arc::new(Snapshot { generation, ..Default::default() });
        h.push_costed(snap(1), t, 3, age, 3, 8);
        h.push_costed(snap(2), t + Duration::from_secs(1), 3, age, 3, 8);
        h.push_costed(snap(3), t + Duration::from_secs(2), 3, age, 3, 8);
        assert_eq!(h.retained_bytes, 6);
        assert_eq!(h.entries.front().unwrap().snapshot.generation, 2);
        h.push_costed(snap(4), t + Duration::from_secs(12), 1, age, 1, 8);
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries.front().unwrap().snapshot.generation, 4);
        h.push_costed(snap(5), t + Duration::from_secs(13), 9, age, 1, 8);
        assert_eq!(h.retained_bytes, 1);
        assert_eq!(h.entries.front().unwrap().snapshot.generation, 4);
    }

    #[test]
    fn history_setting_shortens_retention_immediately() {
        let s = Shared::default();
        s.set_sampling(1000, true, 3600);
        let now = Instant::now();
        let mut h = lock(&s.history);
        h.push_costed(Arc::new(Snapshot::default()), now - Duration::from_secs(60),
            1, Duration::from_secs(3600), HISTORY, HISTORY_BYTES);
        drop(h);
        assert_eq!(s.history().len(), 1);
        s.set_sampling(1000, true, 30);
        assert!(s.history().is_empty());
        assert_eq!(lock(&s.history).retained_bytes, 0);
    }

    #[test]
    fn history_estimate_counts_strings_and_vectors() {
        let mut snap = Snapshot::default();
        let empty = history_cost(&snap);
        let mut name = String::with_capacity(1024);
        name.push_str("test");
        snap.nets.push(crate::model::Net { name, ..Default::default() });
        assert!(history_cost(&snap) >= empty + 1024);
    }

    #[test]
    fn condition_wait_observes_preexisting_stop() {
        let s = Shared::default();
        s.request_stop();
        wait_until(&s, Instant::now(), Some(Duration::from_secs(10)));
        assert!(s.stop.load(Relaxed));
    }

    #[test]
    fn interval_change_wakes_long_wait() {
        let s = Arc::new(Shared::default());
        s.set_sampling(10_000, true, 120);
        let thread_s = s.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let start = Instant::now() - Duration::from_secs(1);
            wait_until(&thread_s, start, None);
            let _ = tx.send(());
        });
        // No lost wake whether the waiter has acquired its lock yet or not.
        s.set_sampling(250, true, 120);
        let result = rx.recv_timeout(Duration::from_secs(2));
        s.request_stop();
        thread.join().unwrap();
        assert!(result.is_ok());
    }
}
