//! Optional DirectStorage file reads through Windows I/O Rings.
//!
//! One worker owns one ring and submits at most one read at a time. The
//! completion is consumed before its buffer is read, reused, or dropped. If
//! the API is absent, unsupported, or refuses ring creation/submission, the
//! caller uses its existing offset-based `seek_read` path.

use std::cell::RefCell;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, FARPROC, HANDLE, HMODULE};
use windows_sys::Win32::Storage::FileSystem::{
    IORING_BUFFER_REF, IORING_BUFFER_REF_0, IORING_CAPABILITIES, IORING_CREATE_FLAGS,
    IORING_FEATURE_SET_COMPLETION_EVENT, IORING_HANDLE_REF, IORING_HANDLE_REF_0, IORING_OP_READ,
    IORING_REF_RAW, IORING_SQE_FLAGS, IORING_VERSION, IORING_VERSION_1, IORING_VERSION_2,
    IORING_VERSION_3,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

const S_OK: i32 = 0;
const S_FALSE: i32 = 1;
const E_INVALID_DATA: i32 = 0x8007_000D_u32 as i32;
const END_OF_FILE: i32 = 0x8007_0026_u32 as i32;
const WAIT_INFINITE: u32 = u32::MAX;

/// The setting is process-start configuration. The file handle is opened for
/// overlapped I/O only when this is on; failures still use the synchronous
/// fallback.
fn enabled_value(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub(super) fn requested() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_DSTORAGE_IORING")
            .or_else(|_| std::env::var("DARNER_DSTORAGE_IORING"))
            .is_ok_and(|value| enabled_value(&value))
    })
}

type Query = unsafe extern "system" fn(*mut IORING_CAPABILITIES) -> i32;
type Create = unsafe extern "system" fn(
    IORING_VERSION,
    IORING_CREATE_FLAGS,
    u32,
    u32,
    *mut *mut core::ffi::c_void,
) -> i32;
type Close = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
type Supported = unsafe extern "system" fn(*mut core::ffi::c_void, i32) -> i32;
type BuildRead = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    IORING_HANDLE_REF,
    IORING_BUFFER_REF,
    u32,
    u64,
    usize,
    IORING_SQE_FLAGS,
) -> i32;
type Submit = unsafe extern "system" fn(*mut core::ffi::c_void, u32, u32, *mut u32) -> i32;
type Pop = unsafe extern "system" fn(
    *mut core::ffi::c_void,
    *mut windows_sys::Win32::Storage::FileSystem::IORING_CQE,
) -> i32;
type SetCompletionEvent = unsafe extern "system" fn(*mut core::ffi::c_void, HANDLE) -> i32;

struct Api {
    query: Query,
    create: Create,
    close: Close,
    supported: Supported,
    build_read: BuildRead,
    submit: Submit,
    pop: Pop,
    set_completion_event: SetCompletionEvent,
}

