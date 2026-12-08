//! Reads of the title's write-combined memory with `vmovntdqa`
//! (`LARP_WC_READ=0` turns it off).
//!
//! The title hands the layer write-combined pages (`larp-hle`'s `xmem`,
//! `PAGE_WRITECOMBINE`), and the layer copies them into its own snapshots
//! every submission (`crate::shadow`) and its bulk copies (`crate::finals`).
//! An ordinary load of such a page fills the CPU's cache line by line,
//! evicting the data the next range needs; `vmovntdqa` moves a whole
//! 32-byte line to a register without allocating in the cache, which is
//! what makes a large linear copy out of these pages cheaper.
//!
//! The instruction is only defined on write-combined memory (elsewhere it
//! behaves as an ordinary aligned load on every host Windows supports), so
//! the callers never guess: [`Wc`] is a witness that can only be built by
//! [`Wc::probe`], which asks Windows for the page's protection and refuses
//! anything but `PAGE_WRITECOMBINE` over the whole range. Below [`MIN`] the
//! setup costs more than the copy and the plain path is used.

use std::sync::OnceLock;

/// The smallest range worth the setup: the roadmap's threshold for streamed
/// write-combined copies.
pub(crate) const MIN: usize = 256 * 1024;

/// A range that [`Wc::probe`] found wholly write-combined.
#[derive(Clone, Copy)]
pub(crate) struct Wc {
    at: *const u8,
    len: usize,
}

// SAFETY: the range is memory Windows reports as committed and
// write-combined, and the value carries no ownership: the caller's copy
// decides when the bytes are read, exactly as with a raw address.
unsafe impl Send for Wc {}
unsafe impl Sync for Wc {}

impl Wc {
    /// `[at, at + len)` as write-combined, if every page of it is; `None`
    /// otherwise, or when the reader is switched off, or when the range is
    /// shorter than [`MIN`].
    pub(crate) fn probe(at: *const u8, len: usize) -> Option<Wc> {
        if !on() || len < MIN || at.is_null() {
            return None;
        }
        let end = at as usize + len;
        if end < at as usize {
            return None;
        }
        let mut page = at as usize & !0xFFF;
        while page < end {
            let (protect, size) = protection(page as *const _)?;
            if protect & PAGE_WRITECOMBINE == 0 {
                return None;
            }
            let next = page + size.max(1) & !0xFFF;
            page = if next <= page { page + 0x1000 } else { next };
        }
        Some(Wc { at, len })
    }

    /// The bytes it witnesses.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Where they begin.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn as_ptr(&self) -> *const u8 {
        self.at
    }
}

/// Copies the witnessed range into `dst` (`dst.len()` bytes, at most the
/// witnessed length). The stores are ordinary: the fence belongs to the
/// caller that tells the card the bytes are ready, and an `sfence` here
/// would be a full barrier for nothing.
pub(crate) fn copy(dst: &mut [u8], wc: &Wc) {
    let n = dst.len().min(wc.len);
    if n == 0 {
        return;
    }
    // SAFETY: the range was witnessed committed and write-combined, and `n`
    // does not pass its end; `dst` is a live slice of `n` bytes.
    unsafe { copy_inner(dst.as_mut_ptr(), wc.at, n) }
}

/// Copies `len` bytes from a range the caller witnessed (`wc`) to `dst`,
/// or with ordinary loads when the reader is off or the range is small.
pub(crate) fn copy_from(dst: &mut [u8], src: *const u8, len: usize) {
    let n = len.min(dst.len());
    if n == 0 {
        return;
    }
    match Wc::probe(src, n) {
        Some(wc) => copy(&mut dst[..n], &wc),
        None => {
            // SAFETY: the caller's range; `n` bytes readable, `dst` `n` long.
            unsafe { std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), n) }
        }
    }
}

#[inline]
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_WC_READ", "non-temporal reads of write-combined pages")
}

