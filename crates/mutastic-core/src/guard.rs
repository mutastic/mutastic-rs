//! The false-catch guard, as the Java edition's `FalseCatchGuard`. After every mutant has its
//! result, each test that caught one runs again, once, on the code as it is: on its own, in a
//! process of its own, after the mutants, so what their runs left outside the process (a file) is
//! still there. A test that fails there didn't need a mutant to fail, so its catches weren't the
//! mutants' doing.
//!
//! Its catches don't count: it's left out, as a flaky test is, and each mutant it reached runs
//! again without it, where the other covering tests decide, so no result rests on it. A test those
//! runs newly find catching is checked the same way. A mutant's tests stop at the first failure, so
//! a catch rests on that test alone, and only the tests that caught are checked: a healthy run
//! costs one run of each.
//!
//! The coverage pass already runs every test on its own before any mutant, so what's found here is
//! what the mutants' runs left behind, or what a test needs that only another test in its process
//! sets up and the coverage pass happened to give it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::run::MutantResult;
use crate::status::{Status, ONLY_FAILING};

/// What progress calls checking each catching test, as it goes.
pub const CATCHERS: &str = "running each catching test on the unmutated code";

/// What progress calls running again what a test that fails on its own reached: a step of its own,
/// counted, as it can take hours where checking the tests took minutes.
pub const AGAIN: &str = "running again what each test that fails on its own reached";

/// A step after the mutants, counted for progress as each of its `total` is done, from any thread:
/// `0/total` when it starts, and `total/total` with the last.
pub struct Tally<F: Fn(&'static str, usize, usize)> {
    doing: &'static str,
    total: usize,
    done: AtomicUsize,
    report: F,
}

impl<F: Fn(&'static str, usize, usize)> Tally<F> {
    pub fn start(doing: &'static str, total: usize, report: F) -> Self {
        report(doing, 0, total);
        Tally {
            doing,
            total,
            done: AtomicUsize::new(0),
            report,
        }
    }

    /// One more is done.
    pub fn one_done(&self) {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        (self.report)(self.doing, done, self.total);
    }
}

/// What checking the catches found.
#[derive(Debug, Default)]
pub struct Guarded {
    /// Each mutant that ran again, by its index in `results`: its first result, which its
    /// `mutant-finished` gives, before the `mutant-revised` with the one that replaced it.
    pub first: BTreeMap<usize, MutantResult>,
    /// The tests that caught a mutant and then failed on their own with no mutant in, in the order
    /// found.
    pub failing_alone: Vec<String>,
    /// The tests left out, and so not run again by any mutant: those failing alone.
    pub left_out: BTreeSet<String>,
    /// The mutants each of `failing_alone` reached that ran again without it, by their index in
    /// `results`.
    pub rerun: BTreeMap<String, BTreeSet<usize>>,
}

