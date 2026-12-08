//! Experimental duplicate-read bookkeeping. Normal execution does not merge
//! requests until destination lifetime and ordering are established.
//!
//! A batch of streamed loads names the same package more than once — a tile
//! two streamers want, a texture and the set that embeds it, a cutscene's
//! backdrop and the model standing in front of it — and every one of those
//! requests reads the file and decodes the same bytes again to write them
//! where another request is already writing them. The read and the decode
//! are what a cutscene cannot spare.
//!
//! So a read whose source range, transforms and destination are those of a
//! read still queued and not started ([`Key`]) is not read at all: it is
//! held against that read ([`Followers`]) and takes its result when it
//! lands. Its destination holds the same bytes either way, so nothing the
//! title could observe differences if memory, destinations or ordering change.
//!
//! Only a read still queued is followed. One already running has its
//! destination indexed for the streaming pager (`super::destinations`) and
//! its write is the one that counts.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::Request;

/// What makes two reads the same: the source (our file object, or with a
/// memory source the address of it), the range of it, the transforms asked
/// for — inflate, BCPack, a page destination, all of which decide the bytes
/// written or the result, so a read that fails fails both the same way —
/// and the destination they write.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Key {
    source: usize,
    offset: u64,
    source_size: u32,
    intermediate_size: u32,
    options: u64,
    destination: usize,
    destination_size: u32,
}

impl Key {
    pub(super) fn of(request: &Request) -> Key {
        Key {
            source: request.source as usize,
            offset: request.offset,
            source_size: request.source_size,
            intermediate_size: request.intermediate_size,
            options: request.options,
            destination: request.destination as usize,
            destination_size: request.destination_size,
        }
    }
}

/// Index of the first queued read with each key, built for one submit only.
/// Workers cannot remove reads while the scheduler lock is held by submit.
#[derive(Default)]
pub(super) struct Index(BTreeMap<Key, u64>);

impl Index {
    pub(super) fn insert(&mut self, key: Key, seq: u64) {
        self.0.entry(key).or_insert(seq);
    }

    pub(super) fn first(&self, key: &Key) -> Option<u64> {
        self.0.get(key).copied()
    }
}

/// The indexed lookup is opt-in until its cost and behavior are validated.
pub(super) fn indexed() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| larp_core::switch::on("LARP_DSTORAGE_SAME_INDEX"))
}

/// Opt-in constant-time queue-capacity accounting for followers.
pub(super) fn count_fast() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| larp_core::switch::on("LARP_DSTORAGE_FOLLOWER_COUNT"))
}

/// The reads held against a leader, by the leader's sequence number: each
/// follower's own sequence number, and the destination the pager indexed
/// for it when it was queued, to be given back when the leader lands.
pub(super) type Followers = BTreeMap<u64, Vec<(u64, Option<(usize, usize)>)>>;

/// Reads served from another since the layer started.
static MERGED: AtomicU64 = AtomicU64::new(0);

/// Matching raw addresses does not establish destination lifetime or ordering.
/// Keep merging disabled until those invariants are established.
pub(super) fn enabled() -> bool {
    false
}

/// Counts `followers` reads served from their leader, and says so at debug
/// level: the release build keeps it out of the log, a diagnostics build
/// shows what a batch repeated.
pub(super) fn served(followers: usize) {
    let total = MERGED.fetch_add(followers as u64, Relaxed) + followers as u64;
    tracing::debug!(
        followers,
        total,
        "dstorage: reads served from the read already queued (LARP_DSTORAGE_SAME)"
    );
}

#[cfg(test)]
mod tests {
    use super::{Index, Key};

    #[test]
    fn duplicate_merging_is_disabled_in_normal_execution() {
        assert!(!super::enabled());
    }

    fn key(offset: u64) -> Key {
        Key {
            source: 1,
            offset,
            source_size: 16,
            intermediate_size: 16,
            options: 0,
            destination: 2,
            destination_size: 16,
        }
    }

    #[test]
    fn indexed_lookup_keeps_the_first_queued_read() {
        let mut index = Index::default();
        index.insert(key(4), 11);
        index.insert(key(4), 19);
        index.insert(key(5), 23);
        assert_eq!(index.first(&key(4)), Some(11));
        assert_eq!(index.first(&key(5)), Some(23));
        assert_eq!(index.first(&key(6)), None);
    }
}
