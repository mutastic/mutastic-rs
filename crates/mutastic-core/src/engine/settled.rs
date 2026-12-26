//! What a test's runs in the coverage pass come to. A test that fails, or whose library says
//! nothing of it, runs again on its own, up to [`RERUNS`] times: a run that said nothing, as one
//! whose process exited before its test library could report does, passes with nothing recorded,
//! and taken as it is it would say the test reaches no code at all.

use crate::parts::Outcome;

use super::RERUNS;

/// What a test's runs in the coverage pass come to.
#[derive(Debug, PartialEq, Eq)]
pub enum Settled {
    /// It passed, the first time or once its library said something of it.
    Steady,
    /// It failed, then passed: flaky, with the run of it that failed first; or, where none failed
    /// but some were stopped at the time limit, the first of those.
    Flaky(Outcome),
    /// It failed every time it ran again.
    Failing,
    /// Its library said nothing of it every time it ran: it never started, so what it reaches
    /// isn't known.
    Unstarted,
}

/// Whether a test's run in the coverage pass is one to run again: it failed, or its library
/// said nothing of it.
pub fn unsettled(outcome: &Outcome) -> bool {
    !outcome.passed || outcome.said_nothing()
}

/// Runs a test, whose first run went as `first` did, again with `again` while its last run is
/// [`unsettled`], up to [`RERUNS`] times: the last of those runs, if any, and what they come to.
pub fn settle<R>(
    first: &Outcome,
    mut again: impl FnMut() -> (Outcome, R),
) -> (Option<(Outcome, R)>, Settled) {
    let mut failed = (!first.passed).then(|| first.clone());
    let mut last: Option<(Outcome, R)> = None;
    for _ in 0..RERUNS {
        if !unsettled(latest(first, &last)) {
            break;
        }
        let run = again();
        let only_stopped = failed.as_ref().is_some_and(|run| run.timed_out);
        if !run.0.passed && (failed.is_none() || only_stopped && !run.0.timed_out) {
            failed = Some(run.0.clone());
        }
        last = Some(run);
    }
    let outcome = latest(first, &last);
    let settled = if !outcome.passed {
        Settled::Failing
    } else if outcome.said_nothing() {
        Settled::Unstarted
    } else {
        failed.map_or(Settled::Steady, Settled::Flaky)
    };
    (last, settled)
}

/// The run that went last: `last`, or `first` when the test hasn't run again.
fn latest<'a, R>(first: &'a Outcome, last: &'a Option<(Outcome, R)>) -> &'a Outcome {
    last.as_ref().map_or(first, |(outcome, _)| outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A run whose test started and passed.
    fn passed() -> Outcome {
        Outcome {
            started: 1,
            ..Outcome::passed()
        }
    }

    /// A run whose test started and failed.
    fn failed() -> Outcome {
        Outcome {
            started: 1,
            failures: vec!["t".to_string()],
            ..Outcome::default()
        }
    }

    /// A run whose process exited before its test library said anything, as a Swift Testing run
    /// that writes no event stream does: it passes, and starts nothing.
    fn said_nothing() -> Outcome {
        Outcome::passed()
    }

    /// A fake runner that runs as `script` says, one run after another, and the runs it made.
    fn settled_by(first: Outcome, script: Vec<Outcome>) -> (Option<Outcome>, Settled, usize) {
        let script = RefCell::new(script);
        let runs = RefCell::new(0);
        let (last, settled) = settle(&first, || {
            *runs.borrow_mut() += 1;
            (script.borrow_mut().remove(0), ())
        });
        (
            last.map(|(outcome, ())| outcome),
            settled,
            runs.into_inner(),
        )
    }

    #[test]
    fn a_test_that_said_nothing_runs_again_and_counts_once_it_starts() {
        let (last, settled, runs) = settled_by(said_nothing(), vec![passed()]);
        assert_eq!(settled, Settled::Steady);
        assert_eq!(last, Some(passed()));
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_test_that_never_starts_is_unstarted_not_reaching_nothing() {
        let (last, settled, runs) = settled_by(
            said_nothing(),
            vec![said_nothing(), said_nothing(), said_nothing()],
        );
        assert_eq!(settled, Settled::Unstarted);
        assert_eq!(last, Some(said_nothing()));
        assert_eq!(runs, RERUNS);
    }

    #[test]
    fn a_skipped_test_said_something_and_runs_once() {
        let skipped = Outcome {
            skipped: 1,
            ..Outcome::passed()
        };
        let (last, settled, runs) = settled_by(skipped, Vec::new());
        assert_eq!(settled, Settled::Steady);
        assert_eq!(last, None);
        assert_eq!(runs, 0);
    }

    #[test]
    fn a_test_that_passes_runs_once() {
        let (last, settled, runs) = settled_by(passed(), Vec::new());
        assert_eq!((last, settled, runs), (None, Settled::Steady, 0));
    }

    #[test]
    fn a_test_that_fails_then_passes_is_flaky_with_its_failed_run() {
        let (_, settled, runs) = settled_by(failed(), vec![failed(), passed()]);
        assert_eq!(settled, Settled::Flaky(failed()));
        assert_eq!(runs, 2);
    }

    #[test]
    fn a_test_that_said_nothing_then_failed_then_passed_is_flaky() {
        let (_, settled, runs) = settled_by(said_nothing(), vec![failed(), passed()]);
        assert_eq!(settled, Settled::Flaky(failed()));
        assert_eq!(runs, 2);
    }

    /// A test that failed itself is flaky, whether the time limit stopped it before that or after;
    /// one that was only ever stopped is known by the run that was.
    #[test]
    fn a_failure_says_more_than_a_stop() {
        let stopped = Outcome {
            timed_out: true,
            ..failed()
        };
        for runs in [[stopped.clone(), failed()], [failed(), stopped.clone()]] {
            let [first, second] = runs;
            let (_, settled, _) = settled_by(first, vec![second, passed()]);
            assert_eq!(settled, Settled::Flaky(failed()));
        }
        let slower = Outcome {
            took: std::time::Duration::from_secs(9),
            ..stopped.clone()
        };
        let (_, settled, _) = settled_by(stopped.clone(), vec![slower, passed()]);
        assert_eq!(settled, Settled::Flaky(stopped));
    }

    #[test]
    fn a_test_that_fails_every_time_is_failing() {
        let (_, settled, runs) = settled_by(failed(), vec![failed(), failed(), failed()]);
        assert_eq!(settled, Settled::Failing);
        assert_eq!(runs, RERUNS);
    }
}
