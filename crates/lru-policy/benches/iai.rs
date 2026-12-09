//! Deterministic instruction-count benchmarks (ADR-0022): iai gates
//! counter regressions, criterion-style wall clock does not.
// the group macro generates undocumented pub items; bench target only
#![allow(missing_docs)]

use std::hint::black_box;

use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use lru_policy::Lru;

/// A policy warmed to `capacity` keys (keys `0..capacity`, most recent last),
/// built in the setup so construction is not measured.
fn warmed(capacity: usize) -> Lru<u64> {
    let mut lru = Lru::with_capacity(capacity);
    for key in 0..capacity as u64 {
        lru.touch(key);
    }
    lru
}

// Cache hit: hash lookup + move-to-front.
#[library_benchmark]
#[bench::hit(warmed(64))]
fn bench_touch_hit(mut lru: Lru<u64>) -> Option<u64> {
    black_box(lru.touch(black_box(32)))
}

// Cache miss at capacity: insert + tail eviction.
#[library_benchmark]
#[bench::evict(warmed(64))]
fn bench_touch_miss_evict(mut lru: Lru<u64>) -> Option<u64> {
    black_box(lru.touch(black_box(999)))
}

// Observability walk: most-recent-first iteration.
#[library_benchmark]
#[bench::walk(warmed(64))]
fn bench_iter_recency(lru: Lru<u64>) -> usize {
    black_box(lru.iter_recency().count())
}

library_benchmark_group!(
    name = policy;
    benchmarks = bench_touch_hit, bench_touch_miss_evict, bench_iter_recency
);

main!(library_benchmark_groups = policy);
