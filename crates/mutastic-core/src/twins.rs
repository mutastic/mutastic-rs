//! Mutants at one place that always do the same: twins, as the editions' contract has them. Each
//! is still made, so its id keeps working, but only one of them runs, and each other is skipped as
//! `twin: same as <id>`, naming it, so the place counts once in the score.
//!
//! An edition says what a mutant does as keys ([`Mutant::twin_keys`]): two that share a key are
//! twins. Every edition has [`code_key`], the same code; an edition may add keys of its own, as
//! the Rust edition's for a comparison of a value it proves unsigned with 0.
//!
//! The one that runs is the first in the defaults, then stronger, then extended, in the order the
//! mutants are found; a mutant whose twins aren't in the run's operators runs as any mutant does.

use std::collections::BTreeMap;

use crate::sites::Mutant;
pub use crate::sites::{partner_of, SAME_AS};

/// The key two mutants share when they make the same code: the same bytes of the same file
/// replaced by the same text, in the same form.
pub fn code_key(mutant: &Mutant) -> String {
    format!(
        "code@{}:{}..{}:{:?}:{}",
        mutant.file.display(),
        mutant.site.start,
        mutant.site.end,
        mutant.form,
        mutant.replacement
    )
}

/// Which set an operator is in: the defaults first, then stronger, then the rest.
fn tier(operator: &str, defaults: &[&str], stronger: &[&str]) -> usize {
    if defaults.contains(&operator) {
        0
    } else if stronger.contains(&operator) {
        1
    } else {
        2
    }
}

/// Skips each mutant that is the same as one found before it of a set, as the same as the one of
/// the set that runs: the first in `defaults`, then in `stronger`, then any other. Only a mutant
/// that would run is one: a skip of another kind says more.
pub fn mark(mutants: &mut [Mutant], defaults: &[&str], stronger: &[&str]) {
    // Each mutant's set, as the index of the first mutant in it: two that share a key are in one.
    let mut set: Vec<usize> = (0..mutants.len()).collect();
    fn first(set: &mut [usize], at: usize) -> usize {
        let mut at = at;
        while set[at] != at {
            set[at] = set[set[at]];
            at = set[at];
        }
        at
    }
    let mut by_key: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, mutant) in mutants.iter().enumerate() {
        if mutant.skipped.is_some() {
            continue;
        }
        for key in &mutant.twin_keys {
            match by_key.get(key.as_str()) {
                Some(&other) => {
                    let (one, two) = (first(&mut set, other), first(&mut set, index));
                    set[one.max(two)] = one.min(two);
                }
                None => {
                    by_key.insert(key, index);
                }
            }
        }
    }
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, mutant) in mutants.iter().enumerate() {
        if mutant.skipped.is_none() {
            members
                .entry(first(&mut set, index))
                .or_default()
                .push(index);
        }
    }
    for twins in members.values().filter(|twins| twins.len() > 1) {
        let Some(&runs) = twins
            .iter()
            .min_by_key(|&&index| (tier(mutants[index].operator, defaults, stronger), index))
        else {
            continue;
        };
        let id = mutants[runs].id.clone();
        for &index in twins.iter().filter(|&&index| index != runs) {
            mutants[index].skipped = Some(format!("{SAME_AS}{id}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{Change, Form};

    fn mutant(id: &str, operator: &'static str, replacement: &str) -> Mutant {
        let mut mutant = Mutant {
            ordinal: 1,
            id: id.to_string(),
            fingerprint: String::new(),
            operator,
            change: Change::Returns {
                value: replacement.to_string(),
            },
            file: "src/lib.rs".into(),
            site: 10..15,
            caret: 10..15,
            replacement: replacement.to_string(),
            operands: Vec::new(),
            line: 1,
            column: 1,
            function: 0,
            near_unsafe: None,
            form: Form::Expression,
            claimed: None,
            skipped: None,
            twin_keys: Vec::new(),
        };
        mutant.twin_keys = vec![code_key(&mutant)];
        mutant
    }

    #[test]
    fn of_twins_the_first_in_the_defaults_runs_and_the_others_name_it() {
        let mut mutants = vec![
            mutant("m00000001", "mutastic/extended", "true"),
            mutant("m00000002", "mutastic/stronger", "true"),
            mutant("m00000003", "mutastic/default", "true"),
            mutant("m00000004", "mutastic/default", "false"),
        ];
        mark(&mut mutants, &["mutastic/default"], &["mutastic/stronger"]);
        let skipped: Vec<Option<&str>> = mutants.iter().map(|m| m.skipped.as_deref()).collect();
        assert_eq!(
            skipped,
            [
                Some("twin: same as m00000003"),
                Some("twin: same as m00000003"),
                None,
                None
            ]
        );
        assert_eq!(partner_of(&mutants[0]), Some("m00000003"));
    }

    #[test]
    fn a_mutant_skipped_for_another_reason_is_no_ones_twin() {
        let mut mutants = vec![
            mutant("m00000001", "mutastic/default", "true"),
            mutant("m00000002", "mutastic/default", "true"),
        ];
        mutants[0].skipped = Some("equivalent: the same value".to_string());
        mark(&mut mutants, &["mutastic/default"], &[]);
        assert_eq!(mutants[1].skipped, None);
    }
}
