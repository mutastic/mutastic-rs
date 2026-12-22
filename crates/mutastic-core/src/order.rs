//! Tests that depend on their order (decision 40). Tests that run side by side, or in an order that
//! changes from run to run, can fail after another leaves a static or a global set, whatever the
//! mutant does, while the run of the same tests without the mutant passes in its own order: the
//! check of decision 39 doesn't see it, and the failure reads as a catch.
//!
//! So once the coverage pass is done, each artifact's tests run together once, one at a time in
//! declaration order (`Running::ONE_AT_A_TIME`), with no mutant in. The tests that fail there are
//! the run's suspects. A mutant's run that a suspect fails runs that test again alone with the
//! mutant in, and when it passes alone, its failure is dropped: it was its order's, not the
//! mutant's. The mutant is judged on the others. Only that failure: the test isn't named likely
//! flaky, and its other catches stand. A run with no suspects runs nothing more.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::engine::Reach;
use crate::limits::Limits;
use crate::parts::{Outcome, Switches, Test, TestRunner};

/// The tests of `tests` that fail when each artifact's run them together, one at a time, with no
/// mutant in, by name: none when they all pass, or an artifact has fewer than two. The artifacts
/// run one after another, as a test of one can share a file with a test of another; `ran` hears
/// how many of them have, of how many, before the first and after each. `one_at_a_time` is the
/// edition's word for running them so ([`crate::engine::Running::ONE_AT_A_TIME`]).
pub fn suspects<E: TestRunner>(
    (edition, one_at_a_time): (&E, &str),
    artifacts: &[E::Artifact],
    cwd: &Path,
    (tests, reach): (&[Test], &[Reach]),
    limits: &Limits,
    ran: &dyn Fn(usize, usize),
) -> BTreeSet<String> {
    let checked = in_order(artifacts.len(), tests);
    let mut failing = BTreeSet::new();
    for (done, of_it) in checked.iter().enumerate() {
        ran(done, checked.len());
        let artifact = &artifacts[tests[of_it[0]].artifact];
        let mut names: Vec<&str> = of_it.iter().map(|&t| tests[t].name.as_str()).collect();
        names.push(one_at_a_time);
        let timeout: Duration = limits.group(of_it.iter().map(|&t| reach[t].own()), true);
        let outcome = edition.run(artifact, cwd, &names, Switches::Off, timeout);
        if !outcome.passed && !outcome.timed_out {
            failing.extend(outcome.failures);
        }
    }
    if !checked.is_empty() {
        ran(checked.len(), checked.len());
    }
    failing
}

/// Each artifact's tests, by index into `tests`, for the artifacts the check runs: those with two
/// or more, in the artifacts' order.
fn in_order(artifacts: usize, tests: &[Test]) -> Vec<Vec<usize>> {
    (0..artifacts)
        .map(|index| {
            (0..tests.len())
                .filter(|&t| tests[t].artifact == index)
                .collect::<Vec<usize>>()
        })
        .filter(|of_it| of_it.len() >= 2)
        .collect()
}

/// Whether each suspect failed run alone with a mutant in, by test and mutant: each is run once.
#[derive(Default)]
pub struct Alone(Mutex<BTreeMap<(String, u32), bool>>);

impl Alone {
    /// Whether `test` fails alone with the mutant `live` in, by `run` the first time it's asked.
    pub fn fails(&self, test: &str, live: u32, run: impl FnOnce() -> bool) -> bool {
        let key = (test.to_owned(), live);
        if let Some(&failed) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return failed;
        }
        let failed = run();
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, failed);
        failed
    }
}

/// `failing`, the tests a run found depend on their order, as the run says so, by the names it
/// shows.
pub fn note(failing: &[String]) -> String {
    let named = match failing {
        [one] => one.clone(),
        [one, rest @ ..] => format!("{one} and {} more", rest.len()),
        [] => String::new(),
    };
    format!(
        "tests depend on order: {} {} when run one at a time in declaration order ({named}), so a catch by one of them counts only if it fails alone with the mutant too",
        failing.len(),
        if failing.len() == 1 { "fails" } else { "fail" }
    )
}

