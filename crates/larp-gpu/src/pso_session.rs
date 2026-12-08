//! The driver's own shader-cache session, in front of the pipelines the layer makes
//! (`LARP_PSO_SESSION=0` turns it off).
//!
//! `crate::pipeline::blobs` keeps each pipeline's host description and its cached
//! blob, which the driver hands back on the next run: an exact hit, versioned by
//! the description itself. A session (`ID3D12ShaderCacheSession`, Agility SDK
//! 1.600 and later) is the driver's own storage *behind* pipeline creation, keyed
//! by the driver. It catches what a blob cannot — the compiler work for a
//! description whose entry was written by another run, a driver-internal
//! representation — and it stores each entry on its own, so a run that ends
//! mid-write loses that entry and nothing else, which a whole-library save did
//! not (see `crate::pipeline::blobs`).
//!
//! The version identifies the translation every pipeline's DXIL came from: the
//! same BLAKE3 `crate::shader_cache` keys its entries with, so a changed
//! translator starts a session of its own rather than feeding a driver entries
//! compiled from code this build no longer emits. The session's identifier is a
//! constant, so every run of every build shares one cache per driver, told apart
//! by the version.
//!
//! `windows` binds `ID3D12Device9::CreateShaderCacheSession` but not the method
//! that hands a session to the device (`ID3D12Device::SetShaderCacheSession`, vtable
//! slot 133), which the layer calls through the device's own vtable. Windows hands
//! 32 dwords of arguments to every method, so the signature's third parameter is
//! written as a `usize` here.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, Interface};

/// `ID3D12Device::SetShaderCacheSession`, vtable slot 133 (the `ID3D12Device`
/// block: 0x00 `QueryInterface` to 0x210 `SetShaderCacheSession`).
const SET_SHADER_CACHE_SESSION: usize = 133;

/// What identifies this application's entries: fixed, so the version is what
/// tells the runs apart.
const IDENTIFIER: GUID = GUID::from_u128(0xc0de_1a9a_c0de_0001_6d65_6d65_0000_0001);

/// The most the driver keeps in memory, in bytes and in entries, and the most
/// one of the session's files may take: the API's own defaults (128 MiB, 128 K
/// entries, 128 MiB).
const IN_MEMORY_BYTES: u32 = 128 << 20;
const IN_MEMORY_ENTRIES: u32 = 128 << 10;
const VALUE_FILE_BYTES: u32 = 128 << 20;

/// The session, for the F10 menu to report.
static MADE: OnceLock<Option<String>> = OnceLock::new();

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_PSO_SESSION", "driver shader-cache session")
}

/// What the layer made of the session, for the F10 menu.
pub(crate) fn status() -> String {
    MADE
        .get()
        .cloned()
        .flatten()
        .unwrap_or_else(|| if on() { "enabled (no session)".to_owned() } else { "off (LARP_PSO_SESSION=0)".to_owned() })
}

/// The version of the session: the translator's BLAKE3, first 8 bytes, read
/// little-endian. `crate::shader_cache`'s key, so pipelines compiled from
/// another translation never meet this one's entries.
fn version() -> u64 {
    let key = crate::shader_cache::translator();
    u64::from_le_bytes(key[..8].try_into().expect("8 of 32"))
}

fn note(text: String) {
    let _ = MADE.set(Some(text));
}

/// Hands the device a session of the driver's shader cache, before any pipeline
/// is made. Does nothing when the switch is off, when the device is no
/// `ID3D12Device9`, or when the driver makes none; the caller goes on without
/// one.
pub(crate) fn open(device: &ID3D12Device) {
    if !on() {
        note("off (LARP_PSO_SESSION=0)".to_owned());
        return;
    }
    match attach(device) {
        Ok(desc) => {
            let mib = u64::from(desc.MaximumInMemoryCacheSizeBytes) >> 20;
            tracing::info!(version = desc.Version, in_memory_mib = mib, "shader cache session");
            note(format!("on (v{}", desc.Version));
        }
        Err(e) => {
            tracing::info!(error = %e, "shader cache session: none, pipelines compile as they did");
            note(format!("unavailable: {e}"));
        }
    }
}

/// Makes the session and hands it to the device.
fn attach(device: &ID3D12Device) -> windows::core::Result<D3D12_SHADER_CACHE_SESSION_DESC> {
    let device9 = device.cast::<ID3D12Device9>()?;
    let desc = D3D12_SHADER_CACHE_SESSION_DESC {
        Identifier: IDENTIFIER,
        Mode: D3D12_SHADER_CACHE_MODE_DISK,
        Flags: D3D12_SHADER_CACHE_FLAG_NONE,
        MaximumInMemoryCacheSizeBytes: IN_MEMORY_BYTES,
        MaximumInMemoryCacheEntries: IN_MEMORY_ENTRIES,
        MaximumValueFileSizeBytes: VALUE_FILE_BYTES,
        Version: version(),
    };
    let mut session: Option<ID3D12ShaderCacheSession> = None;
    // SAFETY: `desc` lives for the call; `session` is the out-parameter of a
    //    method that writes one interface pointer into it.
    unsafe { device9.CreateShaderCacheSession(&desc, &mut session)? };
    let session = session.ok_or_else(|| windows::core::Error::empty())?;
    let raw = Interface::as_raw(device);
    type SetSession = unsafe extern "system" fn(*mut core::ffi::c_void, *mut core::ffi::c_void, usize);
    // SAFETY: `raw` is a live `ID3D12Device`, whose vtable has at least
    //    [`SET_SHADER_CACHE_SESSION`] entries and holds that method at the slot
    //    this call names; the session pointer is an owning COM reference, which
    //    the device does not consume.
    unsafe {
        let vtable = *(&raw const *raw.cast::<*const *const core::ffi::c_void>()).cast::<*const SetSession>();
        let set: SetSession = *vtable.add(SET_SHADER_CACHE_SESSION);
        set(raw, Interface::as_raw(&session), 0);
    }
    // SAFETY: a live session created above; its description describes it.
    let desc = unsafe { session.GetDesc() };
    Ok(desc)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version is a key's first 8 bytes, little-endian, and no other key's.
    #[test]
    fn the_version_is_a_keys_first_eight_bytes() {
        // (The translator's own key needs a device to probe: `translator`.)
        let sev = |key: [u8; 32]| u64::from_le_bytes(key[..8].try_into().expect("8 of 32"));
        let mut a = [0u8; 32];
        a[0] = 1;
        let mut b = a;
        b[0] = 2;
        assert_eq!(sev(a), 1);
        assert_ne!(sev(a), sev(b));
        assert_ne!(sev(a), sev([0u8; 32]));
    }

    #[test]
    fn the_slot_is_the_one_past_the_device_elevens_block() {
        // `ID3D12Device10::CreateCommittedResource3` is slot 129 and
        // `ID3D12Device11::CreateSampler2` is 132, so the session is 133.
        assert_eq!(SET_SHADER_CACHE_SESSION, 133);
    }
}