# AGENTS.md

Synchronous LRU eviction policy: intrusive doubly-linked recency list over a slab + hash index, keys only (callers keep the values). Extracted from the hand-rolled LRU in Tachyon (4x) and ldir (2x); cache-pal only covers async Moka config. Leaf crate (L0): one runtime dep (`hashbrown`, the no_std HashMap), `no_std` + `alloc`, tier-A lints.

## The contract
- Eviction order is exactly least-recently-*used*, carried by the intrusive list - never by hash-table iteration order. Touch existing = move to front; insert while full = evict tail and return it from the same `touch`; capacity 0 = every insert immediately evicted and returned.
- `len() <= capacity()` always; slab slots are reused through the free list so memory is capacity-bounded. Do not add a per-operation allocation path.
- The hash table stores only slab indices; each key is stored exactly once (in the slab). Resize re-hashes through the slab.
- Do not add dependencies without a survey note; this crate is a leaf every repo can adopt.
- Do not weaken inherited lints; `#[allow]` needs a one-line justification.
- Behavior pins: `tests/props.rs` is the differential model (VecDeque), `tests/alloc.rs` the allocation contract, `src/verify.rs` the kani harnesses. Rerun `make verify` after touching list/index/slab logic and update `crates/lru-policy/REQUIREMENTS.md` verdicts.
- Loom is explicitly not claimed: the crate is single-threaded by design; a shared variant is the consumer's concern.
- CI pins rust-kit@`6e0acc0` (tier a) with the kani input at 0.67.0; the kani job is green iff every harness verifies.
