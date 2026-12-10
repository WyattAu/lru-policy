# REQUIREMENTS.md - lru-policy

Proof tiers for the LRU policy. The crate's contract - exact least-recently-*used*
eviction, `len <= capacity`, capacity-0 totality, and structural index/list/slab
integrity - is claimed at the tiers below; this file lists the evidence per
tier (A3 acceptance).

## Property tier (`tests/props.rs`, sampled)

Run in CI by the rust-kit quality job.

| Law | Property |
|---|---|
| differential | eviction victim, `len`, capacity bound, `is_empty`, membership, and recency iteration all equal the naive `VecDeque` model after every operation, for capacities 0..6 and arbitrary key sequences |
| differential-collisions | the same law under a constant hash: correctness cannot depend on hash quality or bucket order |
| allocation | after warming up to capacity, steady-state touch/evict/contains/iteration allocate nothing (`tests/alloc.rs`, counting global allocator) |

## Model-checking tier (kani, `src/verify.rs`)

Scope note: capacity is a concrete small constant per harness (symbolic
allocation sizes are what kills CBMC), keys are symbolic `u8`, and the harnesses
use a deterministic FNV test hasher - the shipped default hasher draws an
environment seed CBMC cannot reason about tractably, and the policy logic is
hasher-generic. Operation sequences are arbitrary within the unwind bound.

| ID | Property | Harness | Result |
|---|---|---|---|
| P1 | Capacity 0 is total: every insert is immediately evicted and returned; nothing retained | `capacity_zero_is_total` | VERIFIED (kani 0.67.0, 2026-12-10) |
| P2 | Touching an existing key never evicts and moves it to the front | `touch_existing_never_evicts` | CBMC WALL (measured): hashbrown HashTable operations do not converge under CBMC even with concrete keys and symbolic control flow (10+ min per harness, unbounded path growth). Covered at the property tier by the proptest differential against the naive model. |
| P3 | Arbitrary bounded ops at capacity 2 match the naive model (eviction order, len bound) and every structural invariant holds after each op (index integrity, acyclicity, slots = live + free) | `bounded_ops_match_the_naive_model` | CBMC WALL (measured): same hashbrown wall. The proptest differential of the same name covers the property over random op sequences at full scale; the kani tier claims only what converged (P1). |

## Loom tier

Not claimed: the crate is single-threaded by design - `Lru` has no shared
state, no atomics, no interior mutability. A thread-safe/shared variant (and
its loom models) is the consumer's concern.

## Fuzz tier

Not claimed: there is no parsing surface. `touch` receives an already-typed
`K`, and the differential property tier covers arbitrary operation sequences.

## Lean tier

Not claimed. The properties are bounded structural invariants over small
machine types where kani is direct evidence, plus an ordering law where the
differential model is the available ladder.
