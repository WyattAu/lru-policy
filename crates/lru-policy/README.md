# lru-policy

Synchronous LRU eviction policy for Rust: an intrusive recency list over a
slab, indexed by a hash table. Keys only - the policy orders them and returns
eviction victims; your map keeps the values.

Part of the [WyattAu](https://github.com/WyattAu) `-kit` leaf family.

## Why

LRU was hand-rolled 4x in Tachyon and 2x in ldir; cache-pal covers async Moka
configuration, not a synchronous policy primitive. This is the one
implementation: O(1) touch/evict, memory bounded by capacity, no allocation
per operation after warm-up, `no_std` + `alloc`, no unsafe.

## Contract

- Eviction is exactly least-recently-*used*: touching an existing key moves
  it to the front; a new key enters at the front; inserting while full
  evicts the tail and returns it from the same `touch` call.
- Capacity 0 is legal: every insert is immediately evicted and the inserted
  key itself is returned.
- `len() <= capacity()` at all times; free slab slots are reused.

## Example

```rust
use lru_policy::Lru;

let mut lru = Lru::new(2);
assert_eq!(lru.touch("a"), None);
assert_eq!(lru.touch("b"), None);
assert_eq!(lru.touch("a"), None); // "a" is now most recent
assert_eq!(lru.touch("c"), Some("b")); // "b" was least recent
assert_eq!(lru.iter_recency().copied().collect::<Vec<_>>(), ["c", "a"]);
```

## Status

First public release; API may evolve before 1.0.

License: Apache-2.0.
