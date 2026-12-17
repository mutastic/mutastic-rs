//! Every test that ran failed in the coverage pass and passed when run again on its own, so each
//! was left out as likely flaky and none is left to judge a mutant by: the run stops as a red
//! baseline, naming them, as the Java edition does. Said as a run with no tests, it sent the reader
//! to write a test.

use std::path::Path;

use crate::failure::{Code, Failure};

/// How many tests a run with more than one names, each with what it failed with.
const NAMED: usize = 5;

/// A test left out as flaky: its name as the run shows it, and what it failed with, when its
/// output says.
pub struct LeftOutFlaky<'a> {
    pub display: &'a str,
    pub failed_with: Option<String>,
}

/// The red baseline of a run whose every test, `flaky`, was left out as likely flaky, their output
/// written to `log`.
pub fn failure(flaky: &[LeftOutFlaky], log: &Path) -> Failure {
    let said = match flaky {
        [one] => one_left_out(one, log),
        _ => all_left_out(flaky, log),
    };
    Code::RedBaseline.with(said)
}

/// What [`failure`] says of one test: its name, and what it failed with.
fn one_left_out(test: &LeftOutFlaky, log: &Path) -> String {
    let failed = test
        .failed_with
        .as_ref()
        .map(|said| format!("\nIt failed: {said}"))
        .unwrap_or_default();
    format!(
        "{} failed in the coverage pass, with no mutant in, and passed when run again on its own, \
         so it's left out as likely flaky, and no test is left to judge a mutant by.{failed}\n\
         {UNSTEADY}\nIts output is in {}.",
        test.display,
        log.display()
    )
}

/// What [`failure`] says of many: the first few, each with what it failed with.
fn all_left_out(flaky: &[LeftOutFlaky], log: &Path) -> String {
    let listed: Vec<String> = flaky
        .iter()
        .take(NAMED)
        .map(|test| match &test.failed_with {
            Some(said) => format!("  {}: {said}", test.display),
            None => format!("  {}", test.display),
        })
        .collect();
    let more = if flaky.len() > NAMED {
        format!("\n  and {} more", flaky.len() - NAMED)
    } else {
        String::new()
    };
    format!(
        "{} tests failed in the coverage pass, with no mutant in, and passed when run again on \
         their own, so each is left out as likely flaky, and no test is left to judge a mutant \
         by:\n{}{more}\n{UNSTEADY}\nTheir output is in {}.",
        flaky.len(),
        listed.join("\n"),
        log.display()
    )
}

/// Why a test left out as flaky can't judge a mutant, and where to look: a test that fails now and
/// then would fail against a mutant too, and its failure would count as a catch it never made.
const UNSTEADY: &str = "A test that fails one run and passes the next can't tell a mutant's \
     failure from its own: make it pass every time. What it reaches that answers differently each \
     run, such as the clock, a random number or what another test leaves behind, is likely why.";

#[cfg(test)]
mod tests {
    use super::*;

    fn flaky<'a>(display: &'a str, failed_with: Option<&str>) -> LeftOutFlaky<'a> {
        LeftOutFlaky {
            display,
            failed_with: failed_with.map(str::to_string),
        }
    }

    /// One test is named, with what it failed with, as a red baseline: not as a run with no tests.
    #[test]
    fn one_test_is_named_with_what_it_failed_with() {
        let said = failure(
            &[flaky("raffle::a_draw", Some("failed on its first try"))],
            Path::new("target/mutastic/tests.log"),
        );
        assert_eq!(said.code, Code::RedBaseline);
        assert_eq!(
            said.message,
            "raffle::a_draw failed in the coverage pass, with no mutant in, and passed when run \
             again on its own, so it's left out as likely flaky, and no test is left to judge a \
             mutant by.\n\
             It failed: failed on its first try\n\
             A test that fails one run and passes the next can't tell a mutant's failure from its \
             own: make it pass every time. What it reaches that answers differently each run, such \
             as the clock, a random number or what another test leaves behind, is likely why.\n\
             Its output is in target/mutastic/tests.log."
        );
        assert!(!said.message.contains("#[test]"), "{}", said.message);
    }

    /// One whose output says nothing of how it failed is named all the same.
    #[test]
    fn one_test_that_says_nothing_is_named() {
        let said = failure(&[flaky("Suite/test()", None)], Path::new("tests.log"));
        assert!(said.message.starts_with(
            "Suite/test() failed in the coverage pass, with no mutant in, and passed when run \
             again on its own, so it's left out as likely flaky, and no test is left to judge a \
             mutant by.\nA test that fails one run"
        ));
        assert!(!said.message.contains("It failed"), "{}", said.message);
    }

    /// Many are counted, and the first few named, each with what it failed with.
    #[test]
    fn many_tests_are_counted_and_the_first_few_named() {
        let names: Vec<String> = (1..=7).map(|n| format!("raffle::t{n}")).collect();
        let flaky: Vec<LeftOutFlaky> = names
            .iter()
            .enumerate()
            .map(|(at, name)| LeftOutFlaky {
                display: name,
                failed_with: (at != 1).then(|| format!("draw {at}")),
            })
            .collect();
        let said = failure(&flaky, Path::new("tests.log"));
        assert_eq!(said.code, Code::RedBaseline);
        assert!(
            said.message.starts_with(
                "7 tests failed in the coverage pass, with no mutant in, and passed when run \
                 again on their own, so each is left out as likely flaky, and no test is left to \
                 judge a mutant by:\n  raffle::t1: draw 0\n  raffle::t2\n  raffle::t3: draw 2\n  \
                 raffle::t4: draw 3\n  raffle::t5: draw 4\n  and 2 more\nA test that fails"
            ),
            "{}",
            said.message
        );
        assert!(!said.message.contains("raffle::t6"), "{}", said.message);
        assert!(said.message.ends_with("\nTheir output is in tests.log."));
    }

    /// Two are both named, with no count of more.
    #[test]
    fn two_tests_are_both_named() {
        let said = failure(
            &[flaky("a", Some("x")), flaky("b", Some("y"))],
            Path::new("tests.log"),
        );
        assert!(said.message.starts_with("2 tests failed"));
        assert!(said.message.contains("by:\n  a: x\n  b: y\nA test"));
        assert!(!said.message.contains("more"), "{}", said.message);
    }
}
