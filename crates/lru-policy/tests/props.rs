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

/// Mixed touch/remove sequences must agree with the model on every
/// observable: eviction victim, removed key, length, membership, order.
fn check_remove_against_model(capacity: usize, ops: &[(bool, u16)]) {
    let mut lru = Lru::new(capacity);
    let mut model: VecDeque<u16> = VecDeque::new();
    for &(is_touch, key) in ops {
        if is_touch {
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
        } else {
            let removed = lru.remove(&key);
            let expected = model
                .iter()
                .position(|&k| k == key)
                .map(|pos| model.remove(pos).expect("found"));
            assert_eq!(removed, expected, "removed key");
        }
        assert_eq!(lru.len(), model.len(), "len");
        assert_eq!(
            lru.iter_recency().copied().collect::<Vec<_>>(),
            model.iter().copied().collect::<Vec<_>>(),
            "recency order"
        );
        for probe in 0..8u16 {
            assert_eq!(lru.contains(&probe), model.contains(&probe), "contains");
        }
    }
    lru.clear();
    assert!(lru.is_empty(), "clear empties");
    assert_eq!(lru.capacity(), capacity, "clear keeps capacity");
    assert_eq!(lru.iter_recency().count(), 0);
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

    #[test]
    fn remove_and_clear_match_the_model(
        capacity in 0usize..6,
        ops in prop::collection::vec((any::<bool>(), 0u16..8), 0..64),
    ) {
        check_remove_against_model(capacity, &ops);
    }
}
