//! How long a mutant's tests may run before it's timed out: the core's (`limits`), with the
//! threads libtest runs a binary's tests on.

#![expect(
    clippy::disallowed_methods,
    reason = "the test threads the user asked for"
)]

pub use mutastic_core::limits::*;

/// How many threads libtest runs a binary's tests on: `RUST_TEST_THREADS`, which the tests'
/// processes inherit, else the cores.
pub fn test_threads() -> usize {
    std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|threads| threads.parse::<usize>().ok())
        .filter(|&threads| threads > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(usize::from))
        .unwrap_or(1)
}
