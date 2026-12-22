//! `.mutastic/baseline.yaml`: the mutants a project missed when its baseline was taken, by id,
//! written by `mutastic baseline` and committed. A miss that isn't in it is new: `gate` holds only
//! new misses, `next` offers them first, and `run --fail-on-new` fails only on them. It shrinks
//! with `baseline --prune` as tests catch its mutants, and is never rewritten to take in new
//! misses, or it would hide them. The same file, in the same shape, as the Java edition's:
//!
//! ```yaml
//! operators: defaults
//! baseline:
//!   - id: mb2f8ae57
//!     at: 'pricing::Pricing::discount, line 26'
//!     change: '`>=` becomes `>`'
//! ```
//!
//! Ids alone decide: a mutant's id is a hash of what it is, without its line, so it stays the same
//! while code around it moves. `at` and `change` are for whoever reads a diff of it. One entry an
//! id, in order of function and then id, so a line moving doesn't reorder it.
//!
//! `operators:` is the set the run that took it chose, as `--operators` or `mutastic.yaml` chose
//! it: a mutant only another set makes isn't in a baseline taken without it, so `--prune` under
//! another set would take it for gone. A baseline from before it was written has none.
//!
//! `timeouts:`, after the misses, lists the mutants that timed out when it was taken, entries as
//! theirs are (decision 85). A timeout counts as caught, but on a faster machine the same mutant
//! may finish with no test failing: `run --fail-on-new` says such a one, and doesn't fail on it.
//! `gate`, `next` and `--prune` read the misses alone. A baseline with no timeouts has no list,
//! and one from before it was written reads as before.

use std::collections::BTreeSet;
use std::path::Path;

use crate::edition::Extension;
use crate::run::{MutantResult, Report};
use crate::status::Status;

/// The file, in the project's directory.
pub const FILE: &str = ".mutastic/baseline.yaml";

const HEADER: &[&str] = &[
    "# The mutants this project missed when its baseline was taken, written by `mutastic baseline`.",
    "# Commit it. A miss that isn't here is new: the gate holds only new misses. As tests",
    "# catch these, `mutastic baseline --prune` drops them; it never takes in new misses.",
];

/// One mutant, with where it is and what it changes, for the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The mutant's id: `mb2f8ae57`.
    pub id: String,
    /// Where it is: `pricing::Pricing::discount, line 26`.
    pub at: String,
    /// What it changes, in words: `` `>=` becomes `>` ``.
    pub change: String,
}

/// The id an entry's first line names: `  - id: mb2f8ae57`.
fn id_on(line: &str) -> Option<&str> {
    let id = line.trim().strip_prefix("- id:")?.trim();
    let hex = id.strip_prefix('m')?;
    (hex.len() == 8
        && hex
            .bytes()
            .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f')))
    .then_some(id)
}

/// The list the mutants that timed out are under, after the misses.
const TIMEOUTS: &str = "timeouts:";

/// What's said above [`TIMEOUTS`], for whoever reads the file.
const TIMEOUTS_SAID: &str =
    "# These timed out when the baseline was taken, which counts as caught: one missed now isn't new.";

/// The ids under `baseline:`, and those under `timeouts:`, in a baseline's text. An entry belongs
/// to the last list named above it at the start of a line: one with none above it is a miss.
fn lists_in(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut missed = BTreeSet::new();
    let mut timed_out = BTreeSet::new();
    let mut in_timeouts = false;
    for line in text.lines() {
        if let Some(id) = id_on(line) {
            if in_timeouts {
                timed_out.insert(id.to_string());
            } else {
                missed.insert(id.to_string());
            }
        } else if !line.starts_with([' ', '#']) && line.trim_end().ends_with(':') {
            in_timeouts = line.trim_end() == TIMEOUTS;
        }
    }
    (missed, timed_out)
}

/// The ids of a baseline's misses, in its text.
pub fn ids_in(text: &str) -> BTreeSet<String> {
    lists_in(text).0
}

/// The ids of the mutants that timed out when the baseline was taken, in its text.
pub fn timeouts_in(text: &str) -> BTreeSet<String> {
    lists_in(text).1
}

/// The ids of the misses in the project's baseline; none when it has none.
pub fn ids(dir: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(dir.join(FILE))
        .map(|text| ids_in(&text))
        .unwrap_or_default()
}

/// The ids of the mutants that timed out when the project's baseline was taken; none when it has
/// none, or was taken before they were written.
pub fn timeouts(dir: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(dir.join(FILE))
        .map(|text| timeouts_in(&text))
        .unwrap_or_default()
}

/// The baseline as it was at a commit, as git has it: what a gated task started from. None when
/// it had none.
pub fn ids_at(dir: &Path, commit: &str) -> BTreeSet<String> {
    crate::since::git(dir, &["show", &format!("{commit}:./{FILE}")])
        .map(|text| ids_in(&text))
        .unwrap_or_default()
}

/// The operators the baseline was taken under, `defaults` or `stronger,-stream`: none for a
/// baseline from before they were written, or none at all.
pub fn operators(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("operators: "))
        .map(|operators| operators.trim().to_string())
        .filter(|operators| !operators.is_empty())
}

