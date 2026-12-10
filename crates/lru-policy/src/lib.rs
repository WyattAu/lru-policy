//! Synchronous LRU eviction policy: an intrusive doubly-linked recency list
//! over a slab, with a hash index for O(1) lookup.
//!
//! [`Lru`] orders keys by recency and returns eviction victims - it never
//! stores values. Callers keep their own map keyed by the same keys and drop
//! the value when [`Lru::touch`] returns its key.
//!
//! # Contract
//!
//! - Eviction order is exactly least-recently-*used*: touching an existing
//!   key moves it to the front (most recent); a new key enters at the front.
//! - Inserting while full evicts the tail (the least recently used key) as
//!   part of the same [`Lru::touch`] call and returns it.
//! - Capacity 0 is legal: every insert is immediately evicted and the
//!   inserted key itself is returned; the policy never retains it.
//! - `len() <= capacity()` at all times.
//!
//! # Guarantees
//!
//! - O(1) expected [`Lru::touch`] / [`Lru::contains`]; eviction never scans.
//! - No allocation per operation once the slab and index have warmed up to
//!   `capacity` ([`Lru::with_capacity`] preallocates); memory is bounded by
//!   `capacity`.
//! - `no_std` + `alloc`; no unsafe.
//!
//! ```
//! use lru_policy::Lru;
//!
//! let mut lru = Lru::new(2);
//! assert_eq!(lru.touch("a"), None);
//! assert_eq!(lru.touch("b"), None);
//! assert_eq!(lru.touch("a"), None); // "a" is now most recent
//! assert_eq!(lru.touch("c"), Some("b")); // "b" was least recent
//! assert_eq!(lru.iter_recency().copied().collect::<Vec<_>>(), ["c", "a"]);
//! ```

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;
use core::hash::{BuildHasher, Hash};
use hashbrown::{DefaultHashBuilder, HashTable};

/// One slab slot. A live slot holds a key and is linked into the recency
/// list; a free slot holds no key and is linked into the free list through
/// `next`.
struct Entry<K> {
    key: Option<K>,
    prev: Option<usize>,
    next: Option<usize>,
}

impl<K> Entry<K> {
    /// A free slot whose `next` is the next free index.
    const fn free(next: Option<usize>) -> Self {
        Self {
            key: None,
            prev: None,
            next,
        }
    }

    /// A live slot holding `key`, unlinked.
    fn live(key: K) -> Self {
        Self {
            key: Some(key),
            prev: None,
            next: None,
        }
    }
}

/// LRU eviction policy over keys `K`, generic over the hash builder `S`.
///
/// The policy stores each key exactly once (in its slab); the hash index holds
/// only slab indices, and recency lives in the intrusive list - never in hash
/// order. See the [crate docs](crate) for the contract.
pub struct Lru<K, S = DefaultHashBuilder> {
    capacity: usize,
    len: usize,
    index: HashTable<usize>,
    entries: Vec<Entry<K>>,
    /// Most recently used node.
    head: Option<usize>,
    /// Least recently used node (the next eviction victim).
    tail: Option<usize>,
    /// Head of the free-slot list.
    free: Option<usize>,
    hasher: S,
}

impl<K: Hash + Eq> Lru<K, DefaultHashBuilder> {
    /// Creates a policy for `capacity` keys with the default hasher.
    ///
    /// Capacity 0 is legal: every insert is immediately evicted. Nothing is
    /// allocated until the first insert; use [`Lru::with_capacity`] to
    /// preallocate.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self::with_hasher(capacity, DefaultHashBuilder::default())
    }

    /// Creates a policy that can hold `capacity` keys without reallocating.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let mut lru = Self::new(capacity);
        lru.entries.reserve(capacity);
        lru.index = HashTable::with_capacity(capacity);
        lru
    }
}

impl<K: Hash + Eq, S: BuildHasher> Lru<K, S> {
    /// Creates a policy for `capacity` keys using `hasher`.
    #[must_use]
    pub fn with_hasher(capacity: usize, hasher: S) -> Self {
        Self {
            capacity,
            len: 0,
            index: HashTable::new(),
            entries: Vec::new(),
            head: None,
            tail: None,
            free: None,
            hasher,
        }
    }

    /// Records a use of `key`, returning the evicted key when the policy was
    /// already at capacity.
    ///
    /// A new key enters as most recent; when the policy is full the least
    /// recently used key is evicted (before the new key is linked) and
    /// returned. At capacity 0 the inserted key is itself returned and never
    /// retained. Touching a key that is already tracked only moves it to the
    /// front and returns `None`.
    pub fn touch(&mut self, key: K) -> Option<K> {
        if let Some(idx) = self.find(&key) {
            self.move_to_front(idx);
            return None;
        }
        if self.capacity == 0 {
            return Some(key);
        }
        // Evict before allocating: the slab never holds more than `capacity`
        // slots, and `len <= capacity` holds at every step. The victim is the
        // tail, which cannot be `key` (a tracked key was handled above).
        let evicted = if self.len == self.capacity {
            self.evict_tail()
        } else {
            None
        };
        let idx = self.alloc(key);
        self.push_front(idx);
        self.len += 1;
        evicted
    }

