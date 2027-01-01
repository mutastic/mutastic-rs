//! The card of a mutant not covered because the only tests that reached it fail on their own, with
//! no mutant in ([`ONLY_FAILING`]): the false-catch guard left each of them out, and the mutant ran
//! again without them. Tests did reach it, so "no test reaches it" would send a reader to write one;
//! what's wrong is the tests that fail, and the card says so, and how to get the mutant judged.

use std::fmt::Write as _;

use tastic_output::untrusted;

use super::{Reporting, Style, View, Vocabulary, CYAN};
use crate::run::MutantResult;
use crate::status::{Status, ONLY_FAILING};

/// Whether `result` is not covered only because the tests that reached it fail on their own.
pub(super) fn is_only_failing(result: &MutantResult) -> bool {
    result.status == Status::NoCoverage && result.reason.as_deref() == Some(ONLY_FAILING)
}

/// The tests that reached the mutant and fail on their own, its `covered_only_by`, shown: none when
/// the run didn't say which, as an older share's events don't.
fn failing_tests(result: &MutantResult) -> Vec<String> {
    result
        .covered_only_by
        .iter()
        .map(|test| untrusted::value(test))
        .collect()
}

/// What's said of `result`, after its id, when only failing tests reached it: `a::b fails even
/// without the mutant, so nothing could catch the change`.
pub(super) fn said(result: &MutantResult) -> Option<String> {
    is_only_failing(result).then(|| what_happened(&failing_tests(result)))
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

/// Who's to make pass, whether it's one, as `it` or `them`.
fn who(failing: &[String]) -> (String, bool) {
    match failing {
        [] => ("the tests that reach it".to_string(), false),
        [one] => (one.clone(), true),
        several => (several.join(" and "), false),
    }
}

/// Who reads what to do: a person leaves a test out; an agent proposes it, for the person to
/// decide, as it does a red baseline's test.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    Person,
    Agent,
}

/// What to do: make the failing tests pass, or leave them out (an agent proposes it), then run the
/// mutant again.
fn what_to_do(failing: &[String], reader: Reader) -> String {
    let (who, one) = who(failing);
    let (own, it) = if one {
        ("its", "it")
    } else {
        ("their", "them")
    };
    let leave = match reader {
        Reader::Person => {
            format!("leave {it} out under `exclude-tests:` in mutastic.yaml with its reason")
        }
        Reader::Agent => format!(
            "propose leaving {it} out under `exclude-tests:` in mutastic.yaml with its reason, for \
             the person to decide"
        ),
    };
    format!(
        "make {who} pass on {own} own, with no mutant in, or {leave}; then run the mutant again"
    )
}

/// When it's done: `a::b passes on its own, with no mutant in, and the mutant is caught or listed
/// as missed`.
fn done_when(failing: &[String]) -> String {
    let (who, one) = who(failing);
    let pass = if one {
        "passes on its"
    } else {
        "pass on their"
    };
    format!("{who} {pass} own, with no mutant in, and the mutant is caught or listed as missed")
}

/// What to do about `result`, when only failing tests reached it: `explain`'s `help:`.
pub(super) fn help(result: &MutantResult) -> Option<String> {
    is_only_failing(result).then(|| what_to_do(&failing_tests(result), Reader::Person))
}