/// Takes out of `ran`'s failures each of `suspects` that doesn't fail alone with the mutant in, by
/// `fails_alone`; with none left, the run passed, unless it crashed.
pub fn without_order(
    ran: &mut Outcome,
    suspects: &BTreeSet<String>,
    fails_alone: &dyn Fn(&str) -> bool,
) {
    if ran.passed || suspects.is_empty() {
        return;
    }
    let before = ran.failures.len();
    ran.failures
        .retain(|test| !suspects.contains(test) || fails_alone(test));
    let crashed = ran.failure.as_deref() == Some("crash");
    if ran.failures.len() < before && ran.failures.is_empty() && !crashed && !ran.timed_out {
        ran.passed = true;
        ran.failure = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    use crate::failure::Failure;

    /// Test binaries by name, each run recorded with its tests: `orders` fails its second test
    /// when they run together, `hangs` times out failing, and any other passes.
    #[derive(Default)]
    struct Binaries {
        runs: Mutex<Vec<(&'static str, Vec<String>)>>,
    }

    impl TestRunner for Binaries {
        type Artifact = &'static str;

        fn list(&self, _: &[&'static str], _: &Path) -> Result<Vec<Test>, Failure> {
            Ok(Vec::new())
        }

        fn run(
            &self,
            artifact: &&'static str,
            _cwd: &Path,
            tests: &[&str],
            switches: Switches,
            _timeout: Duration,
        ) -> Outcome {
            assert_eq!(switches, Switches::Off);
            let named: Vec<String> = tests.iter().map(|&test| test.to_owned()).collect();
            self.runs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((artifact, named));
            match *artifact {
                "orders" => Outcome {
                    passed: false,
                    failures: vec!["orders::second".to_owned()],
                    ..Outcome::default()
                },
                // A run that passed names no failure as one, whatever its output listed.
                "excused" => Outcome {
                    passed: true,
                    failures: vec!["excused::second".to_owned()],
                    ..Outcome::default()
                },
                "hangs" => Outcome {
                    passed: false,
                    timed_out: true,
                    failures: vec!["hangs::second".to_owned()],
                    ..Outcome::default()
                },
                _ => Outcome::passed(),
            }
        }
    }

    const NAMES: [&str; 3] = ["first", "second", "third"];

    fn tests_of(artifacts: &[(&str, usize)]) -> Vec<Test> {
        artifacts
            .iter()
            .enumerate()
            .flat_map(|(artifact, (name, count))| {
                NAMES[..*count].iter().map(move |test| Test {
                    artifact,
                    name: format!("{name}::{test}"),
                    display: format!("{name}::{test}"),
                    display_name: None,
                })
            })
            .collect()
    }

    /// Each binary with two tests or more runs them together, one at a time, in turn, and says
    /// how many have run before the first and after each; one with a single test isn't run. A
    /// test that fails there is a suspect, unless the run timed out.
    #[test]
    fn each_binary_runs_its_tests_in_order_and_says_so() {
        let artifacts = ["orders", "single", "passes", "excused", "hangs"];
        let tests = tests_of(&[
            ("orders", 2),
            ("single", 1),
            ("passes", 3),
            ("excused", 2),
            ("hangs", 2),
        ]);
        let reach = vec![Reach::default(); tests.len()];
        let limits = Limits::new(1, 1, None, Duration::from_secs(1));
        let binaries = Binaries::default();
        let heard = Mutex::new(Vec::new());
        let ran = |done, total| heard.lock().unwrap().push((done, total));
        let suspects = suspects(
            (&binaries, "--alone"),
            &artifacts,
            Path::new("."),
            (&tests, &reach),
            &limits,
            &ran,
        );
        assert_eq!(suspects, BTreeSet::from(["orders::second".to_owned()]));
        assert_eq!(
            heard.into_inner().unwrap(),
            [(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)]
        );
        let runs = binaries.runs.into_inner().unwrap();
        let run: Vec<&str> = runs.iter().map(|(artifact, _)| *artifact).collect();
        assert_eq!(run, ["orders", "passes", "excused", "hangs"]);
        assert_eq!(
            runs[1].1,
            [
                "passes::first",
                "passes::second",
                "passes::third",
                "--alone"
            ]
        );
    }

    /// With no binary of two tests, nothing runs and nothing is said.
    #[test]
    fn a_check_with_nothing_to_run_says_nothing() {
        let tests = tests_of(&[("single", 1)]);
        let binaries = Binaries::default();
        let heard = Mutex::new(Vec::new());
        let ran = |done, total| heard.lock().unwrap().push((done, total));
        let suspects = suspects(
            (&binaries, "--alone"),
            &["single"],
            Path::new("."),
            (&tests, &[Reach::default()]),
            &Limits::new(1, 1, None, Duration::from_secs(1)),
            &ran,
        );
        assert!(suspects.is_empty());
        assert!(heard.into_inner().unwrap().is_empty());
        assert!(binaries.runs.into_inner().unwrap().is_empty());
    }

    fn failed(tests: &[&str]) -> Outcome {
        Outcome {
            passed: false,
            failures: tests.iter().map(|&test| test.to_owned()).collect(),
            failure: Some("panic".to_owned()),
            ..Outcome::default()
        }
    }

    /// A suspect that passes alone is no longer among the failures; one that fails alone, and any
    /// test that isn't a suspect, still are. With none left, the run passed.
    #[test]
    fn a_suspect_that_passes_alone_is_dropped_and_no_other() {
        let suspects = BTreeSet::from(["order".to_owned(), "real".to_owned()]);
        let fails_alone = |test: &str| test == "real";

        let mut ran = failed(&["order", "real", "other"]);
        without_order(&mut ran, &suspects, &fails_alone);
        assert_eq!(ran.failures, ["real", "other"]);
        assert!(!ran.passed);

        let mut ran = failed(&["order"]);
        without_order(&mut ran, &suspects, &fails_alone);
        assert!(ran.failures.is_empty());
        assert!(ran.passed);
        assert_eq!(ran.failure, None);
    }

    /// A crash isn't a failure an order explains: the run stays failed.
    #[test]
    fn a_crashed_run_stays_failed() {
        let suspects = BTreeSet::from(["order".to_owned()]);
        let mut ran = failed(&["order"]);
        ran.failure = Some("crash".to_owned());
        without_order(&mut ran, &suspects, &|_| false);
        assert!(!ran.passed);
    }

    #[test]
    fn the_note_counts_the_tests_and_names_the_first() {
        let tests =
            |names: &[&str]| -> Vec<String> { names.iter().map(|&name| name.to_owned()).collect() };
        assert_eq!(
            note(&tests(&["a::b"])),
            "tests depend on order: 1 fails when run one at a time in declaration order (a::b), so a catch by one of them counts only if it fails alone with the mutant too"
        );
        assert_eq!(
            note(&tests(&["a::b", "a::c", "d::e"])),
            "tests depend on order: 3 fail when run one at a time in declaration order (a::b and 2 more), so a catch by one of them counts only if it fails alone with the mutant too"
        );
    }
}