/// The page's protection and the size of the region it belongs to.
fn protection(at: *const core::ffi::c_void) -> Option<(u32, usize)> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: `VirtualQuery` only reads the address; a zero return means the
    // page is not ours to describe.
    unsafe {
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if VirtualQuery(at, &mut info, std::mem::size_of_val(&info)) == 0 {
            return None;
        }
        if info.State != windows_sys::Win32::System::Memory::MEM_COMMIT {
            return None;
        }
        Some((info.Protect, info.RegionSize))
    }
}

use windows_sys::Win32::System::Memory::PAGE_WRITECOMBINE;

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn body_avx2(dst: *mut u8, src: *const u8, len: usize) {
    use std::arch::x86_64::{_mm256_stream_load_si256, _mm256_storeu_si256};
    let mut i = 0;
    while i + 32 <= len {
        // SAFETY: the caller's ranges; both 32-byte aligned below (the head
        // is copied plainly), and the source is write-combined.
        let v = unsafe { _mm256_stream_load_si256(src.add(i).cast()) };
        unsafe { _mm256_storeu_si256(dst.add(i).cast(), v) };
        i += 32;
    }
    if i < len {
        // SAFETY: the tail inside both ranges.
        unsafe { std::ptr::copy_nonoverlapping(src.add(i), dst.add(i), len - i) };
    }
}

#[cfg(target_arch = "x86_64")]
unsafe fn copy_inner(dst: *mut u8, src: *const u8, len: usize) {
    let aligned = (src as usize).is_multiple_of(32) && (dst as usize).is_multiple_of(32);
    if aligned && std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the caller's ranges; the function checks the feature.
        unsafe { body_avx2(dst, src, len) };
        return;
    }
    // SAFETY: the caller's ranges.
    unsafe { std::ptr::copy_nonoverlapping(src, dst, len) }
}

#[cfg(not(target_arch = "x86_64"))]
unsafe fn copy_inner(dst: *mut u8, src: *const u8, len: usize) {
    // SAFETY: the caller's ranges.
    unsafe { std::ptr::copy_nonoverlapping(src, dst, len) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_allocation_is_not_witnessed() {
        let buf = vec![0u8; MIN + 64];
        assert!(Wc::probe(buf.as_ptr(), buf.len()).is_none());
    }

    #[test]
    fn a_short_range_is_not_witnessed() {
        let buf = vec![0u8; 4096];
        assert!(Wc::probe(buf.as_ptr(), 64).is_none());
    }

    #[test]
    fn copy_from_matches_a_plain_copy() {
        let src: Vec<u8> = (0..MIN + 96).map(|i| (i % 251) as u8).collect();
        let mut dst = vec![0u8; MIN + 96];
        copy_from(&mut dst, src.as_ptr(), src.len());
        assert_eq!(dst, src);
    }

    #[test]
    fn a_write_combined_range_is_copied_byte_for_byte() {
        use windows_sys::Win32::System::Memory::{
            VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_WRITECOMBINE,
        };
        // SAFETY: a fresh allocation of the size asked for, freed below.
        let at = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                MIN + 0x1000,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_WRITECOMBINE,
            )
        } as *mut u8;
        if at.is_null() {
            return; // no write-combined memory on this host: nothing to prove
        }
        let n = MIN;
        // SAFETY: the allocation.
        unsafe {
            for i in 0..n {
                at.add(i).write((i % 199) as u8);
            }
        }
        let wc = Wc::probe(at, n).expect("a PAGE_WRITECOMBINE range witnesses");
        assert_eq!(wc.len(), n);
        assert_eq!(wc.as_ptr(), at);
        let mut dst = vec![0u8; n];
        copy(&mut dst, &wc);
        for (i, b) in dst.iter().enumerate() {
            assert_eq!(*b, (i % 199) as u8, "byte {i}");
        }
        // SAFETY: the allocation above.
        unsafe { VirtualFree(at.cast(), 0, MEM_RELEASE) };
    }
}