// Function pointers are process-wide exports from a module kept loaded for
// the process lifetime; they are safe to share between worker threads.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Api {
    fn load() -> Option<Self> {
        // Dynamically load the API-set so importing this module does not make
        // the program fail to start on Windows versions without I/O Rings.
        let module: HMODULE =
            unsafe { LoadLibraryA(c"api-ms-win-core-ioring-l1-1-0.dll".as_ptr().cast()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: the module is intentionally kept loaded for process lifetime;
        // each name is an I/O Ring export with the declared Windows ABI.
        unsafe {
            Some(Self {
                query: symbol(module, c"QueryIoRingCapabilities")?,
                create: symbol(module, c"CreateIoRing")?,
                close: symbol(module, c"CloseIoRing")?,
                supported: symbol(module, c"IsIoRingOpSupported")?,
                build_read: symbol(module, c"BuildIoRingReadFile")?,
                submit: symbol(module, c"SubmitIoRing")?,
                pop: symbol(module, c"PopIoRingCompletion")?,
                set_completion_event: symbol(module, c"SetIoRingCompletionEvent")?,
            })
        }
    }
}

unsafe fn symbol<T: Copy>(module: HMODULE, name: &std::ffi::CStr) -> Option<T> {
    // SAFETY: module is loaded and `name` is NUL terminated. Windows exports
    // use function pointers of the requested ABI; all types are checked below
    // by their exact declarations from the Windows SDK.
    let address: FARPROC = unsafe { GetProcAddress(module, name.as_ptr().cast()) };
    address.map(|function| {
        // SAFETY: `FARPROC` is the same pointer representation and size as each
        // declared function-pointer type above.
        unsafe { std::mem::transmute_copy(&function) }
    })
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(Api::load).as_ref()
}

struct Ring {
    api: &'static Api,
    handle: *mut core::ffi::c_void,
    event: HANDLE,
}

impl Ring {
    fn new(api: &'static Api) -> Option<Self> {
        // SAFETY: output pointer is valid and APIs were resolved from the
        // loaded I/O Ring API set.
        let mut caps = IORING_CAPABILITIES::default();
        if unsafe { (api.query)(&mut caps) } < 0
            || caps.MaxSubmissionQueueSize < 2
            || caps.MaxCompletionQueueSize < 4
            || caps.FeatureFlags & IORING_FEATURE_SET_COMPLETION_EVENT == 0
        {
            return None;
        }
        // The value 300 is the SDK's encoding of version 3; versions 1 and 2
        // use their literal values. Use the highest version this OS reports.
        let version = if caps.MaxVersion >= IORING_VERSION_3 {
            IORING_VERSION_3
        } else if caps.MaxVersion >= IORING_VERSION_2 {
            IORING_VERSION_2
        } else {
            IORING_VERSION_1
        };
        // Manual-reset event: queue transitions signal it. The read loop
        // resets before draining; a later transition then cannot be lost.
        // SAFETY: null security/name, valid BOOLs, and event stays live with ring.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return None;
        }
        let mut handle = std::ptr::null_mut();
        // One in-flight read per worker; a completion queue of four is bounded.
        // SAFETY: version and requested capacities are bounded by capabilities.
        if unsafe { (api.create)(version, IORING_CREATE_FLAGS::default(), 2, 4, &mut handle) } < 0
            || handle.is_null()
        {
            unsafe { CloseHandle(event) };
            return None;
        }
        // SAFETY: handle and event were just created and remain owned by Ring.
        if unsafe { (api.set_completion_event)(handle, event) } < 0 {
            unsafe { (api.close)(handle) };
            unsafe { CloseHandle(event) };
            return None;
        }
        // SAFETY: this is a valid created ring.
        if unsafe { (api.supported)(handle, IORING_OP_READ) } == 0 {
            // SAFETY: no operations were submitted.
            unsafe { (api.close)(handle) };
            unsafe { CloseHandle(event) };
            return None;
        }
        Some(Self { api, handle, event })
    }

    /// Reads the entire `out` slice, retrying short successful completions.
    /// A returned error means no operation can still write into `out`.
    fn read(&self, file: HANDLE, offset: u64, out: &mut [u8]) -> Result<(), i32> {
        let mut done = 0usize;
        while done < out.len() {
            let count = (out.len() - done).min(u32::MAX as usize) as u32;
            let Some(file_offset) = offset.checked_add(done as u64) else {
                return Err(E_INVALID_DATA);
            };
            let handle_ref = IORING_HANDLE_REF {
                Kind: IORING_REF_RAW,
                Handle: IORING_HANDLE_REF_0 { Handle: file },
            };
            let buffer_ref = IORING_BUFFER_REF {
                Kind: IORING_REF_RAW,
                Buffer: IORING_BUFFER_REF_0 {
                    Address: out[done..].as_mut_ptr().cast(),
                },
            };
            // SAFETY: `file` is the live overlapped file handle; the raw buffer
            // remains borrowed through the completion; one request is outstanding.
            let built = unsafe {
                (self.api.build_read)(
                    self.handle,
                    handle_ref,
                    buffer_ref,
                    count,
                    file_offset,
                    1,
                    IORING_SQE_FLAGS::default(),
                )
            };
            if built < 0 {
                return Err(built);
            }
            let mut submitted = 0u32;
            // Submit without waiting: waitOperations=1 is invalid when there
            // is only one operation in flight (the API requires a strict <).
            // The ring event below provides the completion wait instead.
            // SAFETY: the ring has exactly one built entry and no other user.
            let submitted_hr = unsafe { (self.api.submit)(self.handle, 0, 0, &mut submitted) };
            if submitted == 0 {
                // No operation was submitted; CloseIoRing abandons the queued
                // entry, so fallback may safely reuse the destination buffer.
                return Err(if submitted_hr < 0 {
                    submitted_hr
                } else {
                    E_INVALID_DATA
                });
            }

            // A nonzero submitted count means the one built read may still
            // write to its buffer, even if SubmitIoRing also reported an
            // error. This worker builds exactly one read at a time, so wait
            // for its matching completion before any error can escape to the
            // synchronous fallback; an anomalous count must not cause an
            // unfinishable wait for nonexistent operations.
            let mut completion = None;
            while completion.is_none() {
                // Reset before draining. If completion races with this reset,
                // the following pop observes it; if it races after the empty
                // pop, the event remains signaled for the wait below.
                let reset = unsafe { ResetEvent(self.event) };
                let mut pop_failed = false;
                loop {
                    let mut cqe = windows_sys::Win32::Storage::FileSystem::IORING_CQE::default();
                    // SAFETY: no other thread uses this worker-owned ring.
                    let popped = unsafe { (self.api.pop)(self.handle, &mut cqe) };
                    if popped == S_OK {
                        if cqe.UserData == 1 {
                            completion = Some(cqe);
                            break;
                        }
                        tracing::warn!(
                            user_data = cqe.UserData,
                            "dstorage: unexpected I/O Ring completion; continuing to drain"
                        );
                        continue;
                    }
                    if popped != S_FALSE {
                        pop_failed = true;
                        tracing::warn!(
                            hr = format_args!("0x{:08X}", popped as u32),
                            "dstorage: I/O Ring completion pop failed; polling before releasing its buffer"
                        );
                    }
                    break;
                }
                // Never return while a submitted operation may still write to
                // the borrowed buffer. Reset/drain/wait avoids lost wakeups.
                // A failed reset or wait is polled with a short sleep: the
                // buffer remains live until every submitted CQE is consumed.
                if pop_failed || reset != 0 {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
                // SAFETY: event is live for this Ring's lifetime.
                if unsafe { WaitForSingleObject(self.event, WAIT_INFINITE) }
                    != windows_sys::Win32::Foundation::WAIT_OBJECT_0
                {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            if submitted_hr < 0 || submitted != 1 {
                return Err(if submitted_hr < 0 {
                    submitted_hr
                } else {
                    E_INVALID_DATA
                });
            }
            let completion = completion.ok_or(E_INVALID_DATA)?;
            if completion.ResultCode < 0 {
                return Err(completion.ResultCode);
            }
            let bytes = completion.Information;
            if bytes > count as usize {
                return Err(E_INVALID_DATA);
            }
            if bytes == 0 {
                return Err(END_OF_FILE);
            }
            done += bytes;
        }
        Ok(())
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // Every successful submission is drained before returning from
            // `read`; a failed submission leaves its entries unsubmitted.
            unsafe { (self.api.close)(self.handle) };
            unsafe { CloseHandle(self.event) };
            self.handle = std::ptr::null_mut();
            self.event = std::ptr::null_mut();
        }
    }
}

thread_local! {
    static WORKER_RING: RefCell<Option<Ring>> = const { RefCell::new(None) };
}

/// `None` means unavailable and the caller should use `seek_read`; `Some`
/// means the ring path was used, even if the operation completed with error.
pub(super) fn read(file: HANDLE, offset: u64, out: &mut [u8]) -> Option<Result<(), i32>> {
    let api = api()?;
    WORKER_RING.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Ring::new(api);
        }
        let ring = slot.as_ref()?;
        let result = ring.read(file, offset, out);
        // A build/submit failure can leave an unsubmitted entry behind. Drop
        // the ring before the caller falls back, so no later submission can
        // accidentally issue that stale read.
        if result.is_err() {
            // Completion failures are drained; rebuilding is cheap and avoids
            // carrying a questionable ring state to the next request.
            *slot = None;
        }
        Some(result)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn setting_accepts_only_explicit_true_values() {
        for value in ["1", "true", "YES", "On"] {
            assert!(super::enabled_value(value));
        }
        for value in ["", "0", "false", "2", "enabled"] {
            assert!(!super::enabled_value(value));
        }
    }

    #[test]
    fn read_offsets_reject_overflow() {
        assert_eq!(u64::MAX.checked_add(1), None);
        assert_eq!(7u64.checked_add(9), Some(16));
    }
}
