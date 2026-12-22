//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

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

/// A test that fails on its own only for the files earlier runs left passes in a clean copy:
/// it isn't one that fails alone, but its catches still don't count, so what it reached runs
/// again without it (decision 79).
#[test]
fn a_test_that_fails_only_for_left_files_is_named_so_and_its_catches_dont_count() {
    let mut results = vec![
        result(0, Status::Killed, &["outbox", "weak"], Some("outbox")),
        result(1, Status::Killed, &["broken"], Some("broken")),
        result(2, Status::Killed, &["sound"], Some("sound")),
    ];
    let mut runs = fake(&["outbox", "broken"], &["sound"]);
    runs.pass_clean.insert("outbox");
    let guarded = check(&mut results, &runs);
    assert_eq!(guarded.failing_alone, ["broken"]);
    assert_eq!(
        guarded.left_files,
        [(
            "outbox".to_string(),
            Left {
                files: vec!["outbox.txt".to_string()],
                failure: "assertion".to_string(),
            }
        )]
    );
    assert!(guarded.left_out.contains("outbox"));
    assert_eq!(guarded.rerun["outbox"], BTreeSet::from([0]));
    assert_eq!(results[0].status, Status::Survived);
    assert_eq!(results[0].covered_by, ["weak"]);
    assert_eq!(results[0].false_catch_by.as_deref(), Some("outbox"));
    assert_eq!(results[2].killed_by.as_deref(), Some("sound"));
}

/// A mutant reached only by tests left out names them whichever way they failed: on their own, or
/// only for the files earlier runs left.
#[test]
fn a_mutant_reached_only_by_a_left_files_test_says_so() {
    let mut results = vec![
        result(0, Status::Killed, &["outbox"], Some("outbox")),
        result(1, Status::Killed, &["outbox", "broken"], Some("broken")),
        result(2, Status::Killed, &["outbox", "weak"], Some("outbox")),
    ];
    let mut runs = fake(&["outbox", "broken"], &[]);
    runs.pass_clean.insert("outbox");
    let guarded = check(&mut results, &runs);
    covered_only_by_failing(&mut results, &guarded);
    let reasons: Vec<Option<&str>> = results.iter().map(|r| r.reason.as_deref()).collect();
    assert_eq!(reasons, [Some(ONLY_FAILING), Some(ONLY_FAILING), None]);
    assert_eq!(results[0].covered_only_by, ["outbox"]);
    assert_eq!(results[1].covered_only_by, ["broken", "outbox"]);
    assert_eq!(results[2].status, Status::Survived);
    assert!(results[2].covered_only_by.is_empty());
}
