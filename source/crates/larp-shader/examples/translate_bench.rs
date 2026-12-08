//! Times the translation of containers kept in a `created-shaders.bin` store,
//! and with `--pso` the driver's own compile of the translated program; with
//! `--all` it walks every container of the store instead, which prewarms the
//! driver's shader cache for the whole set while the title is not running.
//!
//! ```text
//! cargo run --release -p larp-shader --features host --example translate_bench -- \
//!     <created-shaders.bin> [--pso] [--all] [--threads N] [--limit N] [hash...]
//! ```
//!
//! The store is the tag `VICPSHD1` and then each container behind its length
//! (`crates/larp-gpu/src/pipeline/created.rs`); a container's name is the
//! first 16 hex digits of its BLAKE3, which is what a pipeline's shaders are
//! logged with (`pipeline: slow to make`). Every container is translated
//! afresh, so what is printed is the translator's own time; the `--pso` time
//! is `ID3D12Device::CreateComputePipelineState` of that translation on the
//! default adapter. The driver keeps the compile in its own cache
//! (`%LOCALAPPDATA%\AMD\DxcCache`): the same program compiled again takes
//! 0.00 s, which is why a prewarmed set costs the title nothing.

use std::collections::HashSet;
use std::io::{BufReader, Read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

struct Counts {
    translated: AtomicU64,
    compiled: AtomicU64,
    translate_ms: AtomicU64,
    driver_ms: AtomicU64,
    worst_translate: Mutex<f64>,
    worst_driver: Mutex<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| -> Option<String> {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
    };
    let pso = flag("--pso");
    let all = flag("--all");
    let threads = value("--threads").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
    let limit = value("--limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(usize::MAX);
    let consumed: HashSet<usize> = [Some("--threads"), Some("--limit")]
        .into_iter()
        .flatten()
        .filter_map(|name| args.iter().position(|a| a == name).map(|i| i + 1))
        .collect();
    let positional: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && !consumed.contains(i))
        .map(|(_, a)| a)
        .collect();
    let Some(path) = positional.first() else {
        panic!("usage: <created-shaders.bin> [--pso] [--all] [--threads N] [--limit N] [hash...]");
    };
    let mut wanted: HashSet<String> = positional
        .iter()
        .skip(1)
        .filter(|h| h.len() == 16 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .map(|h| h.to_string())
        .collect();
    if !all && wanted.is_empty() {
        panic!("give hashes, or --all to walk the store");
    }
    println!(
        "store {path}: {} wanted, threads {threads}, driver compiles {}",
        if all { "every container".to_owned() } else { format!("{}", wanted.len()) },
        pso
    );

    let mut reader = BufReader::with_capacity(1 << 20, std::fs::File::open(path).expect("the store"));
    let mut tag = [0u8; 8];
    reader.read_exact(&mut tag).expect("the store's tag");
    assert_eq!(&tag, b"VICPSHD1", "not a created-shaders.bin");

    #[cfg(feature = "host")]
    let devices: Vec<larp_shader::emit::host::Host> = if pso {
        (0..threads)
            .map(|_| larp_shader::emit::host::Host::new().unwrap_or_else(|e| panic!("no device: {e}")))
            .collect()
    } else {
        Vec::new()
    };
    #[cfg(not(feature = "host"))]
    let devices: Vec<()> = {
        if pso {
            println!("built without the host feature: no driver compiles");
        }
        Vec::new()
    };

    let counts = Counts {
        translated: AtomicU64::new(0),
        compiled: AtomicU64::new(0),
        translate_ms: AtomicU64::new(0),
        driver_ms: AtomicU64::new(0),
        worst_translate: Mutex::new(0.0),
        worst_driver: Mutex::new(0.0),
    };
    let queue: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
    let stop = AtomicBool::new(false);
    let mut seen = 0usize;
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (queue, counts, devices) = (&queue, &counts, &devices);
            let stop = &stop;
            scope.spawn(move || loop {
                let job = queue.lock().unwrap().pop();
                let Some(container) = job else {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                let began = Instant::now();
                let Ok(shader) = larp_shader::emit::translate(&container) else {
                    continue;
                };
                let took = began.elapsed().as_secs_f64();
                counts.translated.fetch_add(1, Ordering::Relaxed);
                counts.translate_ms.fetch_add((took * 1000.0) as u64, Ordering::Relaxed);
                if took > *counts.worst_translate.lock().unwrap() {
                    *counts.worst_translate.lock().unwrap() = took;
                }
                #[cfg(feature = "host")]
                if let Some(device) = devices.get(thread) {
                    if shader.stage == larp_shader::HwStage::Cs {
                        let began = Instant::now();
                        if device.compute_pipeline(&shader).is_ok() {
                            let took = began.elapsed().as_secs_f64();
                            counts.compiled.fetch_add(1, Ordering::Relaxed);
                            counts.driver_ms.fetch_add((took * 1000.0) as u64, Ordering::Relaxed);
                            if took > *counts.worst_driver.lock().unwrap() {
                                *counts.worst_driver.lock().unwrap() = took;
                            }
                        }
                    }
                }
                #[cfg(not(feature = "host"))]
                let _ = (thread, devices);
            });
        }
        while (all || !wanted.is_empty()) && seen < limit {
            let mut length = [0u8; 4];
            if reader.read_exact(&mut length).is_err() {
                break;
            }
            let len = u32::from_le_bytes(length) as usize;
            let mut container = vec![0u8; len];
            reader.read_exact(&mut container).expect("a whole container");
            seen += 1;
            if !all {
                let mut hasher = blake3::Hasher::new();
                hasher.update(&container);
                let hash = hasher.finalize().to_hex()[..16].to_owned();
                if !wanted.remove(&hash) {
                    continue;
                }
            }
            while queue.lock().unwrap().len() >= threads * 4 {
                std::thread::sleep(Duration::from_millis(5));
            }
            queue.lock().unwrap().push(container);
            if seen % 250 == 0 {
                report(&counts, pso);
            }
        }
        stop.store(true, Ordering::Relaxed);
    });
    report(&counts, pso);
    println!("read {seen} containers");
}

fn report(counts: &Counts, pso: bool) {
    let translated = counts.translated.load(Ordering::Relaxed).max(1);
    let mut line = format!(
        "translated {} (avg {:.2}s, worst {:.2}s)",
        counts.translated.load(Ordering::Relaxed),
        counts.translate_ms.load(Ordering::Relaxed) as f64 / 1000.0 / translated as f64,
        *counts.worst_translate.lock().unwrap()
    );
    if pso {
        let compiled = counts.compiled.load(Ordering::Relaxed).max(1);
        line.push_str(&format!(
            "; driver compiles {} (avg {:.2}s, worst {:.2}s)",
            counts.compiled.load(Ordering::Relaxed),
            counts.driver_ms.load(Ordering::Relaxed) as f64 / 1000.0 / compiled as f64,
            *counts.worst_driver.lock().unwrap()
        ));
    }
    println!("{line}");
}
