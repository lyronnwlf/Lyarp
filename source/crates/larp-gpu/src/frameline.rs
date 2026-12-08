//! Opt-in, once-per-second presentation and memory statistics.

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("LARP_FRAME_LINE")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
    })
}

struct Window {
    start: Instant,
    presents: u64,
}

pub(crate) fn presented() {
    if !enabled() {
        return;
    }
    static WINDOW: OnceLock<Mutex<Window>> = OnceLock::new();
    let window = WINDOW.get_or_init(|| Mutex::new(Window { start: Instant::now(), presents: 0 }));
    let mut window = window.lock().unwrap_or_else(|e| e.into_inner());
    window.presents += 1;
    let elapsed = window.start.elapsed();
    if elapsed < Duration::from_secs(1) {
        return;
    }
    let frames = window.presents;
    window.start = Instant::now();
    window.presents = 0;
    drop(window);

    let mb = |bytes: u64| bytes >> 20;
    let account = crate::hostmem::now();
    let mut line = format!(
        "frame_line present_fps={:.2} presents={} card_mb={} host_mb={} kept_mb={} scratch_allocations={} scratch_allocated_mb={}",
        frames as f64 / elapsed.as_secs_f64(),
        frames,
        mb(account.total(crate::hostmem::Place::Card)),
        mb(account.total(crate::hostmem::Place::Pc)),
        mb(crate::mips::kept_bytes()),
        crate::host::SCRATCH_ON_CARD[0].load(Ordering::Relaxed),
        mb(crate::host::SCRATCH_ON_CARD[1].load(Ordering::Relaxed)),
    );
    if let Some(f) = crate::cardmem::figures() {
        line.push_str(&format!(" budget_mb={} used_mb={} target_mb={}", mb(f.budget), mb(f.used), mb(f.target())));
    }
    // `blocks` scans the allocator's heaps, so this is only done while the
    // opt-in line is emitted, not on every present.
    if let Some([blocks, pooled, all, spare]) = crate::texheap::blocks() {
        line.push_str(&format!(
            " texheap_blocks={blocks} texheap_pooled_mb={} texheap_all_mb={} texheap_spare_mb={}",
            mb(pooled), mb(all), mb(spare)
        ));
    }
    let [made, loaded, making, waiting] = crate::pipeline::host_counts();
    line.push_str(&format!(
        " pipeline_made_total={made} pipeline_loaded_total={loaded} pipeline_making={making} pipeline_waiting={waiting}"
    ));
    tracing::info!("{line}");
}
