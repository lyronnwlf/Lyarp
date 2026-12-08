//! CPU-visible video memory: the card's own memory mapped for the CPU over a
//! resizable BAR (`D3D12_HEAP_TYPE_GPU_UPLOAD`), or NVIDIA's CPU-visible VRAM
//! through NVAPI (`crate::nvapi`), where the host offers either.
//!
//! The layer writes, straight into the card's memory, what shaders read and
//! nobody reads back on the CPU: title memory's page directory
//! (`crate::memory`), windows of shadowed title buffers (`crate::shadow`), the
//! lists' scratch memory and the host view heaps' tables (`crate::host`,
//! `crate::descriptor`). Without such heaps every one of those writes goes to
//! the PC's memory and every draw reads it back over the bus.
//!
//! `LARP_REBAR` decides whether such heaps are used at all (`0` / `off` turns
//! them off, `1` / `on` and the default `auto` use them where the device
//! reports them). `LARP_REBAR_MB` caps the bytes the layer puts there; without
//! it the cap is a quarter of the adapter's local budget, so a page directory
//! for a title that walks much memory cannot take the BAR from the title's own
//! allocations.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

/// A kind of memory the CPU maps inside the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// `D3D12_HEAP_TYPE_GPU_UPLOAD`: Windows 11 24H2 and later, with the
    /// adapter's whole frame buffer CPU-visible (a resizable BAR).
    GpuUpload,
    /// NVAPI's CPU-visible VRAM, for an NVIDIA card with an expanded BAR1 on
    /// a host that has no GPU upload heaps (`crate::nvapi`).
    Cvv,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Auto,
    On,
    Off,
}

/// The most the layer puts in the card's memory the CPU maps when the adapter
/// does not say its budget, and the bounds of what it will take when it does.
const DEFAULT_MOST: u64 = 1024 << 20;
const LEAST_MOST: u64 = 128 << 20;
const MOST_MOST: u64 = 6144 << 20;

static KIND: OnceLock<Option<Kind>> = OnceLock::new();
static MOST: OnceLock<u64> = OnceLock::new();

fn mode() -> Mode {
    static M: OnceLock<Mode> = OnceLock::new();
    *M.get_or_init(|| match std::env::var("LARP_REBAR").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Mode::Auto,
        "1" | "on" | "true" => Mode::On,
        "0" | "off" | "false" => Mode::Off,
        other => {
            tracing::warn!(value = other, "LARP_REBAR: auto, on or off; auto");
            Mode::Auto
        }
    })
}

fn parse_cap_bytes(value: &str) -> Option<u64> {
    let mib = value.trim().parse::<u64>().ok().filter(|&n| n >= 64)?;
    mib.checked_mul(1 << 20)
}

fn asked_bytes() -> Option<u64> {
    std::env::var("LARP_REBAR_MB")
        .ok()
        .and_then(|v| parse_cap_bytes(&v))
}

/// The kind of CPU-mapped card memory this host has, probed once; `None` when
/// it has none (or `LARP_REBAR` turned it off).
pub(crate) fn kind(device: &ID3D12Device, nvidia: bool) -> Option<Kind> {
    *KIND.get_or_init(|| probe(device, nvidia))
}

/// The bytes the layer may put in the card's memory the CPU maps. Before the
/// probe it is [`DEFAULT_MOST`]; after it, a quarter of the adapter's local
/// budget, bounded, or `LARP_REBAR_MB` where that is given.
pub(crate) fn limit() -> u64 {
    *MOST.get().unwrap_or(&DEFAULT_MOST)
}

fn probe(device: &ID3D12Device, nvidia: bool) -> Option<Kind> {
    if mode() == Mode::Off {
        tracing::info!(supported = false, way = "off", "card memory the CPU maps");
        crate::nvapi::note_status("off (LARP_REBAR=0)");
        return None;
    }

    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS16,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        )
    };
    if asked.is_ok() && options.GPUUploadHeapSupported.as_bool() {
        let most = most(local_budget(device).unwrap_or(0));
        let mib = most >> 20;
        tracing::info!(
            supported = true,
            way = "GPU_UPLOAD",
            cpu_visible_mib = mib,
            "card memory the CPU maps"
        );
        crate::nvapi::note_status(format!("D3D12 GPU_UPLOAD ({mib} MiB for the layer)"));
        return Some(Kind::GpuUpload);
    }

    if nvidia && let Some(total) = crate::nvapi::cpu_visible_vidmem(device) {
        if crate::nvapi::has_expanded_bar(total) {
            let most = most(total);
            let bar = total >> 20;
            let mib = most >> 20;
            tracing::info!(
                supported = true,
                way = "NVAPI CVV",
                cvv_mib = bar,
                cpu_visible_mib = mib,
                "card memory the CPU maps"
            );
            crate::nvapi::note_status(format!("NVAPI CVV ({mib} MiB of {bar} MiB BAR1)"));
            return Some(Kind::Cvv);
        }
        let bar = total >> 20;
        tracing::info!(
            supported = false,
            cvv_mib = bar,
            "card memory the CPU maps (NVAPI CVV is not larger than 256 MiB)"
        );
        crate::nvapi::note_status(format!("inactive: BAR1 only {bar} MiB (needs > 256 MiB)"));
        return None;
    }

    tracing::info!(supported = false, "card memory the CPU maps");
    crate::nvapi::note_status("off or unavailable");
    None
}

/// The cap on the layer's mapped card memory: `LARP_REBAR_MB` where it is
/// given, else a quarter of `budget` (the adapter's local budget, 0 when it did
/// not say), bounded, recorded for [`limit`].
fn most(budget: u64) -> u64 {
    let mut cap = if budget > 0 { budget / 4 } else { DEFAULT_MOST };
    cap = cap.clamp(LEAST_MOST, MOST_MOST);
    if let Some(bytes) = asked_bytes() {
        cap = bytes;
    }
    let _ = MOST.set(cap);
    cap
}

#[cfg(test)]
mod tests {
    use super::parse_cap_bytes;

    #[test]
    fn rebar_limit_rejects_unrepresentable_or_too_small_values() {
        assert_eq!(parse_cap_bytes("64"), Some(64 << 20));
        assert_eq!(parse_cap_bytes(" 2048 "), Some(2048 << 20));
        assert_eq!(parse_cap_bytes("63"), None);
        assert_eq!(parse_cap_bytes("18446744073709551615"), None);
        assert_eq!(parse_cap_bytes("invalid"), None);
    }
}

/// The adapter's local video memory budget, 0 when the host does not say.
fn local_budget(device: &ID3D12Device) -> Option<u64> {
    // SAFETY: plain creation of a factory and queries on live objects.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let adapter: IDXGIAdapter = factory.EnumAdapterByLuid(device.GetAdapterLuid()).ok()?;
        let adapter3: IDXGIAdapter3 = adapter.cast().ok()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        adapter3
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
            .ok()?;
        Some(info.Budget)
    }
}
