//! What a ray-tracing build's memory holds, as a BLAKE3 key: what two builds
//! that would make the same structure have in common, and nothing else
//! (`crate::rt` `alias`).
//!
//! A key cannot be taken over a build's destination when it is recorded: at
//! that point the bytes there are what the last owner left, or nothing at all
//! when the title's memory was mapped again; the build writes them. So each
//! range the build reads (its geometry descriptions, its instance array
//! as copied in, the bytes of the bottom levels it names) is hashed where the
//! job places it, which is where `crate::rt` already holds it, and the build
//! itself is never hashed.
//!
//! Two ranges may stand for one structure: a bottom level's bytes are placed
//! where they lie (a copy of them, for a reserved block) and again where their
//! host copy lands. Each range is hashed once, at its first placement, in the
//! order the job places them.

use std::sync::Mutex;

/// A top level's instance array, copied into its structure before the build:
/// its card address and its bytes. It is the geometry as the title wrote it,
/// which a build of the same geometry has the same of, so it is hashed.
static COPIED: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// The instance arrays copied into the job being keyed, kept while its key is
/// made and let go of with it ([`Key::finish`]).
pub(crate) fn copying(at: u64, len: u64) {
    COPIED.lock().unwrap_or_else(|e| e.into_inner()).push((at, len));
}

/// The most a key hashes: past it a structure is built as it comes, never
/// aliased, so a world of large static geometry does not spend its frames
/// hashing megabytes.
pub(crate) const MOST_KEYED: u64 = 8 << 20;

/// A build's key, as the job places the ranges it reads.
pub(crate) struct Key {
    hash: blake3::Hasher,
    /// The ranges hashed, each once: where it began and its bytes.
    hashed: Vec<(u64, u64)>,
    /// The bytes it may still hash.
    room: u64,
}

impl Key {
    /// A key of a structure of `len` bytes built with `flags` out of
    /// `geometry` bytes of descriptions (their host sizes, as the build reads
    /// them), or none for a structure that is too large to key.
    pub(crate) fn new(flags: u32, geometry: u64, len: u64) -> Option<Key> {
        if len == 0 || len > MOST_KEYED {
            return None;
        }
        let mut hash = blake3::Hasher::new();
        hash.update(b"ray tracing structure\0");
        hash.update(&flags.to_le_bytes());
        hash.update(&geometry.to_le_bytes());
        hash.update(&len.to_le_bytes());
        Some(Key { hash, hashed: Vec::new(), room: MOST_KEYED })
    }

    /// The build reads the `len` bytes at `at`, as they are now.
    pub(crate) fn place(&mut self, at: u64, len: u64) {
        if len == 0 || self.room == 0 || self.hashed.iter().any(|&(a, n)| at < a + n && a < at + len) {
            return;
        }
        let n = len.min(self.room);
        self.room -= n;
        self.hashed.push((at, n));
        // SAFETY: the range of title memory the caller placed the job's bytes
        //    in, which it holds for the job's whole recording; `n` no more
        //    than its length.
        unsafe { self.hash_memory(at as *const u8, n as usize) };
    }

    unsafe fn hash_memory(&mut self, at: *const u8, len: usize) {
        // Hashed a page at a time, as the copy of a range the layer cannot read
        // whole (`crate::safecopy`) finds out whether it can: what a build
        // reads is the title's, which may be given back under it in another
        // thread of the title's (the commit the caller holds it for is the
        // job's; this is the same read of it the build's own copy makes).
        let mut done = 0;
        while done < len {
            let n = (len - done).min(0x1000);
            let chunk = unsafe { std::slice::from_raw_parts(at.add(done), n) };
            self.hash.update(chunk);
            done += n;
        }
    }

    /// The key's bytes, and the ranges hashed (the report of what a key costs).
    pub(crate) fn finish(mut self) -> ([u8; 32], u64) {
        let bytes = self.hashed.iter().map(|&(_, n)| n).sum();
        for (at, len) in &self.hashed {
            self.hash.update(&at.to_le_bytes());
            self.hash.update(&len.to_le_bytes());
        }
        (*self.hash.finalize().as_bytes(), bytes)
    }
}

/// The arrays copied so far: taken by the key of the next job that asks (the
/// job places its own first).
pub(crate) fn taken() -> Vec<(u64, u64)> {
    std::mem::take(&mut *COPIED.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_structure_too_large_to_key_is_not_keyed() {
        assert!(Key::new(0, 0, 0).is_none());
        assert!(Key::new(0, 0, MOST_KEYED + 1).is_none());
        assert!(Key::new(0, 0, 64 << 10).is_some());
    }

    #[test]
    fn a_range_placed_twice_is_hashed_once() {
        let bytes = [7u8; 64];
        let at = bytes.as_ptr() as u64;
        let (mut a, mut b) = (Key::new(0, 64, 4096).unwrap(), Key::new(0, 64, 4096).unwrap());
        a.place(at, 64);
        a.place(at, 48);
        b.place(at, 64);
        let (ka, _) = a.finish();
        let (kb, _) = b.finish();
        assert_eq!(ka, kb);
    }

    #[test]
    fn different_bytes_are_different_keys() {
        let (x, y) = ([1u8; 64], [2u8; 64]);
        let (mut a, mut b) = (Key::new(0, 64, 64).unwrap(), Key::new(0, 64, 64).unwrap());
        a.place(x.as_ptr() as u64, 64);
        b.place(y.as_ptr() as u64, 64);
        assert_ne!(a.finish().0, b.finish().0);
    }

    #[test]
    fn flags_and_lengths_are_part_of_the_key() {
        let bytes = [0u8; 16];
        let at = bytes.as_ptr() as u64;
        let mut a = Key::new(0, 16, 64).unwrap();
        let mut b = Key::new(4, 16, 64).unwrap();
        a.place(at, 16);
        b.place(at, 16);
        assert_ne!(a.finish().0, b.finish().0);
    }
}