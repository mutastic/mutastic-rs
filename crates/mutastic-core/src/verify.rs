//! What `mutastic verify` says of the mutants it was asked for, after a run of them: each one's
//! fate, caught, missed, or what became of it instead, and whether every one is settled. The words
//! are the Java edition's; where an edition's own go in (a table's case, a timeout at the
//! ceiling), [`Reporting`] gives them.

use tastic_output::untrusted;

use crate::report::{self, Reporting};
use crate::run::{MutantResult, Report};
use crate::sites::partner_of;
use crate::status::Status;

/// A line for each mutant `only` names, `mutastic: m1a2b3c4d is still missed`, and whether every
/// one is settled. A twin is said with the result of the mutant it's the same as, which ran for it
/// and decides; that one's own line comes only when it was named too.
pub fn verified<E: Reporting>(report: &Report<E>, only: &[String]) -> (String, bool) {
    let mut settled = true;
    let mut said = String::new();
    let result_of = |id: &str| {
        report
            .results
            .iter()
            .find(|result| report.found.mutants[result.mutant].id == id)
    };
    for result in &report.results {
        let mutant = &report.found.mutants[result.mutant];
        if let Some(runs) = partner_of(mutant).and_then(result_of) {
            settled &= runs.status.settled();
            said.push_str(&format!(
                "mutastic: {} is the same as {}, which {}\n",
                mutant.id,
                report.found.mutants[runs.mutant].id,
                fate(runs, report)
            ));
        } else if only.contains(&mutant.id) {
            settled &= result.status.settled();
            said.push_str(&format!(
                "mutastic: {} {}\n",
                mutant.id,
                fate(result, report)
            ));
        }
    }
    (said, settled)
}

/// What `verify` says of a mutant after its id: caught, missed, or what became of it instead.
pub fn fate<E: Reporting>(result: &MutantResult, report: &Report<E>) -> String {
    let project = &report.project;
    let id = &report.found.mutants[result.mutant].id;
    let likely_flaky = &report.likely_flaky;
    match result.status {
        Status::Killed => caught::<E>(result, project),
        Status::Timeout => match E::at_ceiling(result.reason.as_deref()) {
            Some(note) => format!("is caught by a timeout: its tests {note}"),
            None => "is caught by a timeout".to_string(),
        },
        Status::Survived => "is still missed".to_string(),
        Status::NoCoverage => match report::only_flaky(likely_flaky, id, result) {
            Some(said) => format!("isn't covered: {said}"),
            None => "isn't reached by any test".to_string(),
        },
        Status::Ignored => format!(
            "is skipped ({}), so it isn't run and needs no test",
            untrusted::value(result.reason.as_deref().unwrap_or("skipped"))
        ),
        Status::RuntimeError => format!(
            "crashes, and no test can be said to catch it ({}): it's left out of the score; check the unsafe code it reaches with Miri",
            untrusted::value(result.reason.as_deref().unwrap_or("crash"))
        ),
        Status::NotReached => format!("isn't reached: {}", crate::status::NOT_REACHED),
    }
}

/// "is caught by tests::big_orders", and how, when it wasn't by a test's own check.
fn caught<E: Reporting>(result: &MutantResult, project: &crate::project::Project<E>) -> String {
    let how = result.killed_with.as_deref().unwrap_or("panic");
    if let Some(crash) = how.strip_prefix("crash: ") {
        return format!(
            "is caught only because the test process crashed ({}): no test's check caught it",
            untrusted::value(crash)
        );
    }
    let test = format!(
        "{}{}{}",
        untrusted::value(result.killed_by.as_deref().unwrap_or("a test")),
        report::said_display_name::<E>(result.killed_by_display_name.as_deref()),
        E::caught_case(project, result)
            .map(|case| case.said())
            .unwrap_or_default()
            + &report::said_input(result.killed_input.as_deref())
    );
    match how.strip_prefix("panic: ") {
        Some(message) => format!(
            "is caught by {test}, through a panic: {}",
            untrusted::value(message)
        ),
        None => format!("is caught by {test}"),
    }
}
