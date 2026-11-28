//! `.mutastic/baseline.yaml`, as `mutastic-core`'s [`baseline`](mutastic_core::baseline) reads
//! and writes it for every edition, with which of a run's mutants it holds and `run
//! --fail-on-new`'s verdict on a run: here, each entry's words for a Rust run's mutant.

pub use mutastic_core::baseline::*;

use crate::engine::Report;

/// An entry for each mutant no test catches, in the file's order: by function, then id.
pub fn entries(report: &Report) -> Vec<Entry> {
    let mut entries: Vec<(String, Entry)> = report
        .results
        .iter()
        .filter(|result| uncaught(result))
        .map(|result| {
            let mutant = &report.found.mutants[result.mutant];
            let function = &report.found.functions[mutant.function];
            let entry = Entry {
                id: mutant.id.clone(),
                at: format!("{}, line {}", function.path, mutant.line),
                change: crate::words::advise(mutant, &function.name, &Default::default()).change,
            };
            (function.path.clone(), entry)
        })
        .collect();
    entries.sort_by(|(a, first), (b, second)| (a, &first.id).cmp(&(b, &second.id)));
    entries.into_iter().map(|(_, entry)| entry).collect()
}
