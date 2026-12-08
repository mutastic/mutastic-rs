//! The editions' contract's pins, and which of its differences are this edition's, checked
//! without fetching the contract or running mutastic: the rest of the contract's checks are
//! `tests/e2e/contract.rs`.
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::collections::BTreeMap;

use serde_json::Value;

#[path = "contract/reading.rs"]
mod reading;
use reading::{claims, newest};

#[test]
fn a_deviation_this_edition_implemented_is_no_longer_its_own() {
    let deviation = |rust: Value| serde_json::json!({"editions": {"rust": rust, "swift": {}}});
    assert!(claims(&deviation(serde_json::json!({"kind": "pending"}))));
    assert!(claims(&deviation(
        serde_json::json!({"kind": "pending", "implemented": false})
    )));
    assert!(!claims(&deviation(
        serde_json::json!({"kind": "pending", "implemented": true})
    )));
    assert!(!claims(&serde_json::json!({"editions": {"swift": {}}})));
    assert!(claims(&serde_json::json!({"each": true})));
}

fn pin(commit: char, position: u64, date: &str) -> String {
    let commit = commit.to_string().repeat(40);
    format!(r#"{{"commit": "{commit}", "date": "{date}", "position": {position}}}"#)
}

fn pin_files(pins: &[(&str, String)]) -> BTreeMap<String, String> {
    pins.iter()
        .map(|(name, text)| ((*name).to_string(), text.clone()))
        .collect()
}

#[test]
fn the_newest_pin_is_the_furthest_along_main_whatever_its_file_or_date() {
    // As the merge queue has landed them: the later commit of main with the earlier date.
    let pins = pin_files(&[
        (
            "a-earlier-on-main.json",
            pin('a', 7, "2026-11-20T10:08:16Z"),
        ),
        ("z-later-on-main.json", pin('b', 8, "2026-11-20T08:53:38Z")),
    ]);
    assert_eq!(newest(&pins), Ok("b".repeat(40)));
}

#[test]
fn pins_at_one_position_are_told_apart_by_date() {
    let pins = pin_files(&[
        ("a-head.json", pin('a', 9, "2026-11-20T10:30:52Z")),
        ("main.json", pin('b', 9, "2026-11-19T23:59:59Z")),
    ]);
    assert_eq!(newest(&pins), Ok("a".repeat(40)));
}

#[test]
fn a_pin_without_a_full_commit_a_utc_date_and_a_position_fails_by_name() {
    for text in [
        r#"{"commit": "8648020", "date": "2026-11-20T10:30:52Z", "position": 1}"#.to_string(),
        pin('a', 1, "2026-11-20"),
        pin('a', 1, "2026-11-20T10:30:52+01:00"),
        format!(
            r#"{{"commit": "{}", "date": "2026-11-20T10:30:52Z"}}"#,
            "a".repeat(40)
        ),
        format!(
            r#"{{"commit": "{}", "date": "2026-11-20T10:30:52Z", "position": -1}}"#,
            "a".repeat(40)
        ),
    ] {
        let problem = newest(&pin_files(&[("short.json", text)])).unwrap_err();
        assert!(
            problem.starts_with("contract/pins/short.json needs"),
            "{problem}"
        );
    }
    assert!(newest(&BTreeMap::new()).unwrap_err().contains("has no pin"));
}

#[test]
fn two_commits_at_one_position_and_date_fail_and_one_commit_pinned_twice_passes() {
    let date = "2026-11-20T10:30:52Z";
    let apart = pin_files(&[
        ("one.json", pin('a', 3, date)),
        ("two.json", pin('b', 3, date)),
    ]);
    let problem = newest(&apart).unwrap_err();
    assert!(
        problem.contains("one.json") && problem.contains("two.json"),
        "{problem}"
    );
    let same = pin_files(&[
        ("one.json", pin('a', 3, date)),
        ("two.json", pin('a', 3, date)),
    ]);
    assert_eq!(newest(&same), Ok("a".repeat(40)));
}
