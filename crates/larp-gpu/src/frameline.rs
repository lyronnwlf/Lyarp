//! `LARP_FRAME_LINE=1`: one machine-parsable line a second, so two runs of
//! the same scene can be compared without reading the verbose logs (§9 of
//! `docs/porting-opengrip-native-pc-roadmap.md`).
//!
//! Every number here is already counted by the module that owns it; this is
//! the one place that prints them together. Off unless asked for, because a
//! line a second is noise in a log someone is reading by eye.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Presents since the last line.
static FRAMES: AtomicU64 = AtomicU64::new(0);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_FRAME_LINE", "one machine-parsable line a second")
}

/// At every Present: counted, and once a second printed.
pub(crate) fn tick() {
    if !on() {
        return;
    }
    FRAMES.fetch_add(1, Ordering::Relaxed);
    static SINCE: OnceLock<std::sync::Mutex<(Instant, u64)>> = OnceLock::new();
    let cell = SINCE.get_or_init(|| std::sync::Mutex::new((Instant::now(), 0)));
    let Ok(mut cell) = cell.lock() else {
        return;
    };
    let elapsed = cell.0.elapsed();
    if elapsed.as_millis() < 1000 {
        return;
    }
    let frames = FRAMES.swap(0, Ordering::Relaxed) + cell.1;
    *cell = (Instant::now(), 0);
    let secs = elapsed.as_secs_f64().max(1e-3);
    let fps = frames as f64 / secs;
    drop(cell);
    tracing::info!("{}", line(fps, frames));
}

/// The line itself, built from the modules that count each part.
fn line(fps: f64, frames: u64) -> String {
    let mb = |b: u64| b >> 20;
    let mut out = format!("frame_line fps={fps:.1} frames={frames}");
    if let Some(f) = crate::cardmem::figures() {
        out.push_str(&format!(
            " budget={} used={} target={}",
            mb(f.budget),
            mb(f.used),
            mb(f.target())
        ));
    }
    let a = crate::hostmem::now();
    out.push_str(&format!(
        " card_mb={} host_mb={}",
        mb(a.total(crate::hostmem::Place::Card)),
        mb(a.total(crate::hostmem::Place::Pc))
    ));
    let scratch = |i: usize| crate::host::SCRATCH_ON_CARD[i].load(Ordering::Relaxed);
    out.push_str(&format!(
        " wc_scratch={} wc_scratch_mb={}",
        scratch(0),
        mb(scratch(1))
    ));
    out.push_str(&format!(" kept_mb={}", mb(crate::mips::kept_bytes())));
    let unseen = crate::indirect::unseen();
    out.push_str(&format!(" unwatched_programs={}", unseen.len()));
    if !unseen.is_empty() {
        out.push_str(&format!(" unwatched={}", unseen.join(",")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_key_value_pairs() {
        let l = line(59.94, 60);
        let mut parts = l.split(' ');
        assert_eq!(parts.next(), Some("frame_line"));
        for part in parts {
            if part.contains(',') {
                continue; // the comma-separated program list
            }
            assert!(part.contains('='), "{part} in {l}");
        }
        assert!(l.contains("fps=59.9"), "{l}");
    }
}
