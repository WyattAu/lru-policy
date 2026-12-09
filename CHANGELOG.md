# Changelog

All notable changes to lru-policy. Format: Keep a Changelog; versioning: semver.

## [0.1.0] - 2026-12-09

### Added

- `Lru<K>` (generic over `K: Hash + Eq` and the hash builder): intrusive doubly-linked recency list over a slab with a free list, `hashbrown::HashTable` index of slab indices. O(1) touch/evict, memory bounded by capacity, no allocation per operation after warm-up.
- `new`, `with_capacity`, `with_hasher` constructors; `touch`, `contains`, `len`, `is_empty`, `capacity`, `iter_recency` (most-recent first).
- Capacity-0 totality: every insert is immediately evicted and returned.
- Evidence ladder: proptest differential against a naive `VecDeque` model (including a total-collision hasher), counting-allocator allocation test, kani harnesses for index integrity, capacity accounting, eviction order, and capacity-0 totality (`src/verify.rs`, P1-P3 in `crates/lru-policy/REQUIREMENTS.md`), iai benches.
- Absorbs the hand-rolled LRU in Tachyon (4x) and ldir (2x). Consumer migrations are a follow-up task.