/// Whether the project has a baseline file.
pub fn exists(dir: &Path) -> bool {
    dir.join(FILE).is_file()
}

/// Writes the misses and the mutants that timed out, taken under `operators`, replacing the file.
pub fn write(
    dir: &Path,
    operators: &str,
    entries: &[Entry],
    timeouts: &[Entry],
) -> Result<(), String> {
    let mut lines: Vec<String> = HEADER.iter().map(|line| line.to_string()).collect();
    lines.push(format!("operators: {operators}"));
    lines.push("baseline:".to_string());
    push_entries(&mut lines, entries);
    if !timeouts.is_empty() {
        lines.push(TIMEOUTS_SAID.to_string());
        lines.push(TIMEOUTS.to_string());
        push_entries(&mut lines, timeouts);
    }
    write_lines(&dir.join(FILE), &lines)
}

fn push_entries(lines: &mut Vec<String>, entries: &[Entry]) {
    for entry in entries {
        lines.push(format!("  - id: {}", entry.id));
        lines.push(format!("    at: {}", quoted(&entry.at)));
        lines.push(format!("    change: {}", quoted(&entry.change)));
    }
}

/// Drops the entries whose ids are in `caught`, each whole, and keeps the rest as they were: how
/// many it dropped.
pub fn prune(dir: &Path, caught: &BTreeSet<String>) -> Result<usize, String> {
    let file = dir.join(FILE);
    let text = std::fs::read_to_string(&file)
        .map_err(|error| format!("couldn't read {}: {error}", file.display()))?;
    let mut kept = Vec::new();
    let mut dropped = 0;
    let mut dropping = false;
    for line in text.lines() {
        if let Some(id) = id_on(line) {
            dropping = caught.contains(id);
            dropped += usize::from(dropping);
        } else if !line.starts_with("    ") {
            dropping = false;
        }
        if !dropping {
            kept.push(line.to_string());
        }
    }
    write_lines(&file, &kept)?;
    Ok(dropped)
}

/// In single quotes, as YAML has them: a quote inside is doubled.
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn write_lines(file: &Path, lines: &[String]) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(file, lines.join("\n") + "\n")
        .map_err(|error| format!("couldn't write {}: {error}", file.display()))
}

/// A mutant no test catches, missed or reached by none: what a baseline holds.
pub fn uncaught(result: &MutantResult) -> bool {
    matches!(result.status, Status::Survived | Status::NoCoverage)
}

/// A mutant whose tests didn't finish in time: caught, but kept in the baseline's `timeouts:`, as
/// a faster machine may finish it uncaught.
pub fn timed_out(result: &MutantResult) -> bool {
    result.status == Status::Timeout
}