/// How the guard reaches the tests: the engine's runs, behind a seam the tests can stand in for.
pub trait Runs {
    /// How long `test` took in the coverage pass: the fastest are checked first, as a mutant's
    /// tests run.
    fn time_of(&self, test: &str) -> Duration;
    /// Whether `test` fails on its own on the code as it is. Running out of time isn't evidence
    /// that it does, as load can do that, and nor is a process that couldn't start.
    fn fails_alone(&self, test: &str) -> bool;
    /// Where a step after the mutants is, for progress: `doing`, `done` of `total`.
    fn checking(&self, _doing: &'static str, _done: usize, _total: usize) {}
    /// Of `tests`, those that fail on their own, as [`Runs::fails_alone`] says of each: one after
    /// another unless the runs can go side by side. Progress counts them as [`CATCHERS`].
    fn failing_alone(&self, tests: &[String]) -> BTreeSet<String> {
        let tally = Tally::start(CATCHERS, tests.len(), |doing, done, total| {
            self.checking(doing, done, total)
        });
        tests
            .iter()
            .filter(|test| {
                let fails = self.fails_alone(test);
                tally.one_done();
                fails
            })
            .cloned()
            .collect()
    }
    /// The mutants at `indexes` of `results` run again with the tests in `left_out` left out of
    /// coverage, so none of them runs again: their new results, in the same order. Progress counts
    /// them as `doing`.
    fn run_again(
        &self,
        results: &[MutantResult],
        indexes: &[usize],
        left_out: &BTreeSet<String>,
        doing: &'static str,
    ) -> Vec<MutantResult>;
}

/// Checks every catch in `results`, replacing in place each result a test that fails on its own
/// reached.
pub fn check(results: &mut [MutantResult], runs: &impl Runs) -> Guarded {
    let mut guarded = Guarded::default();
    let mut checked = BTreeSet::new();
    loop {
        let to_check = unchecked(results, &checked, runs);
        if to_check.is_empty() {
            break;
        }
        checked.extend(to_check.iter().cloned());
        let failing = runs.failing_alone(&to_check);
        if failing.is_empty() {
            break;
        }
        guarded.failing_alone.extend(failing.iter().cloned());
        guarded.left_out.extend(failing.iter().cloned());
        let rerun = run_again_without(
            results,
            &failing,
            &guarded.left_out,
            (runs, AGAIN),
            &mut guarded.first,
            &|revised, test| revised.false_catch_by = Some(test.to_string()),
        );
        for (test, indexes) in rerun {
            guarded.rerun.entry(test).or_default().extend(indexes);
        }
    }
    guarded
}

/// Gives [`ONLY_FAILING`] as the reason of each mutant in `results` that ran again and is now not
/// covered, when every test that reached it before was one that fails on its own, and names those
/// tests, sorted, as `covered_only_by`: tests did reach it, but none could catch it (decision 80).
/// Run once every test is left out that will be, as a later run again gives a result with
/// neither.
pub fn covered_only_by_failing(results: &mut [MutantResult], guarded: &Guarded) {
    for (&index, first) in &guarded.first {
        let reached_only_by_failing = !first.covered_by.is_empty()
            && first
                .covered_by
                .iter()
                .all(|test| guarded.failing_alone.contains(test));
        let result = &mut results[index];
        if result.status == Status::NoCoverage && reached_only_by_failing {
            result.reason = Some(ONLY_FAILING.to_string());
            let mut tests = first.covered_by.clone();
            tests.sort();
            result.covered_only_by = tests;
        }
    }
}

/// The tests that caught a mutant and haven't been checked, fastest first, then by name. A crash's
/// catch names no test, so there's none to check.
fn unchecked(
    results: &[MutantResult],
    checked: &BTreeSet<String>,
    runs: &impl Runs,
) -> Vec<String> {
    let catchers: BTreeSet<&String> = results
        .iter()
        .filter(|result| result.status == Status::Killed)
        .filter_map(|result| result.killed_by.as_ref())
        .filter(|test| !checked.contains(*test))
        .collect();
    let mut ordered: Vec<(Duration, String)> = catchers
        .into_iter()
        .map(|test| (runs.time_of(test), test.clone()))
        .collect();
    ordered.sort();
    ordered.into_iter().map(|(_, test)| test).collect()
}

/// Each mutant one of `failing` reached, run again without the tests `left_out`, in place in
/// `results`; its first result kept in `first`. A result one of `failing` had caught is `marked`
/// with that test. The mutants run again, by their index in `results`, under each of `failing`
/// that reached them. Progress counts them as `doing`.
pub(crate) fn run_again_without(
    results: &mut [MutantResult],
    failing: &BTreeSet<String>,
    left_out: &BTreeSet<String>,
    (runs, doing): (&impl Runs, &'static str),
    first: &mut BTreeMap<usize, MutantResult>,
    marked: &dyn Fn(&mut MutantResult, &str),
) -> BTreeMap<String, BTreeSet<usize>> {
    let reached: Vec<usize> = (0..results.len())
        .filter(|&index| reached_by(&results[index], failing))
        .collect();
    let mut rerun: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for &index in &reached {
        for test in results[index]
            .covered_by
            .iter()
            .filter(|t| failing.contains(*t))
        {
            rerun.entry(test.clone()).or_default().insert(index);
        }
    }
    let again = runs.run_again(results, &reached, left_out, doing);
    for (index, mut revised) in reached.into_iter().zip(again) {
        let before = &results[index];
        revised.false_catch_by = before.false_catch_by.clone();
        revised.flaky_catch_by = before.flaky_catch_by.clone();
        // A catch that didn't repeat failed against the mutant once all the same, as the Java
        // edition marks it.
        let unconfirmed = before
            .unconfirmed
            .clone()
            .filter(|test| failing.contains(test));
        if let Some(test) = caught_by_one_of(before, failing).or(unconfirmed) {
            marked(&mut revised, &test);
        }
        first.entry(index).or_insert_with(|| before.clone());
        results[index] = revised;
    }
    rerun
}

/// Whether one of `failing` reached the mutant, so its result may rest on it: a miss as much as a
/// catch, as a mutant that only passes because of what a test leaves behind isn't missed either.
fn reached_by(result: &MutantResult, failing: &BTreeSet<String>) -> bool {
    result.status != Status::Ignored && result.covered_by.iter().any(|t| failing.contains(t))
}

/// The test that caught the mutant, if it's one of `failing`.
fn caught_by_one_of(result: &MutantResult, failing: &BTreeSet<String>) -> Option<String> {
    result
        .killed_by
        .clone()
        .filter(|test| result.status == Status::Killed && failing.contains(test))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Runs that stand in for the engine's: `fail_alone` fail on their own, and a mutant run again
    /// is caught by the first of its covering tests left in that `catches` names, else missed.
    struct Fake {
        fail_alone: BTreeSet<&'static str>,
        catches: BTreeSet<&'static str>,
        checked: RefCell<Vec<String>>,
        /// What progress was told, `doing done/total`, and each run again, `doing: mutants`.
        steps: RefCell<Vec<String>>,
    }

    impl Runs for Fake {
        fn time_of(&self, test: &str) -> Duration {
            Duration::from_millis(test.len() as u64)
        }

        fn fails_alone(&self, test: &str) -> bool {
            self.checked.borrow_mut().push(test.to_string());
            self.fail_alone.contains(test)
        }

        fn checking(&self, doing: &'static str, done: usize, total: usize) {
            self.steps
                .borrow_mut()
                .push(format!("{doing} {done}/{total}"));
        }

        fn run_again(
            &self,
            results: &[MutantResult],
            indexes: &[usize],
            left_out: &BTreeSet<String>,
            doing: &'static str,
        ) -> Vec<MutantResult> {
            self.steps
                .borrow_mut()
                .push(format!("{doing}: {}", indexes.len()));
            indexes
                .iter()
                .map(|&index| {
                    let covering: Vec<String> = results[index]
                        .covered_by
                        .iter()
                        .filter(|test| !left_out.contains(*test))
                        .cloned()
                        .collect();
                    let catcher = covering
                        .iter()
                        .find(|test| self.catches.contains(test.as_str()))
                        .cloned();
                    let status = match (&catcher, covering.is_empty()) {
                        (Some(_), _) => Status::Killed,
                        (None, true) => Status::NoCoverage,
                        (None, false) => Status::Survived,
                    };
                    MutantResult {
                        status,
                        covered_by: covering,
                        killed_by: catcher,
                        ..results[index].clone()
                    }
                })
                .collect()
        }
    }

    fn result(
        mutant: usize,
        status: Status,
        covered_by: &[&str],
        by: Option<&str>,
    ) -> MutantResult {
        MutantResult {
            mutant,
            status,
            reason: None,
            covered_by: covered_by.iter().map(|t| t.to_string()).collect(),
            killed_by: by.map(str::to_string),
            killed_with: by.map(|_| "panic".to_string()),
            killed_input: None,
            killed_by_all: Vec::new(),
            unconfirmed: None,
            failure_origin: by.map(|_| "assertion".to_string()),
            false_catch_by: None,
            flaky_catch_by: None,
            tests_run: 1,
            limit: None,
            took: Duration::ZERO,
            inputs: BTreeMap::new(),
            suggestion: None,
            by_assertion: false,
            covered_only_by: Vec::new(),
        }
    }

    fn fake(fail_alone: &[&'static str], catches: &[&'static str]) -> Fake {
        Fake {
            fail_alone: fail_alone.iter().copied().collect(),
            catches: catches.iter().copied().collect(),
            checked: RefCell::new(Vec::new()),
            steps: RefCell::new(Vec::new()),
        }
    }

    /// Progress counts the catching tests as they're checked, from none to all, and what runs again
    /// is a step of its own, which the engine counts as each mutant runs.
    #[test]
    fn progress_counts_the_catchers_and_names_what_runs_again() {
        let mut results = vec![
            result(0, Status::Killed, &["broken"], Some("broken")),
            result(1, Status::Survived, &["broken"], None),
        ];
        let runs = fake(&["broken"], &[]);
        check(&mut results, &runs);
        assert_eq!(
            *runs.steps.borrow(),
            [
                format!("{CATCHERS} 0/1"),
                format!("{CATCHERS} 1/1"),
                format!("{AGAIN}: 2"),
            ]
        );
    }

    /// From any thread, each one done moves the count on, and the last ends it on its total.
    #[test]
    fn a_tally_starts_at_none_and_ends_on_its_total() {
        let told = std::sync::Mutex::new(Vec::new());
        let tally = Tally::start(AGAIN, 3, |_, done, total| {
            told.lock().unwrap().push((done, total))
        });
        std::thread::scope(|threads| {
            for _ in 0..3 {
                threads.spawn(|| tally.one_done());
            }
        });
        let mut told = told.into_inner().unwrap();
        assert_eq!(told.remove(0), (0, 3));
        told.sort();
        assert_eq!(told, [(1, 3), (2, 3), (3, 3)]);
    }

    /// When every catch holds, each catching test runs once, fastest first, and nothing changes.
    #[test]
    fn a_healthy_run_checks_each_catcher_once_and_changes_nothing() {
        let mut results = vec![
            result(0, Status::Killed, &["slower", "b"], Some("slower")),
            result(1, Status::Killed, &["b"], Some("b")),
            result(2, Status::Killed, &["b"], Some("b")),
            result(3, Status::Survived, &["c"], None),
        ];
        let runs = fake(&[], &[]);
        let guarded = check(&mut results, &runs);
        assert_eq!(*runs.checked.borrow(), ["b", "slower"]);
        assert!(guarded.failing_alone.is_empty());
        assert!(guarded.first.is_empty());
        assert_eq!(results[0].killed_by.as_deref(), Some("slower"));
    }

    /// A test that fails alone has its catches taken back: each mutant it reached runs again
    /// without it, whether it caught it or not, and names it only where it was the catch.
    #[test]
    fn a_test_that_fails_alone_has_what_it_reached_run_again_without_it() {
        let mut results = vec![
            // Caught only by the broken test; the other covering test misses it.
            result(0, Status::Killed, &["broken", "weak"], Some("broken")),
            // Only the broken test reaches it.
            result(1, Status::Killed, &["broken"], Some("broken")),
            // Missed, and the broken test reached it: its miss may rest on it too.
            result(2, Status::Survived, &["broken", "weak"], None),
            // Caught by a sound test: nothing to revise.
            result(3, Status::Killed, &["sound"], Some("sound")),
            // Skipped: never revised.
            result(4, Status::Ignored, &["broken"], None),
        ];
        let runs = fake(&["broken"], &["sound"]);
        let guarded = check(&mut results, &runs);
        assert_eq!(guarded.failing_alone, ["broken"]);
        assert_eq!(guarded.first.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(guarded.first[&0].status, Status::Killed);
        assert_eq!(results[0].status, Status::Survived);
        assert_eq!(results[0].covered_by, ["weak"]);
        assert_eq!(results[0].false_catch_by.as_deref(), Some("broken"));
        assert_eq!(results[1].status, Status::NoCoverage);
        assert_eq!(results[1].false_catch_by.as_deref(), Some("broken"));
        assert_eq!(results[2].status, Status::Survived);
        assert_eq!(results[2].false_catch_by, None);
        assert_eq!(results[3].killed_by.as_deref(), Some("sound"));
        assert_eq!(results[4].status, Status::Ignored);
    }

    /// A test the runs again newly find catching is checked too, and a mutant whose catch was
    /// false twice names the test whose catch it was last.
    #[test]
    fn a_new_catcher_is_checked_in_turn() {
        let mut results = vec![result(0, Status::Killed, &["aa", "bbb"], Some("aa"))];
        let runs = fake(&["aa", "bbb"], &["bbb"]);
        let guarded = check(&mut results, &runs);
        assert_eq!(guarded.failing_alone, ["aa", "bbb"]);
        assert_eq!(*runs.checked.borrow(), ["aa", "bbb"]);
        assert_eq!(results[0].status, Status::NoCoverage);
        assert_eq!(results[0].false_catch_by.as_deref(), Some("bbb"));
        assert_eq!(guarded.first[&0].killed_by.as_deref(), Some("aa"));
    }

    /// A mutant that ran again and is now not covered has its own reason when every test that
    /// reached it fails on its own; one some other test reached, or that's covered still, hasn't.
    #[test]
    fn a_mutant_reached_only_by_failing_tests_says_so() {
        let mut results = vec![
            // Reached only by tests that fail on their own.
            result(0, Status::Killed, &["bbb", "aa"], Some("aa")),
            // Reached by one, missed, and so not covered once it's left out.
            result(1, Status::Survived, &["aa"], None),
            // Reached by a sound test too, which misses it.
            result(2, Status::Killed, &["aa", "weak"], Some("aa")),
            // No test reached it from the start: nothing ran again.
            result(3, Status::NoCoverage, &[], None),
        ];
        let runs = fake(&["aa", "bbb"], &["bbb"]);
        let guarded = check(&mut results, &runs);
        covered_only_by_failing(&mut results, &guarded);
        let reasons: Vec<Option<&str>> = results.iter().map(|r| r.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [Some(ONLY_FAILING), Some(ONLY_FAILING), None, None]
        );
        assert_eq!(results[2].status, Status::Survived);
        assert_eq!(results[0].covered_only_by, ["aa", "bbb"]);
        assert_eq!(results[1].covered_only_by, ["aa"]);
        assert!(results[2].covered_only_by.is_empty());
        // A result that ran again for another reason, and isn't marked, stays as it is.
        let mut marked = results.clone();
        marked[1].status = Status::Killed;
        marked[1].reason = None;
        covered_only_by_failing(&mut marked, &guarded);
        assert_eq!(marked[1].reason, None);
        // Not covered after running again, but a test that doesn't fail on its own reached it
        // first, as a likely flaky one left out; or none reached it at all.
        let mut others = vec![
            result(0, Status::NoCoverage, &[], None),
            result(1, Status::NoCoverage, &[], None),
        ];
        let first = Guarded {
            first: BTreeMap::from([
                (0, result(0, Status::Killed, &["aa", "flaky"], Some("aa"))),
                (1, result(1, Status::Survived, &[], None)),
            ]),
            failing_alone: vec!["aa".to_string()],
            ..Guarded::default()
        };
        covered_only_by_failing(&mut others, &first);
        assert_eq!(others[0].reason, None);
        assert_eq!(others[1].reason, None);
    }
}