    /// Removes `key` from the policy if tracked, returning it. Recency of
    /// the remaining keys is preserved (no reordering beyond the removal).
    pub fn remove(&mut self, key: &K) -> Option<K> {
        let idx = self.find(key)?;
        self.unlink(idx);
        let key = self
            .entries
            .get_mut(idx)
            .and_then(|entry| entry.key.take())?;
        let hash = self.hasher.hash_one(&key);
        if let Ok(entry) = self.index.find_entry(hash, |&i| i == idx) {
            entry.remove();
        }
        if let Some(slot) = self.entries.get_mut(idx) {
            *slot = Entry::free(self.free);
        }
        self.free = Some(idx);
        self.len -= 1;
        Some(key)
    }

    /// Empties the policy (capacity is kept; the slab is reused).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
        self.head = None;
        self.tail = None;
        self.free = None;
        self.len = 0;
    }

    /// Returns whether `key` is currently tracked (without changing recency).
    #[must_use]
    pub fn contains(&self, key: &K) -> bool {
        self.find(key).is_some()
    }

    /// Returns the slab index of `key`, if tracked.
    fn find(&self, key: &K) -> Option<usize> {
        let hash = self.hasher.hash_one(key);
        self.index
            .find(hash, |&idx| {
                self.entries.get(idx).and_then(|entry| entry.key.as_ref()) == Some(key)
            })
            .copied()
    }

    /// Allocates a slot for `key` (reusing a free slot when possible) and
    /// indexes it. The slot is returned unlinked.
    fn alloc(&mut self, key: K) -> usize {
        let idx = if let Some(idx) = self.free {
            self.free = self.entries.get(idx).and_then(|entry| entry.next);
            if let Some(slot) = self.entries.get_mut(idx) {
                *slot = Entry::live(key);
            }
            idx
        } else {
            let idx = self.entries.len();
            self.entries.push(Entry::live(key));
            idx
        };
        let hash = match self.entries.get(idx).and_then(|entry| entry.key.as_ref()) {
            Some(key) => self.hasher.hash_one(key),
            None => 0,
        };
        // Resizing re-hashes stored indices through the slab: keys live
        // exactly once, in `entries`. The `None` arm is unreachable (the table
        // only ever stores live indices) but keeps the closure total.
        let Self {
            index,
            entries,
            hasher,
            ..
        } = self;
        index.insert_unique(hash, idx, |&i| {
            match entries.get(i).and_then(|entry| entry.key.as_ref()) {
                Some(key) => hasher.hash_one(key),
                None => 0,
            }
        });
        idx
    }

    /// Removes the tail from the list, index, and slab; returns its key.
    fn evict_tail(&mut self) -> Option<K> {
        let idx = self.tail?;
        self.unlink(idx);
        let key = self
            .entries
            .get_mut(idx)
            .and_then(|entry| entry.key.take())?;
        let hash = self.hasher.hash_one(&key);
        if let Ok(entry) = self.index.find_entry(hash, |&i| i == idx) {
            entry.remove();
        }
        if let Some(slot) = self.entries.get_mut(idx) {
            *slot = Entry::free(self.free);
        }
        self.free = Some(idx);
        self.len -= 1;
        Some(key)
    }

    /// Links `idx` at the front (most recent).
    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        if let Some(slot) = self.entries.get_mut(idx) {
            slot.prev = None;
            slot.next = old_head;
        }
        if let Some(head) = old_head {
            if let Some(slot) = self.entries.get_mut(head) {
                slot.prev = Some(idx);
            }
        } else {
            self.tail = Some(idx);
        }
        self.head = Some(idx);
    }

    /// Unlinks `idx` from the recency list.
    fn unlink(&mut self, idx: usize) {
        let Some(entry) = self.entries.get(idx) else {
            return;
        };
        let (prev, next) = (entry.prev, entry.next);
        if let Some(prev) = prev {
            if let Some(slot) = self.entries.get_mut(prev) {
                slot.next = next;
            }
        } else {
            self.head = next;
        }
        if let Some(next) = next {
            if let Some(slot) = self.entries.get_mut(next) {
                slot.prev = prev;
            }
        } else {
            self.tail = prev;
        }
        if let Some(slot) = self.entries.get_mut(idx) {
            slot.prev = None;
            slot.next = None;
        }
    }

    /// Moves a tracked node to the front.
    fn move_to_front(&mut self, idx: usize) {
        if self.head == Some(idx) {
            return;
        }
        self.unlink(idx);
        self.push_front(idx);
    }
}

