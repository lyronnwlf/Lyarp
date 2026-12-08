//! How soon idle CPU-side graphics memory is given back, by the PC's memory.
//!
//! Ported from `GimzzyLarpSrcV3.0.0/crates/larp-gpu/src/memory_saver.rs`
//! (GPL-3.0-or-later), which took it from StarRock's Memory Saver: on a PC
//! with 32 GiB of installed memory or less the layer's own copies of title
//! memory and the graphics driver's caches are what runs the PC out, so the
//! copies nothing names are let go after a shorter wait
//! (`crate::host::ram_idle_ms`).
//!
//! `LARP_MEMORY_SAVER` picks it by hand: `1`/`on` always, `0`/`off` never.
//! Unset, it follows the installed memory ([`automatic`]).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the installed memory says: whether the saver is on, and whether the
/// PC is one to warn about.
#[derive(Clone, Copy)]
struct RamPolicy {
    saver: bool,
    warn: bool,
}

impl RamPolicy {
    fn from_installed_kib(kib: u64) -> Self {
        const LIMIT: u64 = 32 * 1024 * 1024;
        Self {
            saver: (1..=LIMIT).contains(&kib),
            warn: (1..LIMIT).contains(&kib),
        }
    }
}

/// The installed memory's policy, asked once: 0 KiB (the call failed) reads
/// as a PC the saver is not for, though its caches still warn.
fn installed_policy() -> RamPolicy {
    static POLICY: OnceLock<RamPolicy> = OnceLock::new();
    *POLICY.get_or_init(|| {
        use windows_sys::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
        let mut kib = 0;
        // SAFETY: the API writes one u64 to our local variable.
        let ok = unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) };
        RamPolicy::from_installed_kib(if ok != 0 { kib } else { 0 })
    })
}

/// Whether the installed memory puts the saver on by itself.
pub fn automatic() -> bool {
    installed_policy().saver
}

/// Whether the PC is one whose memory the layer's copies can run out of
/// (below 32 GiB installed): the launchers say so, and the warning is theirs.
pub fn warn_low_ram() -> bool {
    installed_policy().warn
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static SET: AtomicBool = AtomicBool::new(false);

/// Sets the choice: `Some(true)`/`Some(false)` by hand (a launcher's
/// setting), `None` back to the installed memory's.
pub fn set(choice: Option<bool>) {
    ENABLED.store(choice.unwrap_or_else(automatic), Ordering::Relaxed);
    SET.store(true, Ordering::Relaxed);
}

/// `LARP_MEMORY_SAVER`'s value: `Some(true)` for `1`/`on`, `Some(false)` for
/// `0`/`off`, `None` for unset or a value that is neither (the installed
/// memory then decides).
fn parse(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// The variable's choice, read once.
fn chosen() -> bool {
    static CHOSEN: OnceLock<bool> = OnceLock::new();
    *CHOSEN.get_or_init(|| {
        let asked = std::env::var("LARP_MEMORY_SAVER").ok();
        let choice = parse(asked.as_deref()).unwrap_or_else(automatic);
        tracing::info!(
            on = choice,
            automatic = automatic(),
            asked = asked.as_deref().unwrap_or("unset"),
            "memory saver: idle copies of title memory are let go after {}{}",
            if choice { "5 s" } else { "10 s" },
            if choice { " (3 s while free RAM is low)" } else { "" }
        );
        choice
    })
}

/// Whether idle copies are let go sooner.
pub fn enabled() -> bool {
    if SET.load(Ordering::Relaxed) { ENABLED.load(Ordering::Relaxed) } else { chosen() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_saver_uses_installed_ram_through_32_gib() {
        for (gib, saver, warn) in [
            (0, false, false),
            (16, true, true),
            (24, true, true),
            (32, true, false),
            (48, false, false),
            (64, false, false),
        ] {
            let policy = RamPolicy::from_installed_kib(gib * 1024 * 1024);
            assert_eq!((policy.saver, policy.warn), (saver, warn), "{gib} GiB");
        }
        let below = RamPolicy::from_installed_kib(32 * 1024 * 1024 - 1);
        let above = RamPolicy::from_installed_kib(32 * 1024 * 1024 + 1);
        assert!(below.saver && below.warn);
        assert!(!above.saver && !above.warn);
    }

    #[test]
    fn the_variable_takes_the_two_answers() {
        assert_eq!(parse(Some("1")), Some(true));
        assert_eq!(parse(Some(" On ")), Some(true));
        assert_eq!(parse(Some("0")), Some(false));
        assert_eq!(parse(Some("off")), Some(false));
        assert_eq!(parse(Some("maybe")), None);
        assert_eq!(parse(None), None);
    }
}
