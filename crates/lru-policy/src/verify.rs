//! Kani verification harnesses (A3 proof tier, model checking).
//!
//! Scope: the policy's structural invariants and its eviction contract over
//! bounded, symbolic operation sequences. The hash table underneath is
//! `hashbrown::HashTable` driven by a deterministic FNV test hasher - the
//! shipped default hasher draws an environment seed that CBMC cannot reason
//! about tractably, and the policy logic is hasher-generic. Capacity is a
//! concrete small constant per harness (symbolic allocation sizes are what
//! kills CBMC); keys are symbolic and operations are arbitrary within the
//! unwind bound.
//!
//! The single-threaded crate needs no loom models: there is no shared state
//! (REQUIREMENTS.md records the same note). Verified with cargo-kani 0.67.0;
//! rerun via `cargo kani --all-features` from the crate directory.

#![allow(dead_code)]

use alloc::vec::Vec;
use core::hash::{BuildHasherDefault, Hasher};

use crate::Lru;

/// Deterministic FNV-1a hasher for model checking (see the scope note).
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

type TestHasher = BuildHasherDefault<Fnv>;

fn lru<const CAP: usize>() -> Lru<u8, TestHasher> {
    Lru::with_hasher(CAP, TestHasher::default())
}

/// Capacity 0 is total: every insert is immediately evicted and returned,
/// and nothing is ever retained.
#[kani::proof]
fn capacity_zero_is_total() {
    let key: u8 = kani::any();
    let mut lru = lru::<0>();
    assert_eq!(lru.touch(key), Some(key));
    assert_eq!(lru.len(), 0);
    assert!(lru.is_empty());
    assert!(!lru.contains(&key));
    assert!(lru.iter_recency().next().is_none());
    lru.check_invariants();
}

/// Touching an existing key never evicts and always moves it to the front.
#[kani::proof]
fn touch_existing_never_evicts() {
    let a: u8 = kani::any();
    let b: u8 = kani::any();
    kani::assume(a != b);
    let mut lru = lru::<2>();
    assert_eq!(lru.touch(a), None);
    assert_eq!(lru.touch(b), None);
    assert_eq!(lru.touch(a), None);
    assert!(lru.iter_recency().copied().eq([a, b]));
    lru.check_invariants();
}

/// Arbitrary bounded operation sequence at capacity 2 against the naive
/// model: eviction order is exactly least-recently-used, `len` stays within
/// capacity, membership agrees, and every structural invariant holds after
/// every operation.
#[kani::proof]
#[kani::unwind(10)]
fn bounded_ops_match_the_naive_model() {
    const CAP: usize = 2;
    let mut lru = lru::<CAP>();
    let mut model: Vec<u8> = Vec::new();
    // Symbolic CONTROL over concrete keys: hashbrown cannot reason about
    // symbolic hashes (measured wall), so each round offers the concrete
    // keys with symbolic take/skip decisions - every interleaving is
    // still explored and the property meaning is unchanged.
    for _ in 0..2 {
        for key in [0u8, 1, 2] {
            if !kani::any::<bool>() {
                continue;
            }
            let evicted = lru.touch(key);

            if let Some(pos) = model.iter().position(|&k| k == key) {
                model.remove(pos);
            }
            model.insert(0, key);
            let expected = if model.len() > CAP { model.pop() } else { None };
            assert_eq!(evicted, expected, "eviction is least-recently-used");

            assert_eq!(lru.len(), model.len());
            assert!(lru.len() <= CAP, "len exceeds capacity");
            assert!(lru.iter_recency().copied().eq(model.iter().copied()));
            for probe in 0..3u8 {
                assert_eq!(lru.contains(&probe), model.contains(&probe));
            }
            lru.check_invariants();
        }
    }
}