/// The card as the agent format writes it, and `rendered` in the events: as a missed mutant's
/// entry, with what happened in place of what the tests let through, when it's done, and the
/// command that runs it again; no `or propose:`, as ignoring the mutant isn't the fix
/// (decision 80).
pub(super) fn agent_card<E: Reporting>(
    view: &View<E>,
    result: &MutantResult,
    words: Vocabulary,
) -> String {
    let mutant = view.mutant(result);
    let shown = view.changed_lines(mutant);
    let failing = failing_tests(result);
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
    let _ = writeln!(out, "   fix: {}", what_to_do(&failing, Reader::Agent));
    let _ = writeln!(out, "   done when: {}", done_when(&failing));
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
    let failing = failing_tests(result);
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
        style.code(&what_to_do(&failing, Reader::Person))
    );
    let _ = writeln!(
        out,
        "\n{g}{} {}",
        style.dim("reproduce "),
        view.command("run", &mutant.id)
    );
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::report::{Format, Labels, Plain};
    use crate::run::{LikelyFlaky, Reason, Report};
    use crate::sites::{Change, Crate, File, Form, Function, Mutant};

    const TEXT: &str = "fn total() {\n    return 0;\n}\n";
    const BROKEN: &str = "a::fails_alone";

    /// The mutant `m0000000{n}`: `total()`'s `0` becoming `{n}`.
    fn mutant(n: usize) -> Mutant {
        Mutant {
            ordinal: n as u32,
            id: format!("m0000000{n}"),
            fingerprint: String::new(),
            operator: "mutastic/return-value",
            change: Change::Returns {
                value: n.to_string(),
            },
            file: "src/lib.txt".into(),
            site: 24..25,
            caret: 24..25,
            replacement: n.to_string(),
            operands: Vec::new(),
            line: 2,
            column: 12,
            function: 0,
            near_unsafe: None,
            form: Form::Expression,
            claimed: None,
            skipped: None,
            twin_keys: Vec::new(),
        }
    }

    /// Not covered: with [`ONLY_FAILING`] as its reason when `only_failing`, `BROKEN` the test that
    /// alone reached it; else neither.
    pub(in crate::report) fn uncovered(mutant: usize, only_failing: bool) -> MutantResult {
        MutantResult {
            mutant,
            status: Status::NoCoverage,
            reason: only_failing.then(|| ONLY_FAILING.to_string()),
            covered_by: Vec::new(),
            killed_by: None,
            killed_by_display_name: None,
            killed_with: None,
            killed_input: None,
            killed_by_all: Vec::new(),
            unconfirmed: None,
            failure_origin: None,
            false_catch_by: None,
            flaky_catch_by: None,
            tests_run: 0,
            limit: None,
            took: Duration::ZERO,
            inputs: BTreeMap::new(),
            suggestion: None,
            by_assertion: false,
            covered_only_by: if only_failing {
                vec![BROKEN.to_string()]
            } else {
                Vec::new()
            },
        }
    }

    /// A test the run named, for `reason`, with the mutants it reached that ran again.
    fn named(test: &str, reason: Reason, rerun: &[&str]) -> LikelyFlaky {
        LikelyFlaky {
            test: test.to_string(),
            by_reason: BTreeMap::from([(reason, BTreeSet::new())]),
            rerun: rerun.iter().map(|id| id.to_string()).collect(),
        }
    }

    /// A run of `m00000001` and `m00000002`, with `results`: `BROKEN` failed on its own and
    /// reached the first; another test, named for another reason, reached both.
    pub(in crate::report) fn report(results: Vec<MutantResult>, only: bool) -> Report<Plain> {
        let function = Function {
            ordinal: 1,
            name: "total".to_string(),
            path: "lib::total".to_string(),
            module: "lib".to_string(),
            file: "src/lib.txt".into(),
            range: 0..TEXT.len(),
            body_open: 12,
            numbers: Vec::new(),
            public: true,
            ext: (),
        };
        Report {
            project: crate::project::Project {
                given: "here".to_string(),
                workspace: PathBuf::from("/nowhere/here"),
                target: PathBuf::from("/nowhere/here/target"),
                package: "here".to_string(),
                package_dir: PathBuf::new(),
                roots: Vec::new(),
                ext: (),
            },
            found: Crate {
                files: vec![File {
                    path: "src/lib.txt".into(),
                    text: TEXT.to_string(),
                    unparsed: Vec::new(),
                }],
                functions: vec![function],
                mutants: vec![mutant(1), mutant(2)],
                ..Crate::default()
            },
            results,
            tests: 2,
            test_runs: 2,
            rounds: 1,
            workers: 1,
            threshold: 80.0,
            setup: Duration::ZERO,
            build: Duration::ZERO,
            coverage: Duration::ZERO,
            mutants: Duration::ZERO,
            checking: None,
            reporting: None,
            streamed: false,
            took: Duration::ZERO,
            slept: Duration::ZERO,
            started_at: None,
            started: SystemTime::UNIX_EPOCH,
            reports: Vec::new(),
            written: Vec::new(),
            pages: None,
            stale_ignores: Vec::new(),
            hints: Vec::new(),
            scope: None,
            flaky: Vec::new(),
            revised: BTreeMap::new(),
            likely_flaky: vec![
                named(BROKEN, Reason::FailsAlone, &["m00000001"]),
                named(
                    "b::not_repeated",
                    Reason::NotRepeated,
                    &["m00000001", "m00000002"],
                ),
                named("c::elsewhere", Reason::FailsAlone, &["m00000002"]),
            ],
            watched: Vec::new(),
            order_dependent: Vec::new(),
            left_files: Vec::new(),
            share: None,
            operators: Vec::new(),
            comparison: None,
            fail_on_new: None,
            built: true,
            only,
            at: Vec::new(),
            audited: Vec::new(),
            left_out: Vec::new(),
            measured: BTreeMap::new(),
            test_times: Vec::new(),
            ext: (),
        }
    }

    pub(in crate::report) fn style(words: Vocabulary) -> Style {
        Style {
            color: false,
            links: false,
            words,
            labels: Labels::Square,
            each_mutant: false,
        }
    }

    /// The card, as the agent format and `rendered` write it.
    fn card(not_covered: &str) -> String {
        format!(
            "{not_covered} m00000001: covered only by a test that fails without the mutant\n   at \
             src/lib.txt:2\n   - return 0;\n   + return 1;\n   operator: mutastic/return-value\n   \
             covered by: {BROKEN}; it fails even without the mutant, so nothing could catch the \
             change\n   fix: make {BROKEN} pass on its own, with no mutant in, or propose leaving \
             it out under `exclude-tests:` in mutastic.yaml with its reason, for the person to \
             decide; then run the mutant again\n   done when: {BROKEN} passes on its own, with no \
             mutant in, and the mutant is caught or listed as missed\n   reproduce: mutastic run \
             --only=m00000001 here\n"
        )
    }

    /// The agent format names const code inside the fence, as the project's text, which opens for
    /// it alone when nothing was missed; with nothing left out, there's no fence.
    #[test]
    fn the_agent_format_names_const_code_inside_the_fence() {
        let mut caught = report(Vec::new(), false);
        let plain = style(Vocabulary::Plain);
        let agent = super::super::render(&caught, Format::Agent, plain);
        assert!(!agent.contains("<<mutastic-data "), "{agent}");
        caught
            .found
            .not_mutated_const
            .insert("LIMIT".to_string(), 1);
        let agent = super::super::render(&caught, Format::Agent, plain);
        let (_, fenced) = agent.split_once("<<mutastic-data ").unwrap();
        assert!(
            fenced.contains("\n\nnot mutated: const (1), in `LIMIT` (1); "),
            "{agent}"
        );
    }

    /// The mutant only a failing test reached has its card wherever a run's mutants are said, in
    /// place of a line among those no test reaches; the one no test reached keeps that line.
    #[test]
    fn a_mutant_only_failing_tests_reached_has_its_card() {
        let both = report(vec![uncovered(0, true), uncovered(1, false)], false);
        let plain = style(Vocabulary::Plain);

        let agent = super::super::render(&both, Format::Agent, plain);
        assert!(
            agent.contains(&format!("\n1. {}", card("not covered"))),
            "{agent}"
        );
        assert!(
            agent.contains("\n- src/lib.txt:2 total() (1 mutant)\n"),
            "{agent}"
        );
        assert!(
            agent.contains("or propose: mutastic ignore m00000002 "),
            "{agent}"
        );
        assert!(
            !agent.contains("or propose: mutastic ignore m00000001 "),
            "{agent}"
        );
        let classic = super::super::render(&both, Format::Agent, style(Vocabulary::Classic));
        assert!(
            classic.contains(&format!("\n1. {}", card("no coverage"))),
            "{classic}"
        );

        let full = super::super::render(&both, Format::Full, plain);
        assert!(
            full.contains(
                "\n Not covered (only tests that fail without the mutant reach these)\n\n \
                 [○ NOT COVERED] covered only by a test that fails without the mutant · \
                 m00000001\n"
            ),
            "{full}"
        );
        assert!(
            full.contains(&format!(
                "   = note: {BROKEN} fails even without the mutant, so nothing could catch the \
                 change\n   = help: make {BROKEN} pass on its own, with no mutant in, or leave \
                 it out under exclude-tests: in mutastic.yaml with its reason; then run the \
                 mutant again\n\n   reproduce  mutastic run --only=m00000001 here\n"
            )),
            "{full}"
        );
        assert!(
            full.contains("\n Not covered (no test reaches these lines, or only a flaky one does)"),
            "{full}"
        );
        assert_eq!(
            full.matches("○ src/lib.txt:2 total() (1 mutant)").count(),
            1,
            "{full}"
        );
        assert!(
            full.contains("   = mutant  - return 0;\n             + return 1;\n   = operator  mutastic/return-value\n"),
            "{full}"
        );
        assert!(!full.contains("· m00000002"), "{full}");
        assert!(!agent.contains("not covered m00000002:"), "{agent}");
        let classic = super::super::render(&both, Format::Full, style(Vocabulary::Classic));
        assert!(
            classic
                .contains("\n No coverage (only tests that fail without the mutant reach these)"),
            "{classic}"
        );

        let jsonl = super::super::render(&both, Format::Jsonl, plain);
        let events: Vec<serde_json::Value> = jsonl
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .filter(|event: &serde_json::Value| event["reason"] == "mutant-finished")
            .collect();
        assert_eq!(events[0]["statusReason"], ONLY_FAILING, "{jsonl}");
        assert_eq!(events[0]["rendered"], card("not covered"), "{jsonl}");
        assert_eq!(
            events[0]["coveredOnlyBy"],
            serde_json::json!([BROKEN]),
            "{jsonl}"
        );
        assert!(events[1].get("coveredOnlyBy").is_none(), "{jsonl}");
        assert!(events[1].get("statusReason").is_none(), "{jsonl}");
        assert!(events[1].get("rendered").is_none(), "{jsonl}");

        let files = super::super::files::json(&both).to_string();
        assert!(
            files.contains(&format!("\"statusReason\":\"{ONLY_FAILING}\"")),
            "{files}"
        );
        assert!(
            files.contains("\"statusReason\":\"no test reaches this line\""),
            "{files}"
        );

        assert_eq!(
            super::super::only_flaky(&both.likely_flaky, "m00000001", &both.results[0]).as_deref(),
            Some("a::fails_alone fails even without the mutant, so nothing could catch the change")
        );
        assert!(help(&both.results[0]).is_some());
        assert_eq!(help(&both.results[1]), None);
        // The reason is a not-covered mutant's only.
        let mut caught = uncovered(0, true);
        caught.status = Status::Killed;
        assert!(!is_only_failing(&caught));
    }

    /// With none that only failing tests reached, no card and no heading for them; and a caught
    /// mutant is in neither list.
    #[test]
    fn with_none_there_is_no_card() {
        let mut caught = uncovered(0, false);
        caught.status = Status::Killed;
        caught.killed_by = Some("a::good".to_string());
        let plain = style(Vocabulary::Plain);
        let none = report(vec![caught.clone(), uncovered(1, false)], false);
        let full = super::super::render(&none, Format::Full, plain);
        assert!(!full.contains("only tests that fail"), "{full}");
        assert!(
            full.contains("○ src/lib.txt:2 total() (1 mutant)"),
            "{full}"
        );
        caught.mutant = 1;
        let carded = report(vec![uncovered(0, true), caught], false);
        let agent = super::super::render(&carded, Format::Agent, plain);
        assert!(!agent.contains("no test reaches these lines"), "{agent}");
    }

    /// Asked for by id, its fate says why, with its card; `explain` gives what to do as its help.
    #[test]
    fn asked_for_by_id_it_says_why_and_what_to_do() {
        let one = report(vec![uncovered(0, true)], true);
        let plain = style(Vocabulary::Plain);
        let agent = super::super::render(&one, Format::Agent, plain);
        assert!(
            agent.starts_with(
                "mutastic: m00000001 isn't covered: a::fails_alone fails even without the \
                 mutant, so nothing could catch the change\n"
            ),
            "{agent}"
        );
        assert!(agent.contains(&card("not covered")), "{agent}");
        let explained = super::super::explained(&one, None, plain);
        assert!(
            explained.contains(
                " [○ NOT COVERED] covered only by a test that fails without the mutant\n"
            ),
            "{explained}"
        );
        assert!(
            explained.contains(&format!(
                "   = note: {BROKEN} fails even without the mutant, so nothing could catch the \
                 change\n"
            )),
            "{explained}"
        );
        assert!(
            explained.contains(&format!(
                "   = help: make {BROKEN} pass on its own, with no mutant in, or leave it out \
                 under exclude-tests: in mutastic.yaml with its reason; then run the mutant \
                 again\n"
            )),
            "{explained}"
        );
        let plain_one = report(vec![uncovered(0, false)], true);
        let explained = super::super::explained(&plain_one, None, plain);
        assert!(!explained.contains("help:"), "{explained}");
        assert!(
            explained.contains(
                " [○ NOT COVERED] only a::fails_alone and b::not_repeated reached it, and they're \
                 likely flaky: they were left out\n"
            ),
            "{explained}"
        );
        assert!(!super::super::render(&plain_one, Format::Agent, plain).contains("<<mutastic-data"));
    }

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
            what_to_do(&one, Reader::Person),
            "make a::x pass on its own, with no mutant in, or leave it out under `exclude-tests:` \
             in mutastic.yaml with its reason; then run the mutant again"
        );
        assert_eq!(
            what_to_do(&two, Reader::Agent),
            "make a::x and b::y pass on their own, with no mutant in, or propose leaving them out \
             under `exclude-tests:` in mutastic.yaml with its reason, for the person to decide; \
             then run the mutant again"
        );
        assert_eq!(
            done_when(&one),
            "a::x passes on its own, with no mutant in, and the mutant is caught or listed as \
             missed"
        );
        assert_eq!(
            done_when(&two),
            "a::x and b::y pass on their own, with no mutant in, and the mutant is caught or \
             listed as missed"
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
            what_to_do(&[], Reader::Person),
            "make the tests that reach it pass on their own, with no mutant in, or leave them out \
             under `exclude-tests:` in mutastic.yaml with its reason; then run the mutant again"
        );
        assert_eq!(capitalized("no coverage"), "No coverage");
        assert_eq!(capitalized(""), "");
    }
}
