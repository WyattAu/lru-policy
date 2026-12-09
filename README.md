# lru-policy

Synchronous LRU eviction policy: an intrusive doubly-linked recency list over a slab, with a hash index for O(1) lookup. The 2026-12 survey found LRU hand-rolled 4x in Tachyon and 2x in ldir, while cache-pal covers only async Moka *configuration* - no synchronous policy primitive exists; this kit is the one implementation every repo can adopt.

## Rigor contract

- **Exact eviction order**: least-recently-*used*. Touching an existing key moves it to the front; a new key enters at the front; inserting while full evicts the tail as part of the same `touch` and returns it. Capacity 0 is total: every insert is immediately evicted and returned.
- **Bounded memory**: the slab holds at most `capacity` slots (free slots are reused) and the index at most `capacity` entries. `len() <= capacity()` always.
- **Allocation-free per operation** after warm-up: `with_capacity` preallocates; steady-state touch/evict and iteration allocate nothing (verified by a counting allocator).
- **O(1) expected** touch/contains; eviction never scans.
- **Single-threaded by design**: no loom models (there is no shared state); the shared/thread-safe variant is the consumer's concern.
- **No parsing surface**: no fuzz target.
- **`no_std` + `alloc`**, one runtime dependency (`hashbrown`, the no_std `HashMap`), no unsafe, tier-A lints (pedantic clippy `-D warnings`, `unsafe_code`/`missing_docs` denied, panics denied).
- **Verified**: proptest differential against a naive `VecDeque` model (arbitrary capacities 0..6, including a total-collision hasher), a counting-allocator allocation test, and kani harnesses (`crates/lru-policy/REQUIREMENTS.md` records verdicts).

## API (v0.1.0)

| Item | Law |
|---|---|
| `Lru::<K>::new(capacity)` | lazy: no allocation until first insert |
| `Lru::with_capacity(capacity)` | preallocates slab + index for `capacity` keys |
| `Lru::with_hasher(capacity, hasher)` | custom `BuildHasher` (default: hashbrown's) |
| `touch(K) -> Option<K>` | record use; returns the evicted least-recently-used key when full |
| `contains(&K) -> bool` | membership without recency change |
| `len()` / `is_empty()` / `capacity()` | `len <= capacity` invariant |
| `iter_recency()` | tracked keys, most-recent first |

## Gates

`make ci` = fmt-check, clippy `-D warnings` (all features, all targets), build, nextest, `cargo kani`. CI runs the pinned estate rust-kit workflow (tier a: coverage >= 90%, miri, iai counters, machete) with the kani input at 0.67.0, the version the REQUIREMENTS.md verdicts were recorded with.

Status: v0.1.0 (2026-12-09, serial-sweep program). License: Apache-2.0.