/// The ids of a run's mutants no test catches.
pub fn uncaught_ids<X: Extension>(report: &Report<X>) -> BTreeSet<String> {
    report
        .results
        .iter()
        .filter(|result| uncaught(result))
        .map(|result| report.found.mutants[result.mutant].id.clone())
        .collect()
}

/// The baseline's mutants a run doesn't find uncaught: caught now, skipped, or gone with their
/// code.
pub fn caught_now<X: Extension>(
    report: &Report<X>,
    baseline: &BTreeSet<String>,
) -> BTreeSet<String> {
    baseline
        .difference(&uncaught_ids(report))
        .cloned()
        .collect()
}

/// `run --fail-on-new`: a run judged on the misses a committed baseline doesn't hold, not on its
/// score, for a package whose score can't reach the threshold yet. A mutant no test catches,
/// missed or reached by none, is what a baseline holds; one the baseline doesn't hold is new, and
/// the run passes while there are none. As the Java edition's `FailOnNew`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailOnNew {
    /// The ids of the misses in the package's baseline.
    pub baseline: BTreeSet<String>,
    /// The ids of the mutants that timed out when it was taken (decision 85): one no test catches
    /// now isn't new, and is said.
    pub timeouts: BTreeSet<String>,
    /// The threshold given with `--fail-on-new`, which the score must reach too (decision 72);
    /// none when none was given, and the score isn't judged.
    pub floor: Option<u32>,
}

impl FailOnNew {
    /// The ids of the mutants no test catches that the baseline doesn't hold, in the run's order.
    pub fn new_misses<X: Extension>(&self, report: &Report<X>) -> Vec<String> {
        report
            .results
            .iter()
            .filter(|result| uncaught(result))
            .map(|result| report.found.mutants[result.mutant].id.clone())
            .filter(|id| !self.baseline.contains(id) && !self.timeouts.contains(id))
            .collect()
    }

    /// The ids of the mutants no test catches that timed out when the baseline was taken, in the
    /// run's order: a faster machine finished them, so they aren't new, and don't fail the run.
    pub fn timeouts_missed<X: Extension>(&self, report: &Report<X>) -> Vec<String> {
        report
            .results
            .iter()
            .filter(|result| uncaught(result))
            .map(|result| report.found.mutants[result.mutant].id.clone())
            .filter(|id| self.timeouts.contains(id))
            .collect()
    }

    /// `; 2 timed out in the baseline and are missed now: m1, m2`, to end the verdict with; empty
    /// when none is.
    pub fn timeouts_said<X: Extension>(&self, report: &Report<X>) -> String {
        let missed = self.timeouts_missed(report);
        if missed.is_empty() {
            return String::new();
        }
        format!(
            "; {} timed out in the baseline and {} missed now: {}",
            missed.len(),
            if missed.len() == 1 { "is" } else { "are" },
            missed.join(", ")
        )
    }

    /// Every id the baseline holds, the misses and the mutants that timed out.
    pub fn known(&self) -> BTreeSet<String> {
        self.baseline.union(&self.timeouts).cloned().collect()
    }

    /// How many of the mutants no test catches the baseline holds: missed before, and still missed.
    pub fn in_baseline<X: Extension>(&self, report: &Report<X>) -> usize {
        report
            .results
            .iter()
            .filter(|result| uncaught(result))
            .filter(|result| {
                self.baseline
                    .contains(&report.found.mutants[result.mutant].id)
            })
            .count()
    }

    /// `PASS · no new misses, 12 in the baseline`, or `FAIL · 2 new misses, not in the baseline (12
    /// in it): m1, m2`: the verdict as a line that leads with it says it. Either ends with the
    /// mutants that timed out in the baseline and are missed now, when there are some.
    pub fn verdict<X: Extension>(&self, report: &Report<X>) -> String {
        let added = self.new_misses(report);
        let known = self.in_baseline(report);
        let timeouts = self.timeouts_said(report);
        if added.is_empty() && !self.below_floor(report) {
            return format!("PASS · no new misses, {known} in the baseline{timeouts}");
        }
        format!("FAIL · {}{timeouts}", self.failed(report, &added, known))
    }

