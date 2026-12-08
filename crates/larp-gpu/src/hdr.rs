//! HDR10 presentation (`LARP_HDR=1`): queries the host display's HDR luminance
//! via `IDXGIOutput6::GetDesc1` for `XDisplayTryEnableHdrMode` and configures
//! the swap chain color space (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`).
//!
//! Ported from Darner (`host/hdr.rs`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    DXGI_FORMAT, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_OUTPUT_DESC1, IDXGIFactory1, IDXGIOutput6, IDXGISwapChain3,
};
use windows::core::Interface;

static HDR_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether HDR10 output was opted in, decided once: `LARP_HDR` (or `DARNER_HDR`) set to
/// `1` wins over the `hdr` setting, which [`ask`] passes before the display is queried.
pub fn hdr_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = |v: Option<String>| v.is_some_and(|v| asked_on(&v));
        (asked(std::env::var("LARP_HDR").ok()) || asked(std::env::var("DARNER_HDR").ok()))
            || ASKED.get().copied().unwrap_or(false)
    })
}

/// What the `hdr` setting asks, before anything asks [`hdr_enabled`].
static ASKED: OnceLock<bool> = OnceLock::new();

/// Whether `mode` is one of the three answers the `hdr` option offers, which [`ask`]
/// takes (`off`; `auto` and `on`, which ask the display for HDR10).
fn takes(mode: &str) -> bool {
    matches!(mode.trim().to_ascii_lowercase().as_str(), "off" | "0" | "no" | "on" | "1" | "yes" | "auto")
}

/// The `hdr` setting: `off` (none), `auto` (HDR10 where the display is in its HDR mode,
/// SDR elsewhere) or `on` (HDR10 asked for, which a display that is not in its HDR mode
/// presents as SDR). `LARP_HDR` wins over it; a second [`ask`] is ignored, as the
/// presentation is decided once.
pub fn ask(mode: &str) {
    let mode = mode.trim().to_ascii_lowercase();
    let on = match mode.as_str() {
        "off" | "0" | "no" => false,
        "on" | "1" | "yes" | "auto" => true,
        other => {
            tracing::warn!(mode = other, "hdr: not off, auto or on; HDR stays as it was");
            return;
        }
    };
    if ASKED.set(on).is_err() {
        return;
    }
    let by_env = std::env::var("LARP_HDR").is_ok_and(|v| asked_on(&v))
        || std::env::var("DARNER_HDR").is_ok_and(|v| asked_on(&v));
    if by_env {
        tracing::info!(mode, "hdr: LARP_HDR is set and wins over the setting");
    } else if on {
        tracing::info!(mode, "hdr: asked for; the display is queried for its HDR mode");
    }
}

/// Whether a `LARP_HDR` value asks for HDR10: `1`, the spaces around it
/// left out (a cmd line's `set LARP_HDR=1 && ...` leaves `1 `, which kept
/// HDR off with nothing said), as `LARP_HDR_PAPER_WHITE` is read.
fn asked_on(value: &str) -> bool {
    value.trim() == "1"
}

#[cfg(test)]
mod tests {
    use super::{asked_on, takes};

    #[test]
    fn hdr_is_asked_for_by_1_with_spaces_around_it() {
        // `set LARP_HDR=1 && larp.exe ...` in cmd leaves `1 `.
        for v in ["1", "1 ", " 1", "\t1\r\n"] {
            assert!(asked_on(v), "{v:?} asks for HDR");
        }
        for v in ["", "0", " 0 ", "10", "on"] {
            assert!(!asked_on(v), "{v:?} does not");
        }
    }
    #[test]
    fn the_hdr_setting_takes_its_three_words_and_nothing_else() {
        // (what `ask` accepts: a wrong word only changes its log line)
        for good in ["off", "auto", "on", "ON", " off ", "1", "0"] {
            assert!(takes(good), "{good:?} is one of the three answers");
        }
        for bad in ["", "yes please", "2", "hd r"] {
            assert!(!takes(bad), "{bad:?} is not");
        }
    }
}

/// Whether the swap chain is currently presenting in HDR10 (PQ / BT.2020).
pub fn hdr_active() -> bool {
    HDR_ACTIVE.load(Ordering::Relaxed)
}

