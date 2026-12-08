//! CPU milliseconds by component (`LARP_COMPONENT_MS=1`).
//!
//! Vertex v2.0.1 includes a sampling profiler. This separate instrument
//! measures elapsed wall time in selected scopes, including time blocked
//! or descheduled; it does not measure CPU time or identify thread groups.
//! Totals report milliseconds per frame, calls per frame and longest call.
//!
//! Off unless `LARP_COMPONENT_MS` is set to anything but `0`. With it
//! off a [`Span`] holds no clock and its drop returns at once.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Whether components are timed (`LARP_COMPONENT_MS`).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_COMPONENT_MS").is_ok_and(|value| !value.is_empty() && value != "0")
    })
}

/// One timed stretch of a component. Dropped at its end.
pub(crate) struct Span {
    name: &'static str,
    at: Option<Instant>,
}

/// Times the component from here to the end of the guard's scope.
pub(crate) fn span(name: &'static str) -> Span {
    Span { name, at: on().then(Instant::now) }
}

impl Drop for Span {
    fn drop(&mut self) {
        let Some(at) = self.at else { return };
        record_since(self.name, at);
    }
}

/// Records elapsed wall time from an opt-in event timestamp.
pub(crate) fn record_since(name: &'static str, at: Instant) {
    let ns = at.elapsed().as_nanos();
    let mut totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    let stat = totals.by.entry(name).or_default();
    stat.ns += ns;
    stat.calls += 1;
    stat.longest = stat.longest.max(ns);
}

/// Records a completed lifecycle interval separately from per-frame work.
pub(crate) fn latency_since(name: &'static str, at: Instant) {
    let ns = at.elapsed().as_nanos();
    let mut totals = LATENCIES.lock().unwrap_or_else(|e| e.into_inner());
    let stat = totals.entry(name).or_default();
    stat.ns += ns;
    stat.calls += 1;
    stat.longest = stat.longest.max(ns);
}

#[derive(Clone, Copy, Default)]
struct Stat {
    ns: u128,
    calls: u64,
    longest: u128,
}

#[derive(Default)]
struct Totals {
    by: BTreeMap<&'static str, Stat>,
    frames: u64,
}

static TOTALS: Mutex<Totals> = Mutex::new(Totals { by: BTreeMap::new(), frames: 0 });
static LATENCIES: Mutex<BTreeMap<&'static str, Stat>> = Mutex::new(BTreeMap::new());

/// How many reports have been made: the frame line's. Only the last one
/// carries the table.
static REPORTS: AtomicU64 = AtomicU64::new(0);
/// The report every this many of the frame line's.
const REPORT_EVERY: u64 = 5;

/// At each frame presented, beside the card's own count.
pub(crate) fn frame() {
    if !on() {
        return;
    }
    TOTALS.lock().unwrap_or_else(|e| e.into_inner()).frames += 1;
}

impl Totals {
    /// The report's text for these totals, or none before a frame.
    fn lines(&self) -> Option<String> {
        if self.by.is_empty() || self.frames == 0 {
            return None;
        }
        let frames = self.frames as f64;
        let mut rows: Vec<(f64, &'static str, &Stat)> = self
            .by
            .iter()
            .map(|(name, stat)| (stat.ns as f64 / 1e6 / frames, *name, stat))
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let rows: Vec<String> = rows
            .into_iter()
            .map(|(ms, name, stat)| {
                format!(
                    "{name} {ms:.3} ms ({:.1} calls, {:.3} longest)",
                    stat.calls as f64 / frames,
                    stat.longest as f64 / 1e6
                )
            })
            .collect();
        Some(format!(
            "elapsed time by component (LARP_COMPONENT_MS), per frame over {frames:.0} frames: {}",
            rows.join("; ")
        ))
    }
}

/// Prints the window every fifth frame line, then begins another.
pub(crate) fn report() {
    if !on() {
        return;
    }
    if REPORTS.fetch_add(1, Ordering::Relaxed) % REPORT_EVERY != 0 {
        return;
    }
    let mut totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(line) = totals.lines() {
        tracing::info!("{line}");
    }
    *totals = Totals { by: BTreeMap::new(), frames: 0 };
    drop(totals);
    let mut latencies = LATENCIES.lock().unwrap_or_else(|e| e.into_inner());
    for (name, stat) in latencies.iter() {
        if stat.calls != 0 {
            tracing::info!(
                events = stat.calls,
                mean_ms = stat.ns as f64 / stat.calls as f64 / 1e6,
                longest_ms = stat.longest as f64 / 1e6,
                "texture lifecycle elapsed: {name}"
            );
        }
    }
    latencies.clear();
}

#[cfg(test)]
mod tests {
    use super::Totals;

    fn add(totals: &mut Totals, name: &'static str, ns: u128) {
        let stat = totals.by.entry(name).or_default();
        stat.ns += ns;
        stat.calls += 1;
        stat.longest = stat.longest.max(ns);
    }

    #[test]
    fn report_is_per_frame_and_heaviest_first() {
        let mut totals = Totals::default();
        totals.frames = 4;
        add(&mut totals, "mip copy", 8_000_000);
        add(&mut totals, "mip copy", 4_000_000);
        add(&mut totals, "pipeline wait", 1_000_000);
        let line = totals.lines().expect("a report");
        assert!(line.contains("per frame over 4 frames"), "{line}");
        assert!(line.contains("mip copy 3.000 ms (0.5 calls, 8.000 longest)"), "{line}");
        assert!(line.contains("pipeline wait 0.250 ms"), "{line}");
        let mip = line.find("mip copy").expect("mip copy");
        let wait = line.find("pipeline wait").expect("pipeline wait");
        assert!(mip < wait, "heaviest first: {line}");
    }

    #[test]
    fn nothing_timed_is_no_report() {
        assert!(Totals::default().lines().is_none());
        let mut totals = Totals::default();
        add(&mut totals, "submit", 1);
        assert!(totals.lines().is_none(), "no frame, no per-frame figure");
    }
}