    /// What didn't hold: `2 new misses, not in the baseline (12 in it): m1, m2`, then `score 72.5%
    /// below the threshold of 80` when a floor was given and missed, joined by `; `.
    pub fn failed<X: Extension>(
        &self,
        report: &Report<X>,
        added: &[String],
        known: usize,
    ) -> String {
        let mut failed = Vec::new();
        if !added.is_empty() {
            failed.push(format!(
                "{}: {}",
                self.new_misses_counted(added.len(), known),
                added.join(", ")
            ));
        }
        if self.below_floor(report) {
            failed.push(format!(
                "score {} below the threshold of {}",
                report
                    .score()
                    .map_or("none".to_string(), |score| format!("{score:.1}%")),
                self.floor.map_or(String::new(), |floor| floor.to_string())
            ));
        }
        failed.join("; ")
    }

    /// Whether a floor was given and the score didn't reach it.
    pub fn below_floor<X: Extension>(&self, report: &Report<X>) -> bool {
        self.floor
            .is_some_and(|floor| report.score().is_some_and(|score| score < f64::from(floor)))
    }

    /// `2 new misses, not in the baseline (12 in it)`.
    pub fn new_misses_counted(&self, added: usize, known: usize) -> String {
        format!(
            "{added} new {}, not in the baseline ({known} in it)",
            if added == 1 { "miss" } else { "misses" }
        )
    }

    /// No mutant no test catches is new, and the score reaches the floor when one was given.
    pub fn passes<X: Extension>(&self, report: &Report<X>) -> bool {
        self.new_misses(report).is_empty() && !self.below_floor(report)
    }
}

/// An entry for each mutant no test catches, in the file's order: by function, then id.
pub fn entries<E: crate::report::Reporting>(report: &crate::run::Report<E>) -> Vec<Entry> {
    entries_of(report, uncaught)
}

/// An entry for each mutant that timed out, in the file's order, for its `timeouts:`.
pub fn timeout_entries<E: crate::report::Reporting>(report: &crate::run::Report<E>) -> Vec<Entry> {
    entries_of(report, timed_out)
}

