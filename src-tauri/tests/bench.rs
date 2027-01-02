//! Release benchmark for template matching latency and allocations.
//!
//! This binary installs a counting `#[global_allocator]` wrapping
//! `std::alloc::System`. Allocation counters are reset immediately before the
//! measured call and read immediately after it, so test-harness allocations are
//! not included.
//!
//! Run:
//!   cargo test --release --test bench -- --ignored --nocapture --test-threads=1
//! Override iteration count (default 3, after 1 warmup call):
//!   MIMIC_BENCH_ITERS=5 cargo test --release --test bench -- --ignored --nocapture --test-threads=1

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use common::build_cases;

struct CountingAllocator;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static REALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static REALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        REALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[derive(Clone, Copy, Default)]
struct AllocSnapshot {
    alloc_count: usize,
    alloc_bytes: usize,
    realloc_count: usize,
    realloc_bytes: usize,
    dealloc_count: usize,
}

fn reset_counters() {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    REALLOC_COUNT.store(0, Ordering::SeqCst);
    REALLOC_BYTES.store(0, Ordering::SeqCst);
    DEALLOC_COUNT.store(0, Ordering::SeqCst);
}

fn snapshot() -> AllocSnapshot {
    let alloc_ops = ALLOC_COUNT.load(Ordering::SeqCst);
    let realloc_ops = REALLOC_COUNT.load(Ordering::SeqCst);
    let alloc_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    let realloc_bytes = REALLOC_BYTES.load(Ordering::SeqCst);
    AllocSnapshot {
        alloc_count: alloc_ops + realloc_ops,
        alloc_bytes: alloc_bytes + realloc_bytes,
        realloc_count: realloc_ops,
        realloc_bytes,
        dealloc_count: DEALLOC_COUNT.load(Ordering::SeqCst),
    }
}

#[test]
#[ignore = "benchmark: run with cargo test --release --test bench -- --ignored --nocapture --test-threads=1"]
fn benchmark_latency_and_allocations() {
    let iterations = std::env::var("MIMIC_BENCH_ITERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(3)
        .max(1);
    let warmup_calls = 1usize;
    let cases = build_cases();

    println!(
        "benchmark: {} cases, warmup={} call, iterations={} (median), allocations measured on one call after warmup",
        cases.len(),
        warmup_calls,
        iterations
    );
    println!(
        "{:<28} {:<12} {:>10} {:>10} {:>10} {:>11} {:>13} {:>8} {:>11} {:>9}",
        "case",
        "mode",
        "median_ms",
        "min_ms",
        "max_ms",
        "alloc_count",
        "alloc_bytes",
        "reallocs",
        "realloc_bytes",
        "deallocs"
    );

    for case in &cases {
        for _ in 0..warmup_calls {
            black_box(case.run());
        }

        let mut samples = Vec::with_capacity(iterations);
        for _ in 0..iterations {
            let start = Instant::now();
            let result = case.run();
            let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
            black_box(result);
            samples.push(elapsed_ms);
        }
        samples.sort_by(|left, right| left.total_cmp(right));
        let median_ms = samples[samples.len() / 2];
        let min_ms = samples[0];
        let max_ms = samples[samples.len() - 1];

        // The latency loop above already warmed the rayon pool and any lazy
        // state, so this single call measures steady-state allocations.
        reset_counters();
        let result = case.run();
        black_box(result);
        let allocation = snapshot();

        println!(
            "{:<28} {:<12} {:>10.3} {:>10.3} {:>10.3} {:>11} {:>13} {:>8} {:>11} {:>9}",
            case.name,
            case.mode,
            median_ms,
            min_ms,
            max_ms,
            allocation.alloc_count,
            allocation.alloc_bytes,
            allocation.realloc_count,
            allocation.realloc_bytes,
            allocation.dealloc_count
        );
    }
}
