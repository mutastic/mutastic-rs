//! `.mutastic/baseline.yaml`, as `mutastic-core`'s [`baseline`](mutastic_core::baseline) reads
//! and writes it for every edition, with which of a run's mutants it holds and `run
//! --fail-on-new`'s verdict on a run: here, each entry's words for a Rust run's mutant.

pub use mutastic_core::baseline::*;

use crate::engine::Report;

/// An entry for each mutant no test catches, in the file's order: the core's.
pub fn entries(report: &Report) -> Vec<Entry> {
    mutastic_core::baseline::entries::<crate::rust_edition::Rust>(report)
}