fn entries_of<E: crate::report::Reporting>(
    report: &crate::run::Report<E>,
    holds: fn(&MutantResult) -> bool,
) -> Vec<Entry> {
    let mut entries: Vec<(String, Entry)> = report
        .results
        .iter()
        .filter(|result| holds(result))
        .map(|result| {
            let mutant = &report.found.mutants[result.mutant];
            let function = &report.found.functions[mutant.function];
            let entry = Entry {
                id: mutant.id.clone(),
                at: format!("{}, line {}", function.path, mutant.line),
                change: crate::words::advise::<E::Idioms>(
                    mutant,
                    &function.name,
                    &Default::default(),
                    &[],
                )
                .change,
            };
            (function.path.clone(), entry)
        })
        .collect();
    entries.sort_by(|(a, first), (b, second)| (a, &first.id).cmp(&(b, &second.id)));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(label: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("mutastic-baseline-{label}-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        folder
    }

    #[test]
    fn entries_are_written_as_the_java_edition_writes_them_and_pruned_whole() {
        let dir = folder("write");
        let entry = |id: &str, at: &str| Entry {
            id: id.into(),
            at: at.into(),
            change: "`>=` becomes `>`".into(),
        };
        write(
            &dir,
            "stronger",
            &[
                entry("mb2f8ae57", "pricing::Pricing::discount, line 26"),
                entry("m7d92063c", "pricing::Pricing::shipping, line 34"),
            ],
            &[],
        )
        .unwrap();
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(
            text,
            "# The mutants this project missed when its baseline was taken, written by `mutastic baseline`.\n\
             # Commit it. A miss that isn't here is new: the gate holds only new misses. As tests\n\
             # catch these, `mutastic baseline --prune` drops them; it never takes in new misses.\n\
             operators: stronger\n\
             baseline:\n  \
             - id: mb2f8ae57\n    at: 'pricing::Pricing::discount, line 26'\n    change: '`>=` becomes `>`'\n  \
             - id: m7d92063c\n    at: 'pricing::Pricing::shipping, line 34'\n    change: '`>=` becomes `>`'\n"
        );
        assert_eq!(
            ids(&dir),
            BTreeSet::from(["mb2f8ae57".to_string(), "m7d92063c".to_string()])
        );
        assert_eq!(operators(&dir).as_deref(), Some("stronger"));
        let dropped = prune(&dir, &BTreeSet::from(["mb2f8ae57".to_string()])).unwrap();
        assert_eq!(dropped, 1);
        let pruned = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(
            pruned.ends_with("operators: stronger\nbaseline:\n  - id: m7d92063c\n    at: 'pricing::Pricing::shipping, line 34'\n    change: '`>=` becomes `>`'\n"),
            "{pruned}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn timeouts_are_written_after_the_misses_and_kept_apart_from_them() {
        let dir = folder("timeouts");
        let entry = |id: &str| Entry {
            id: id.into(),
            at: "pricing::Pricing::discount, line 26".into(),
            change: "`>=` becomes `>`".into(),
        };
        write(
            &dir,
            "defaults",
            &[entry("mb2f8ae57")],
            &[entry("m7d92063c")],
        )
        .unwrap();
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(
            text.ends_with(
                "baseline:\n  - id: mb2f8ae57\n    at: 'pricing::Pricing::discount, line 26'\n    change: '`>=` becomes `>`'\n\
                 # These timed out when the baseline was taken, which counts as caught: one missed now isn't new.\n\
                 timeouts:\n  - id: m7d92063c\n    at: 'pricing::Pricing::discount, line 26'\n    change: '`>=` becomes `>`'\n"
            ),
            "{text}"
        );
        assert_eq!(ids(&dir), BTreeSet::from(["mb2f8ae57".to_string()]));
        assert_eq!(timeouts(&dir), BTreeSet::from(["m7d92063c".to_string()]));
        // Pruning drops a miss the tests catch now, and leaves the timeouts as they are.
        assert_eq!(
            prune(&dir, &BTreeSet::from(["mb2f8ae57".to_string()])).unwrap(),
            1
        );
        assert!(ids(&dir).is_empty());
        assert_eq!(timeouts(&dir), BTreeSet::from(["m7d92063c".to_string()]));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_baseline_with_no_timeouts_has_no_list_and_reads_as_before() {
        let dir = folder("no-timeouts");
        write(&dir, "defaults", &[], &[]).unwrap();
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(text.ends_with("operators: defaults\nbaseline:\n"), "{text}");
        assert!(timeouts(&dir).is_empty());
        let older = "operators: defaults\nbaseline:\n  - id: mb2f8ae57\n    at: 'a, line 1'\n";
        assert_eq!(ids_in(older), BTreeSet::from(["mb2f8ae57".to_string()]));
        assert!(timeouts_in(older).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_an_id_line_names_an_id() {
        assert_eq!(
            ids_in("baseline:\n  - id: mb2f8ae57\n    at: '- id: m00000000'\n  - id: nothex\n"),
            BTreeSet::from(["mb2f8ae57".to_string()])
        );
        assert!(ids(&folder("none")).is_empty());
    }

    #[test]
    fn the_verdict_names_the_new_misses() {
        let judged = FailOnNew::default();
        assert_eq!(
            judged.new_misses_counted(1, 0),
            "1 new miss, not in the baseline (0 in it)"
        );
        assert_eq!(
            judged.new_misses_counted(2, 12),
            "2 new misses, not in the baseline (12 in it)"
        );
    }
}