/// SDR UI paper white brightness in nits on an HDR10 output (`LARP_HDR_PAPER_WHITE`, 80..=500, default 150).
pub fn paper_white() -> f32 {
    static NITS: OnceLock<f32> = OnceLock::new();
    *NITS.get_or_init(|| {
        std::env::var("LARP_HDR_PAPER_WHITE")
            .or_else(|_| std::env::var("DARNER_HDR_PAPER_WHITE"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(150.0)
            .clamp(80.0, 500.0)
    })
}

fn output_desc() -> Option<DXGI_OUTPUT_DESC1> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapter = factory.EnumAdapters1(0).ok()?;
        let output = adapter.EnumOutputs(0).ok()?;
        let output6: IDXGIOutput6 = output.cast().ok()?;
        output6.GetDesc1().ok()
    }
}

/// How the `hdr` option stands, for the menu: the display's mode and luminance when it
/// asked the display (a line of its own), else empty.
pub fn status() -> String {
    if !hdr_enabled() {
        return String::new();
    }
    let by = match std::env::var("LARP_HDR").is_ok_and(|v| asked_on(&v)) {
        true => "LARP_HDR",
        false => "the setting",
    };
    match display_info() {
        Some([min, max, _]) => format!("HDR10, {min:.1}..{max:.0} nits (asked for by {by})"),
        None => "asked for, but the display is not in its HDR mode: SDR".to_owned(),
    }
}

/// Host display HDR luminance `[min, max, max_full_frame]` in nits when
/// `LARP_HDR=1` and the Windows display is in HDR mode.
pub fn display_info() -> Option<[f32; 3]> {
    static INFO: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    *INFO.get_or_init(|| {
        if !hdr_enabled() {
            return None;
        }
        let Some(d) = output_desc() else {
            tracing::warn!("HDR: could not query DXGI output; falling back to SDR");
            return None;
        };
        tracing::info!(
            color_space = d.ColorSpace.0,
            min_nits = d.MinLuminance,
            max_nits = d.MaxLuminance,
            max_full_nits = d.MaxFullFrameLuminance,
            "HDR display output queried via DXGI"
        );
        if d.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 {
            tracing::warn!(
                color_space = d.ColorSpace.0,
                "HDR: Windows display is not in HDR mode; falling back to SDR"
            );
            return None;
        }
        let override_max = std::env::var("LARP_HDR_MAX_NITS")
            .or_else(|_| std::env::var("DARNER_HDR_MAX_NITS"))
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .map(|n| n.clamp(200.0, 10_000.0));
        let min = if d.MinLuminance > 0.0 && d.MinLuminance.is_finite() {
            d.MinLuminance
        } else {
            0.001
        };
        let mut max = if d.MaxLuminance > 100.0 && d.MaxLuminance.is_finite() {
            d.MaxLuminance
        } else {
            1000.0
        };
        let mut max_full = if d.MaxFullFrameLuminance > 100.0 && d.MaxFullFrameLuminance.is_finite() {
            d.MaxFullFrameLuminance
        } else {
            max
        };
        if let Some(m) = override_max {
            max = m;
            max_full = max_full.min(m);
        }
        Some([min, max, max_full])
    })
}

/// Configures the swap chain color space for HDR10 when `LARP_HDR=1` is active
/// and the back buffer is 10-bit (`DXGI_FORMAT_R10G10B10A2_UNORM`).
pub(crate) fn apply_swap_chain(swap_chain: &IDXGISwapChain3, format: DXGI_FORMAT) {
    let want_hdr = display_info().is_some() && format == DXGI_FORMAT_R10G10B10A2_UNORM;
    let cs = if want_hdr {
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
    } else {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
    };
    let ok = unsafe { swap_chain.SetColorSpace1(cs) }.is_ok();
    HDR_ACTIVE.store(want_hdr && ok, Ordering::Relaxed);
    if want_hdr {
        if ok {
            tracing::info!("swap chain: HDR10 (DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020) active");
        } else {
            tracing::warn!("swap chain: SetColorSpace1(HDR10) failed; presenting SDR");
        }
    }
}
