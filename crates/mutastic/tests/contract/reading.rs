//! What the contract's unit tests, `tests/contract.rs`, and its end-to-end ones,
//! `tests/e2e/contract.rs`, both read: the newest of the pins, and whether a difference is this
//! edition's.

use std::collections::BTreeMap;

use regex::Regex;
use serde_json::Value;

pub const EDITION: &str = "rust";

/// The commit the contract is read at: the newest pin's, by where each sits on the Java
/// repository's main, the count of commits since the anchor `contract/source.json` names. A date
/// can't order them: the merge queue has landed commits there with dates out of order. Two pins at
/// one position are told apart by date, as a pull request's head and a commit of main can be. A
/// pin that isn't a full commit, a UTC date and a position fails, as do two commits pinned at one
/// position and date, naming the files.
pub fn newest(pins: &BTreeMap<String, String>) -> Result<String, String> {
    let full_commit = Regex::new("^[0-9a-f]{40}$").unwrap();
    let utc_date = Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$").unwrap();
    let mut placed: BTreeMap<(u64, String), (String, String)> = BTreeMap::new();
    for (name, text) in pins {
        let pin: Value = serde_json::from_str(text)
            .map_err(|error| format!("contract/pins/{name} isn't JSON: {error}"))?;
        let commit = pin["commit"].as_str().unwrap_or_default();
        let date = pin["date"].as_str().unwrap_or_default();
        let Some(position) = pin["position"].as_u64() else {
            return Err(format!(
                "contract/pins/{name} needs a position, the commits since the anchor on mutastic \
                 main: just pin-contract <slug> (sh scripts/pin-contract.sh <slug>) writes one"
            ));
        };
        if !full_commit.is_match(commit) || !utc_date.is_match(date) {
            return Err(format!(
                "contract/pins/{name} needs a commit of 40 hex digits and a date like \
                 2026-11-20T10:30:52Z: just pin-contract <slug> (sh scripts/pin-contract.sh \
                 <slug>) writes one"
            ));
        }
        let place = (position, date.to_string());
        let apart = placed
            .get(&place)
            .filter(|(_, earlier)| earlier != commit)
            .map(|(other, _)| other);
        if let Some(other) = apart {
            return Err(format!(
                "contract/pins/{other} and contract/pins/{name} pin different commits at position \
                 {position} and {date}: one of them is wrong"
            ));
        }
        placed.insert(place, (name.clone(), commit.to_string()));
    }
    placed
        .into_values()
        .next_back()
        .map(|(_, commit)| commit)
        .ok_or_else(|| {
            "contract/pins has no pin: just pin-contract <slug> \
             (sh scripts/pin-contract.sh <slug>) adds one"
                .to_string()
        })
}

/// Whether this edition claims `difference`: a slot (`each`), or a deviation that names it and
/// that it hasn't marked `implemented`. One it has implemented is gone for it, as if it didn't
/// name it, while the entry waits for the other editions.
pub fn claims(difference: &Value) -> bool {
    difference["each"].as_bool().unwrap_or(false)
        || (difference["editions"].get(EDITION).is_some()
            && !difference["editions"][EDITION]["implemented"]
                .as_bool()
                .unwrap_or(false))
}
