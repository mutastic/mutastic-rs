//! The card of a mutant not covered because the only tests that reached it fail on their own, with
//! no mutant in ([`ONLY_FAILING`]): the false-catch guard left each of them out, and the mutant ran
//! again without them. Tests did reach it, so "no test reaches it" would send a reader to write one;
//! what's wrong is the tests that fail, and the card says so, and how to get the mutant judged.

use std::fmt::Write as _;

use tastic_output::untrusted;

use super::{Reporting, Style, View, Vocabulary, CYAN};
use crate::run::{MutantResult, Reason};
use crate::status::{Status, ONLY_FAILING};

/// Whether `result` is not covered only because the tests that reached it fail on their own.
pub(super) fn is_only_failing(result: &MutantResult) -> bool {
    result.status == Status::NoCoverage && result.reason.as_deref() == Some(ONLY_FAILING)
}

/// The tests that reached the mutant and fail on their own, as the run named them, shown: none
/// when the run didn't say which, as a share's events may not.
fn failing_tests<E: Reporting>(view: &View<E>, result: &MutantResult) -> Vec<String> {
    let id = &view.mutant(result).id;
    view.likely_flaky
        .iter()
        .filter(|named| named.by_reason.contains_key(&Reason::FailsAlone))
        .filter(|named| named.rerun.contains(id))
        .map(|named| untrusted::value(&named.test))
        .collect()
}

/// `a::b fails even without the mutant, so nothing could catch the change`, or for several, `a and
/// b fail …`; when the run didn't say which, `the tests that reach it fail …`.
fn what_happened(failing: &[String]) -> String {
    let (who, fail) = match failing {
        [] => ("the tests that reach it".to_string(), "fail"),
        [one] => (one.clone(), "fails"),
        several => (several.join(" and "), "fail"),
    };
    format!("{who} {fail} even without the mutant, so nothing could catch the change")
}

/// The agent entry's `covered by:`, as a missed mutant's says the tests let the change through:
/// `a::x; it fails even without the mutant, so nothing could catch the change`.
fn covered_by(failing: &[String]) -> String {
    match failing {
        [] => "tests that fail even without the mutant, so nothing could catch the change".into(),
        [one] => {
            format!("{one}; it fails even without the mutant, so nothing could catch the change")
        }
        several => format!(
            "{}; they fail even without the mutant, so nothing could catch the change",
            several.join(", ")
        ),
    }
}

/// What to do: make the failing tests pass, or leave them out, then run the mutant again.
fn what_to_do(failing: &[String]) -> String {
    let (who, it) = match failing {
        [] => ("the tests that reach it".to_string(), "them"),
        [one] => (one.clone(), "it"),
        several => (several.join(" and "), "them"),
    };
    format!(
        "make {who} pass on {} own, with no mutant in, or exclude {it} under `exclude-tests:` in \
         mutastic.yaml with the reason; then run the mutant again",
        if it == "it" { "its" } else { "their" }
    )
}

/// What to do about `result`, when only failing tests reached it: `explain`'s `help:`.
pub(super) fn help<E: Reporting>(view: &View<E>, result: &MutantResult) -> Option<String> {
    is_only_failing(result).then(|| what_to_do(&failing_tests(view, result)))
}

/// The card as the agent format writes it, and `rendered` in the events: as a missed mutant's
/// entry, with what happened in place of what the tests let through, and the command that runs it
/// again in place of the ones that prove a test or ignore it.
pub(super) fn agent_card<E: Reporting>(
    view: &View<E>,
    result: &MutantResult,
    words: Vocabulary,
) -> String {
    let mutant = view.mutant(result);
    let shown = view.changed_lines(mutant);
    let failing = failing_tests(view, result);
    let mut out = String::new();
    let _ = writeln!(out, "{} {}: {ONLY_FAILING}", words.not_covered(), mutant.id);
    let _ = writeln!(out, "   at {}:{}", view.file(mutant), mutant.line);
    for line in &shown.before {
        let _ = writeln!(out, "   - {line}");
    }
    for line in &shown.after {
        let _ = writeln!(out, "   + {line}");
    }
    let _ = writeln!(out, "   operator: {}", mutant.operator);
    let _ = writeln!(out, "   covered by: {}", covered_by(&failing));
    let _ = writeln!(out, "   fix: {}", what_to_do(&failing));
    let _ = writeln!(out, "   reproduce: {}", view.command("run", &mutant.id));
    out
}

