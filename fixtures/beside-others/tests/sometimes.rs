//! Two tests that each pass on its own, as the coverage pass runs them, while `b_…` fails beside
//! `a_…` only some of the time, mutant or not, as a test that trips on another does when the test
//! library runs them side by side in a different order each time. Made so the same way every run:
//! beside another test, it fails the first time, then every other time. The test that runs
//! mutastic names each run in `RAFFLE_RUN`, which mutastic's test processes inherit.

use beside::{ranked, start, started};
use std::time::Duration;

#[test]
fn a_scores_rank() {
    start();
    assert_eq!(ranked(&[3, 9]), [9, 3]);
}

#[test]
fn b_scores_rank_in_a_process_of_their_own() {
    start();
    assert_eq!(ranked(&[1, 7, 4]), [7, 4, 1]);
    // Long enough for the other test, on its own thread, to have started.
    std::thread::sleep(Duration::from_millis(50));
    if started() > 1 {
        fails_every_other_time();
    }
}

/// Panics the first time it's called in a run, then every other time: a count in the package's
/// `target`, named for the run. Not in the temporary directory, which each of mutastic's test
/// processes has to itself.
fn fails_every_other_time() {
    let run = std::env::var("RAFFLE_RUN").unwrap_or_default();
    let package = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let dir = std::path::Path::new(&package).join("target");
    std::fs::create_dir_all(&dir).unwrap();
    let count = dir.join(format!("mutastic-beside-fixture-{run}"));
    let times: usize = std::fs::read_to_string(&count)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    std::fs::write(&count, (times + 1).to_string()).unwrap();
    assert!(times % 2 == 1, "tripped on the test beside it");
}
