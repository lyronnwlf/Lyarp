//! Experimental streaming reads for large write-combined snapshot copies.
//! The caller retains the same allocation and synchronization obligations as
//! for `copy_nonoverlapping`; querying protection does not pin memory.

use std::sync::OnceLock;
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS, PAGE_WRITECOMBINE,
};

const MIN_BYTES: usize = 256 * 1024;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| larp_core::switch::on("LARP_WC_READ"))
}

/// Checks each complete VirtualQuery region intersecting the source range.
/// This is only a protection check, not a lifetime or synchronization check.
fn is_write_combined(src: *const u8, len: usize) -> bool {
    let Some(end) = (src as usize).checked_add(len) else { return false };
    let mut at = src as usize;
    while at < end {
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut info, std::mem::size_of_val(&info)) } == 0
            || info.State != MEM_COMMIT
            || info.Protect & PAGE_WRITECOMBINE == 0
            || info.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0
        {
            return false;
        }
        let Some(region_end) = (info.BaseAddress as usize).checked_add(info.RegionSize) else { return false };
        if region_end <= at {
            return false;
        }
        at = region_end;
    }
    true
}

/// Copies nonoverlapping live ranges. `src` must remain readable and `dst`
/// writable throughout the copy; external synchronization must protect both.
pub(crate) unsafe fn copy(dst: *mut u8, src: *const u8, len: usize) {
    #[cfg(target_arch = "x86_64")]
    if len >= MIN_BYTES && enabled() && std::arch::is_x86_feature_detected!("avx2") && is_write_combined(src, len) {
        unsafe { stream_avx2(dst, src, len) };
        return;
    }
    unsafe { std::ptr::copy_nonoverlapping(src, dst, len) };
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn stream_avx2(dst: *mut u8, src: *const u8, len: usize) {
    use std::arch::x86_64::{_mm256_storeu_si256, _mm256_stream_load_si256};
    let head = src.align_offset(32).min(len);
    unsafe { std::ptr::copy_nonoverlapping(src, dst, head) };
    let mut at = head;
    while len - at >= 32 {
        let data = unsafe { _mm256_stream_load_si256(src.add(at).cast()) };
        unsafe { _mm256_storeu_si256(dst.add(at).cast(), data) };
        at += 32;
    }
    unsafe { std::ptr::copy_nonoverlapping(src.add(at), dst.add(at), len - at) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_memory_is_not_write_combined() {
        let source = vec![42u8; MIN_BYTES];
        assert!(!is_write_combined(source.as_ptr(), source.len()));
    }

    #[test]
    fn rejects_range_overflow() {
        assert!(!is_write_combined((usize::MAX - 1) as *const u8, 4));
    }

    #[test]
    fn copy_handles_unaligned_source_and_tail() {
        let source: Vec<u8> = (0..MIN_BYTES + 35).map(|i| (i % 251) as u8).collect();
        let mut dest = vec![0; MIN_BYTES + 17];
        unsafe { copy(dest.as_mut_ptr(), source.as_ptr().add(1), dest.len()) };
        assert_eq!(dest, source[1..1 + dest.len()]);
    }
}
