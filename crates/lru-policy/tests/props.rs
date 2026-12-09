//! Property ladder: differential testing against a naive recency model.
//!
//! The model is a `VecDeque` in most-recent-first order - the obvious
//! implementation the policy replaces. Every observable behavior (eviction
//! victim, length, membership, recency iteration) must agree after every
//! operation, for capacities 0..6 and arbitrary key sequences.

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fmt::Debug;
use std::hash::Hash;

use lru_policy::Lru;
use proptest::prelude::*;

/// Runs `ops` against both the policy and the naive model, asserting the
/// full observable state agrees after each operation.
fn check_against_model<K>(capacity: usize, ops: &[K])
where
    K: Hash + Eq + Copy + Debug,
{
    let mut lru = Lru::new(capacity);
    let mut model: VecDeque<K> = VecDeque::new();
    for &key in ops {
        let evicted = lru.touch(key);

        if let Some(pos) = model.iter().position(|&k| k == key) {
            model.remove(pos);
        }
        model.push_front(key);
        let expected = if model.len() > capacity {
            model.pop_back()
        } else {
            None
        };

        assert_eq!(evicted, expected, "eviction victim");
        assert_eq!(lru.len(), model.len(), "len");
        assert!(lru.len() <= capacity, "len bound");
        assert_eq!(lru.is_empty(), model.is_empty(), "is_empty");
        assert_eq!(
            lru.iter_recency().copied().collect::<Vec<_>>(),
            model.iter().copied().collect::<Vec<_>>(),
            "recency order"
        );
        for &probe in ops {
            assert_eq!(lru.contains(&probe), model.contains(&probe), "contains");
        }
    }
}

/// Key with a constant hash: every key collides, forcing the index's equality
/// path and eviction-by-index removal through collision chains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colliding(u8);

impl Hash for Colliding {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Deliberately independent of the value: all keys share one hash.
        state.write_u8(0);
    }
}

proptest! {
    #[test]
    fn differential_against_naive_model(
        capacity in 0usize..6,
        ops in prop::collection::vec(0u16..8, 0..64),
    ) {
        check_against_model(capacity, &ops);
    }

    /// Same differential law with a degenerate hasher: correctness must not
    /// depend on hash quality or bucket order.
    #[test]
    fn differential_under_total_hash_collisions(
        capacity in 0usize..6,
        ops in prop::collection::vec(0u8..6, 0..64),
    ) {
        let keys: Vec<Colliding> = ops.into_iter().map(Colliding).collect();
        check_against_model(capacity, &keys);
    }
}
