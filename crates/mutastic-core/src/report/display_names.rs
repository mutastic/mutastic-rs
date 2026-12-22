//! A test that caught a mutant is named beside the name its code gives it to be shown by
//! (decision 83): ` ("…")` after the test in the text formats, as the edition's language writes a
//! string literal, and `caughtByDisplayName`, as the code gives it, in the events and
//! `mutation.json`.

use serde_json::Value;

use super::only_failing::tests::{report, style, uncovered};
use super::{
    explained, explained_jsonl, render, said_display_name, Format, LastRun, Plain, Vocabulary,
};
use crate::run::{MutantResult, Report};
use crate::status::Status;

/// What `@Test("…")` names the catcher: a right-to-left override in it, which a line must show as
/// an escape, and a quote.
const SHOWN: &str = "big \"orders\" \u{202e}pay less";

/// As a Rust string literal shows it.
const LITERAL: &str = "(\"big \\\"orders\\\" \\u{202e}pay less\")";

/// `m00000001`, caught by `pricing::big_orders`, named `name` by its code when there's one.
fn caught(name: Option<&str>) -> MutantResult {
    MutantResult {
        status: Status::Killed,
        covered_by: vec!["pricing::big_orders".to_string()],
        killed_by: Some("pricing::big_orders".to_string()),
        killed_by_display_name: name.map(str::to_string),
        killed_with: Some("assertion".to_string()),
        tests_run: 1,
        ..uncovered(0, false)
    }
}

/// A run of `m00000001` alone, as `run --only` makes one.
fn only(name: Option<&str>) -> Report<Plain> {
    report(vec![caught(name)], true)
}

fn events(report: &Report<Plain>) -> Vec<Value> {
    render(report, Format::Jsonl, style(Vocabulary::Plain))
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn finished(report: &Report<Plain>) -> Value {
    events(report)
        .into_iter()
        .find(|event| event["reason"] == "mutant-finished")
        .unwrap()
}

#[test]
fn a_display_name_is_a_string_literal_and_a_blank_one_is_none() {
    assert_eq!(
        said_display_name::<Plain>(Some(SHOWN)),
        format!(" {LITERAL}")
    );
    assert_eq!(
        said_display_name::<Plain>(Some("a\\b\n\t\r\0\u{1b}")),
        " (\"a\\\\b\\n\\t\\r\\0\\u{1b}\")"
    );
    assert_eq!(said_display_name::<Plain>(Some(" \t")), "");
    assert_eq!(said_display_name::<Plain>(None), "");
    let long = "x".repeat(tastic_output::untrusted::LONGEST + 5);
    assert!(said_display_name::<Plain>(Some(&long)).ends_with("…(5 more chars)\")"));
}

#[test]
fn the_text_formats_name_the_catcher_beside_its_display_name() {
    let plain = style(Vocabulary::Plain);
    for format in [Format::Agent, Format::Full] {
        let text = render(&only(Some(SHOWN)), format, plain);
        assert!(
            text.contains(&format!("pricing::big_orders {LITERAL}")),
            "{text}"
        );
    }
    let text = render(&only(None), Format::Agent, plain);
    assert!(text.contains("pricing::big_orders"), "{text}");
    assert!(!text.contains("pricing::big_orders ("), "{text}");
}

#[test]
fn verify_names_the_catcher_beside_its_display_name() {
    let report = only(Some(SHOWN));
    let said = crate::verify::fate(&report.results[0], &report);
    assert!(
        said.contains(&format!("is caught by pricing::big_orders {LITERAL}")),
        "{said}"
    );
}

#[test]
fn the_events_carry_it_after_caught_by_as_the_code_gives_it() {
    let event = finished(&only(Some(SHOWN)));
    assert_eq!(event["caughtByDisplayName"], SHOWN);
    let keys: Vec<&String> = event.as_object().unwrap().keys().collect();
    let at = |key: &str| keys.iter().position(|k| *k == key).unwrap();
    assert_eq!(at("caughtByDisplayName"), at("caughtBy") + 1, "{event}");
    assert!(finished(&only(None)).get("caughtByDisplayName").is_none());
}

#[test]
fn a_share_reads_it_back() {
    let event = finished(&only(Some(SHOWN)));
    let result = crate::shares::result_of(0, &event).unwrap();
    assert_eq!(result.killed_by_display_name.as_deref(), Some(SHOWN));
}

#[test]
fn mutation_json_names_it_beside_the_test_and_in_its_mutastic() {
    let json = super::files::json(&only(Some(SHOWN)));
    let mutant = json["files"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|file| file["mutants"].as_array().unwrap())
        .next()
        .unwrap();
    assert_eq!(mutant["mutastic"]["caughtByDisplayName"], SHOWN);
    assert_eq!(mutant["killedBy"][0], "pricing::big_orders");
    let test = json["testFiles"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|file| file["tests"].as_array().unwrap())
        .find(|test| test["id"] == "pricing::big_orders")
        .unwrap();
    assert_eq!(test["name"], format!("big_orders {LITERAL}"));
}

#[test]
fn explain_names_it_in_its_last_run() {
    let last = || LastRun {
        status: "Killed".to_string(),
        caught_by: Some("pricing::big_orders".to_string()),
        caught_by_display_name: Some(SHOWN.to_string()),
    };
    let one = report(vec![uncovered(0, false)], true);
    let text = explained(&one, Some(last()), style(Vocabulary::Plain));
    assert!(
        text.contains(&format!("caught by pricing::big_orders {LITERAL}")),
        "{text}"
    );
    let event: Value = explained_jsonl(&one, Some(last()))
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|event| event["reason"] == "mutant-explained")
        .unwrap();
    assert_eq!(event["lastRun"]["caughtByDisplayName"], SHOWN);
}