impl<K, S> Lru<K, S> {
    /// Number of tracked keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no keys are tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Maximum number of tracked keys.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Iterates tracked keys most-recent first.
    pub fn iter_recency(&self) -> impl Iterator<Item = &K> + '_ {
        let mut cursor = self.head;
        core::iter::from_fn(move || {
            let idx = cursor?;
            let entry = self.entries.get(idx)?;
            cursor = entry.next;
            entry.key.as_ref()
        })
    }
}

#[cfg(any(test, kani))]
#[allow(clippy::panic)] // invariant checker: a broken invariant must abort loudly
impl<K: Hash + Eq, S: BuildHasher> Lru<K, S> {
    /// Panics if any structural invariant is broken. Test/kani only.
    ///
    /// Invariants: `len <= capacity`; `len` equals both the indexed count and
    /// the recency-list count; the list is acyclic and every live node is
    /// indexed exactly once; the reverse list reaches every node; slots are
    /// exactly live + free; capacity 0 retains nothing.
    fn check_invariants(&self) {
        assert!(self.len <= self.capacity, "len exceeds capacity");
        assert_eq!(self.len, self.index.len(), "len and index disagree");

        let mut cursor = self.head;
        let mut forward = 0usize;
        while let Some(idx) = cursor {
            assert!(forward < self.len, "recency list cycle or overrun");
            let Some(entry) = self.entries.get(idx) else {
                panic!("recency list points outside the slab")
            };
            let Some(key) = &entry.key else {
                panic!("live node without a key")
            };
            let hash = self.hasher.hash_one(key);
            assert_eq!(
                self.index.find(hash, |&i| i == idx),
                Some(&idx),
                "key not indexed"
            );
            forward += 1;
            cursor = entry.next;
        }
        assert_eq!(forward, self.len, "recency list does not reach every key");

        let mut cursor = self.tail;
        let mut backward = 0usize;
        while let Some(idx) = cursor {
            assert!(backward < self.len, "reverse list cycle or overrun");
            let Some(entry) = self.entries.get(idx) else {
                panic!("reverse list points outside the slab")
            };
            backward += 1;
            cursor = entry.prev;
        }
        assert_eq!(backward, self.len, "reverse list does not reach every key");

        let mut cursor = self.free;
        let mut free = 0usize;
        while let Some(idx) = cursor {
            assert!(free < self.entries.len(), "free list cycle or overrun");
            let Some(entry) = self.entries.get(idx) else {
                panic!("free list points outside the slab")
            };
            assert!(entry.key.is_none(), "free slot holds a key");
            free += 1;
            cursor = entry.next;
        }
        assert_eq!(
            free + self.len,
            self.entries.len(),
            "slots are not exactly live + free"
        );

        if self.capacity == 0 {
            assert_eq!(self.len, 0, "capacity 0 retains nothing");
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::Lru;

    #[test]
    fn capacity_zero_evicts_immediately() {
        let mut lru: Lru<u32> = Lru::new(0);
        assert_eq!(lru.touch(7), Some(7));
        assert_eq!(lru.len(), 0);
        assert!(lru.is_empty());
        assert!(!lru.contains(&7));
        assert_eq!(lru.iter_recency().count(), 0);
        lru.check_invariants();
    }

    #[test]
    fn eviction_is_least_recently_used() {
        let mut lru = Lru::new(2);
        assert_eq!(lru.touch(1), None);
        assert_eq!(lru.touch(2), None);
        assert_eq!(lru.touch(1), None); // 1 is now most recent
        assert_eq!(lru.touch(3), Some(2)); // 2 was least recent
        assert_eq!(lru.iter_recency().copied().collect::<Vec<_>>(), [3, 1]);
        lru.check_invariants();
    }

    #[test]
    fn touch_existing_moves_to_front_without_evicting() {
        let mut lru = Lru::new(2);
        lru.touch(1);
        lru.touch(2);
        assert_eq!(lru.touch(2), None);
        assert_eq!(lru.iter_recency().copied().collect::<Vec<_>>(), [2, 1]);
        lru.check_invariants();
    }

    #[test]
    fn slab_stays_bounded_by_capacity() {
        let mut lru = Lru::new(3);
        for key in 0..100u32 {
            lru.touch(key);
            assert!(lru.entries.len() <= 3, "slab grows past capacity");
            lru.check_invariants();
        }
        assert_eq!(lru.len(), 3);
        assert_eq!(
            lru.iter_recency().copied().collect::<Vec<_>>(),
            [99, 98, 97]
        );
    }

    #[test]
    fn iteration_is_most_recent_first() {
        let mut lru = Lru::new(4);
        for key in [10, 20, 30] {
            lru.touch(key);
        }
        lru.touch(10);
        assert_eq!(
            lru.iter_recency().copied().collect::<Vec<_>>(),
            [10, 30, 20]
        );
    }
}

#[cfg(kani)]
mod verify;
