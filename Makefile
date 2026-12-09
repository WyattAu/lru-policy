# Thin wrapper over cargo: the same verbs everywhere (OMNI-CORE 2, with
# bench per ADR-0022). CI mirrors these exact commands via rust-kit.

.PHONY: build test bench lint fmt fmt-check coverage verify ci clean

build:
	cargo build --workspace --all-features --locked

test:
	cargo nextest run --workspace --all-features --locked

bench:
	# Deterministic counters only (ADR-0022): wall clock is visibility,
	# never a verdict.
	IAI_CALLGRIND_RUNNER="$$(command -v iai-callgrind-runner)" cargo bench --workspace

lint:
	cargo clippy --workspace --all-features --all-targets --locked -- -D warnings

fmt:
	cargo fmt --all

fmt-check:
	cargo fmt --all --check

coverage:
	cargo llvm-cov --workspace --all-features --summary-only

verify:
	cargo kani --workspace --all-features

ci: fmt-check lint build test verify

clean:
	cargo clean
