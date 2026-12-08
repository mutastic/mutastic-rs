//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A selection whose test fails with no mutant in every time is run once: its first run says.
#[test]
fn a_test_that_fails_there_every_time_is_found_in_one_run() {
    let clean = Clean::default();
    let script = RefCell::new(vec![outcome(&["b"])]);
    let runs = Cell::new(0);
    let failing = clean.failing(
        selection(),
        usize::MAX,
        &["b"],
        CLEAN_RUNS,
        scripted(&script, &runs),
    );
    assert_eq!(failing, Some(BTreeSet::from(["b".to_string()])));
    assert_eq!(runs.get(), 1);
}

/// One that fails there only sometimes, as tests run side by side in a different order each
/// time do, is run again until it fails, up to [`CLEAN_RUNS`] times: one passing run isn't
/// enough to say it passes there.
#[test]
fn a_test_that_fails_there_only_sometimes_is_run_again_until_it_does() {
    let clean = Clean::default();
    let script = RefCell::new(vec![outcome(&[]), outcome(&[]), outcome(&["b"])]);
    let runs = Cell::new(0);
    let failing = clean.failing(
        selection(),
        usize::MAX,
        &["b"],
        CLEAN_RUNS,
        scripted(&script, &runs),
    );
    assert_eq!(failing, Some(BTreeSet::from(["b".to_string()])));
    assert_eq!(runs.get(), 3);
}

/// A selection's runs reach only as far as a catcher asks, and are kept: a catcher no further
/// runs nothing more, and one further runs the selection again that far.
#[test]
fn a_selection_runs_as_far_as_its_furthest_catcher() {
    let clean = Clean::default();
    let script = RefCell::new(vec![outcome(&[]), outcome(&[])]);
    let runs = Cell::new(0);
    let up_to = |reach| clean.failing(selection(), reach, &["a"], 1, scripted(&script, &runs));
    assert_eq!(up_to(1), Some(BTreeSet::new()));
    assert_eq!(up_to(1), Some(BTreeSet::new()));
    assert_eq!(runs.get(), 1);
    assert_eq!(up_to(2), Some(BTreeSet::new()));
    assert_eq!(up_to(1), Some(BTreeSet::new()));
    assert_eq!(runs.get(), 2);
}

/// A test that passes there every time is run [`CLEAN_RUNS`] times, and the runs are kept: a
/// mutant that asks the same of the same selection runs nothing more.
#[test]
fn a_selection_run_that_often_runs_no_more() {
    let clean = Clean::default();
    let script = RefCell::new(vec![outcome(&[]); CLEAN_RUNS]);
    let runs = Cell::new(0);
    let failing = clean.failing(
        selection(),
        usize::MAX,
        &["b"],
        CLEAN_RUNS,
        scripted(&script, &runs),
    );
    assert_eq!(failing, Some(BTreeSet::new()));
    let again = clean.failing(
        selection(),
        usize::MAX,
        &["b"],
        CLEAN_RUNS,
        scripted(&script, &runs),
    );
    assert_eq!(again, Some(BTreeSet::new()));
    assert_eq!(runs.get(), CLEAN_RUNS);
}

/// A run that ran out of time says nothing of the tests, and nor would the next.
#[test]
fn a_run_that_runs_out_of_time_says_nothing() {
    let clean = Clean::default();
    let timed_out = Outcome {
        timed_out: true,
        ..Outcome::default()
    };
    let script = RefCell::new(vec![timed_out]);
    let runs = Cell::new(0);
    let failing = clean.failing(
        selection(),
        usize::MAX,
        &["b"],
        CLEAN_RUNS,
        scripted(&script, &runs),
    );
    assert_eq!(failing, None);
    assert_eq!(runs.get(), 1);
}
