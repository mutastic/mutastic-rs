//! The tests watched since a run named them likely flaky (decision 27), as `mutastic-core`'s
//! [`watch`](mutastic_core::watch) keeps them for every edition: here, what a Rust run makes of
//! them.

pub use mutastic_core::watch::*;

use std::collections::BTreeMap;

use crate::engine::Report;

/// The watch after a full run, and what became of each test it watched: the core's.
pub fn after(
    before: &BTreeMap<String, usize>,
    report: &Report,
) -> (BTreeMap<String, usize>, Vec<Watched>) {
    mutastic_core::watch::after::<crate::rust_edition::Rust>(before, report)
}

/// What a run that doesn't change the watch says of it: the core's.
pub fn unchanged(watch: &BTreeMap<String, usize>, report: &Report) -> Vec<Watched> {
    mutastic_core::watch::unchanged::<crate::rust_edition::Rust>(watch, report)
}
