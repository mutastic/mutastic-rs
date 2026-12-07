//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn a_test_whose_catch_changed_since_the_last_run_has_what_it_reached_run_again_without_it() {
    let mut results = vec![
        result(0, Status::Killed, Some("lucky"), &["lucky", "steady"]),
        result(1, Status::Killed, Some("lucky"), &["lucky"]),
        result(2, Status::Killed, Some("steady"), &["steady"]),
    ];
    let history = History {
        same_code: BTreeMap::from([(
            "m1".to_string(),
            Entry {
                status: Status::Survived,
                caught_by: None,
            },
        )]),
        watched: BTreeSet::new(),
    };
    let mut guarded = Guarded::default();

    let named = check(
        &mut results,
        &mut guarded,
        &history,
        &Fake {
            catches: vec!["steady"],
        },
        &id,
    );

    assert_eq!(named.len(), 1);
    assert_eq!(named[0].test, "lucky");
    assert_eq!(named[0].mutants_for(Reason::Changed), vec!["m1"]);
    assert_eq!(
        named[0].rerun,
        BTreeSet::from(["m0".to_string(), "m1".to_string()])
    );
    assert_eq!(results[0].killed_by.as_deref(), Some("steady"));
    assert_eq!(results[0].flaky_catch_by.as_deref(), Some("lucky"));
    assert_eq!(results[1].status, Status::Survived);
    assert_eq!(results[1].flaky_catch_by.as_deref(), Some("lucky"));
    assert_eq!(results[2].flaky_catch_by, None);
    assert_eq!(guarded.first.len(), 2);
}

/// A last run that reached none of a mutant's tests (a stale share's record, all not
/// covered) says nothing of the test that catches it now: no test is named, and the catch, as
/// this run measured it, stands. Taken as a change, every catch read as flaky and the mutants
/// as not covered.
#[test]
fn a_catch_where_the_last_run_reached_no_test_stands() {
    let mut results = vec![
        result(0, Status::Killed, Some("small"), &["small", "big"]),
        result(1, Status::Killed, Some("big"), &["big"]),
    ];
    let not_covered = Entry {
        status: Status::NoCoverage,
        caught_by: None,
    };
    let history = History {
        same_code: BTreeMap::from([
            ("m0".to_string(), not_covered.clone()),
            ("m1".to_string(), not_covered),
        ]),
        watched: BTreeSet::new(),
    };
    let mut guarded = Guarded::default();

    let named = check(
        &mut results,
        &mut guarded,
        &history,
        &Fake { catches: vec![] },
        &id,
    );

    assert!(named.is_empty(), "{named:?}");
    assert_eq!(results[0].status, Status::Killed);
    assert_eq!(results[1].killed_by.as_deref(), Some("big"));
    assert!(guarded.first.is_empty());
}

#[test]
fn a_catch_that_didnt_repeat_names_its_test_and_its_other_catches_dont_count() {
    let mut first = result(0, Status::Survived, None, &["lucky"]);
    first.unconfirmed = Some("lucky".into());
    let mut results = vec![first, result(1, Status::Killed, Some("lucky"), &["lucky"])];
    let mut guarded = Guarded::default();

    let named = check(
        &mut results,
        &mut guarded,
        &History::default(),
        &Fake { catches: vec![] },
        &id,
    );

    assert_eq!(named[0].mutants_for(Reason::NotRepeated), vec!["m0"]);
    assert_eq!(results[1].status, Status::Survived);
    assert_eq!(results[1].flaky_catch_by.as_deref(), Some("lucky"));
}

#[test]
fn with_nothing_named_nothing_runs_again() {
    let mut results = vec![result(0, Status::Killed, Some("steady"), &["steady"])];
    let mut guarded = Guarded::default();

    let named = check(
        &mut results,
        &mut guarded,
        &History::default(),
        &Fake { catches: vec![] },
        &id,
    );

    assert!(named.is_empty());
    assert!(guarded.first.is_empty());
    assert_eq!(results[0].status, Status::Killed);
}