/// The cards of the run's mutants that only failing tests reached, numbered from `first`, for the
/// agent format's fenced list.
pub(super) fn agent_cards<E: Reporting>(view: &View<E>, first: usize, words: Vocabulary) -> String {
    view.results
        .iter()
        .filter(|result| is_only_failing(result))
        .enumerate()
        .map(|(index, result)| format!("\n{}. {}", first + index, agent_card(view, result, words)))
        .collect()
}

/// The human formats' cards: under a heading of their own, each mutant's line and change, what
/// happened and what to do, as a missed mutant's card shows them.
pub(super) fn human_cards<E: Reporting>(out: &mut String, view: &View<E>, style: Style) {
    let carded: Vec<&MutantResult> = view
        .results
        .iter()
        .filter(|result| is_only_failing(result))
        .collect();
    if carded.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "\n{}{}",
        style.amber(&style.bold(&format!(" {} ", capitalized(style.words.not_covered())))),
        style.dim("(only tests that fail without the mutant reach these)")
    );
    for result in carded {
        human_card(out, view, result, style);
    }
}

/// `Not covered`, from `not covered`.
fn capitalized(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn human_card<E: Reporting>(out: &mut String, view: &View<E>, result: &MutantResult, style: Style) {
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let failing = failing_tests(view, result);
    let _ = writeln!(
        out,
        "\n {} {}{}",
        style.label(
            &format!("○ {}", style.words.not_covered().to_uppercase()),
            CYAN
        ),
        style.bold(ONLY_FAILING),
        style.dim(&format!(" · {}", mutant.id))
    );
    let docs = E::operator_url(mutant.operator);
    let g = super::frame(out, view, mutant, &advice, docs.as_deref(), false, style);
    let equals = style.dim("=");
    super::before_and_after(out, &g, &view.changed_lines(mutant), style);
    super::operator_line(out, &g, mutant.operator, docs.as_deref(), style);
    let _ = writeln!(
        out,
        "{g}{equals} {}: {}",
        style.blue(&style.bold("note")),
        what_happened(&failing)
    );
    let _ = writeln!(
        out,
        "{g}{equals} {}: {}",
        style.green(&style.bold("help")),
        style.code(&what_to_do(&failing))
    );
    let _ = writeln!(
        out,
        "\n{g}{} {}",
        style.dim("reproduce "),
        view.command("run", &mutant.id)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_names_the_failing_tests_and_what_to_do() {
        let one = ["a::x".to_string()];
        let two = ["a::x".to_string(), "b::y".to_string()];
        assert_eq!(
            what_happened(&one),
            "a::x fails even without the mutant, so nothing could catch the change"
        );
        assert_eq!(
            what_happened(&two),
            "a::x and b::y fail even without the mutant, so nothing could catch the change"
        );
        assert_eq!(
            what_happened(&[]),
            "the tests that reach it fail even without the mutant, so nothing could catch the \
             change"
        );
        assert_eq!(
            what_to_do(&one),
            "make a::x pass on its own, with no mutant in, or exclude it under `exclude-tests:` in \
             mutastic.yaml with the reason; then run the mutant again"
        );
        assert_eq!(
            what_to_do(&two),
            "make a::x and b::y pass on their own, with no mutant in, or exclude them under \
             `exclude-tests:` in mutastic.yaml with the reason; then run the mutant again"
        );
        assert_eq!(
            covered_by(&one),
            "a::x; it fails even without the mutant, so nothing could catch the change"
        );
        assert_eq!(
            covered_by(&two),
            "a::x, b::y; they fail even without the mutant, so nothing could catch the change"
        );
        assert_eq!(
            covered_by(&[]),
            "tests that fail even without the mutant, so nothing could catch the change"
        );
        assert_eq!(
            what_to_do(&[]),
            "make the tests that reach it pass on their own, with no mutant in, or exclude them \
             under `exclude-tests:` in mutastic.yaml with the reason; then run the mutant again"
        );
        assert_eq!(capitalized("no coverage"), "No coverage");
        assert_eq!(capitalized(""), "");
    }
}
