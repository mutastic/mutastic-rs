//! The run as SARIF 2.1.0, as the Java edition writes it, which code scanning reads: GitHub's
//! alerts on a pull request's lines, Azure DevOps, and SARIF viewers in an editor.
//!
//! One rule per operator that made a result, and one result per missed or not-covered mutant: a
//! missed one a warning, as a test runs the code and doesn't check it, a not-covered one a note.
//! Each result's `partialFingerprints` carries the mutant's id, which stays the same when code
//! above it moves, so an alert follows its mutant. A result never has a `fixes` entry: the fix is
//! a test, never a change to the code.
//!
//! Paths are relative to the git repository the workspace is in, as code scanning resolves them
//! against the repository's root, or to the workspace where there's no repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::Reporting;
use super::{Status, View};
use crate::run::{MutantResult, Report};

/// The SARIF 2.1.0 schema the document names.
pub const SCHEMA: &str = "https://json.schemastore.org/sarif-2.1.0.json";

/// The key the mutant's id goes under in `partialFingerprints`.
pub const FINGERPRINT: &str = "mutasticId/v1";

/// The run as a SARIF document: a rule per operator that made a result, a result per missed or
/// not-covered mutant.
pub fn document<E: Reporting>(report: &Report<E>) -> Value {
    let view = View::of(report, false);
    let flagged: Vec<&MutantResult> = report
        .results
        .iter()
        .filter(|result| matches!(result.status, Status::Survived | Status::NoCoverage))
        .collect();
    let rules: BTreeMap<&str, Value> = flagged
        .iter()
        .map(|result| {
            let operator = view.mutant(result).operator;
            (operator, rule::<E>(operator))
        })
        .collect();
    let rule_ids: Vec<&str> = rules.keys().copied().collect();
    let base = repository(&report.project.workspace);
    let results: Vec<Value> = flagged
        .iter()
        .map(|result| {
            let operator = view.mutant(result).operator;
            let index = rule_ids
                .iter()
                .position(|id| *id == operator)
                .unwrap_or_default();
            result_entry(&view, result, index, base.as_deref())
        })
        .collect();
    let root = base.unwrap_or_else(|| report.project.workspace.clone());
    json!({
        "$schema": SCHEMA,
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "mutastic",
                "version": E::VERSION,
                "informationUri": "https://docs.mutastic.io",
                "rules": rules.into_values().collect::<Vec<_>>(),
            }},
            "originalUriBaseIds": { "%SRCROOT%": { "uri": directory_uri(&root) } },
            "results": results,
        }],
    })
}

/// An operator as a rule: what it changes, from a rules file's own explanation or, for mutastic's
/// own, its section in the docs, whose first sentence is the short description; and for mutastic's
/// own, as help and `helpUri`, that section,
/// `https://docs.mutastic.io/rust/operators/conditions/#boundary`, with how to write the test that
/// catches it.
fn rule<E: Reporting>(operator: &str) -> Value {
    let explained = E::explanation(operator)
        .unwrap_or_else(|| format!("A mutant of {operator} that no test catches."));
    rule_of(operator, &explained, E::operator_url(operator))
}

/// A rule from what it says. Each `text` is plain, as code scanning shows it as it is, and a
/// `markdown` beside it keeps the code marked where a viewer renders one. The short description
/// has no `markdown`, as Jenkins' Warnings NG takes one before the text and shows it unrendered.
/// The help adds to the description, never says it again: an operator with no section in the
/// docs has none.
fn rule_of(operator: &str, explained: &str, url: Option<String>) -> Value {
    let plain = crate::words::plain;
    let mut rule = serde_json::Map::new();
    rule.insert("id".into(), json!(operator));
    rule.insert(
        "shortDescription".into(),
        json!({ "text": plain(super::first_sentence(explained)) }),
    );
    rule.insert(
        "fullDescription".into(),
        json!({ "text": plain(explained), "markdown": explained }),
    );
    if let Some(url) = url {
        rule.insert(
            "help".into(),
            json!({
                "text": format!("How to write the test that catches it: {url}"),
                "markdown": format!("[How to write the test that catches it]({url})"),
            }),
        );
        rule.insert("helpUri".into(), json!(url));
    }
    rule.insert("defaultConfiguration".into(), json!({ "level": "warning" }));
    let tags = json!({ "tags": ["mutation-testing", "tests"] });
    rule.insert("properties".into(), tags);
    Value::Object(rule)
}

fn result_entry<E: Reporting>(
    view: &View<E>,
    result: &MutantResult,
    rule_index: usize,
    base: Option<&Path>,
) -> Value {
    let mutant = view.mutant(result);
    let advice = view.advice(result);
    let text = view.text(mutant);
    let (range, _) = mutant.claim();
    let start = super::files::position(text, range.start);
    let end = super::files::position(text, range.end);
    let mut region = json!({ "startLine": start["line"], "startColumn": start["column"] });
    if end["line"] == start["line"] {
        region["endColumn"] = end["column"].clone();
    } else {
        region["endLine"] = end["line"].clone();
        region["endColumn"] = end["column"].clone();
    }
    let uri = from_base(&view.project.workspace, &mutant.file, base);
    json!({
        "ruleId": mutant.operator,
        "ruleIndex": rule_index,
        "level": if result.status == Status::Survived { "warning" } else { "note" },
        // The card's headline, plain. No `markdown`: Jenkins' Warnings NG takes it before the
        // text and shows its backticks, and code scanning reads only the text.
        "message": { "text": crate::words::plain(&advice.headline) },
        "locations": [{ "physicalLocation": {
            "artifactLocation": { "uri": uri, "uriBaseId": "%SRCROOT%" },
            "region": region,
        }}],
        "partialFingerprints": { FINGERPRINT: mutant.id },
        "properties": {
            "id": mutant.id,
            "status": result.status.schema_name(),
            "change": advice.change,
        },
    })
}

/// `src/lib.rs`, relative to the workspace, as it's relative to the base: the repository's root,
/// where the workspace may be a folder down.
pub(super) fn from_base(workspace: &Path, file: &Path, base: Option<&Path>) -> String {
    let whole = workspace.join(file);
    let relative = base
        .and_then(|base| whole.strip_prefix(base).ok())
        .unwrap_or(file);
    crate::project::slashed(relative).replace('\\', "/")
}

/// The git repository the workspace is in: the nearest directory, from the workspace up, with a
/// `.git` in it.
pub(super) fn repository(workspace: &Path) -> Option<PathBuf> {
    workspace
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_path_buf)
}

/// `file:///code/shop/`: a directory as a URI, ending in `/`, as a base must.
fn directory_uri(dir: &Path) -> String {
    let path = crate::project::slashed(dir).replace('\\', "/");
    let path = if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };
    if path.ends_with('/') {
        format!("file://{path}")
    } else {
        format!("file://{path}/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDARY: &str = "https://docs.mutastic.io/rust/operators/conditions/#boundary";

    /// The descriptions say what the operator does, plain as text, and the help links its
    /// section in the docs, never the description again.
    #[test]
    fn a_rule_describes_its_operator_and_links_the_test_that_catches_it() {
        let rule = rule_of(
            "mutastic/boundary",
            "`<` becomes `<=`. It finds the off-by-one.",
            Some(BOUNDARY.into()),
        );
        assert_eq!(rule["id"], "mutastic/boundary");
        assert_eq!(
            rule["shortDescription"],
            json!({ "text": "< becomes <=." }),
            "no markdown, which Warnings NG would show unrendered"
        );
        assert_eq!(
            rule["fullDescription"],
            json!({
                "text": "< becomes <=. It finds the off-by-one.",
                "markdown": "`<` becomes `<=`. It finds the off-by-one.",
            })
        );
        assert_eq!(
            rule["help"],
            json!({
                "text": format!("How to write the test that catches it: {BOUNDARY}"),
                "markdown": format!("[How to write the test that catches it]({BOUNDARY})"),
            })
        );
        assert_eq!(rule["helpUri"], BOUNDARY);
        assert_eq!(rule["defaultConfiguration"]["level"], "warning");
        assert_eq!(
            rule["properties"]["tags"],
            json!(["mutation-testing", "tests"])
        );
    }

    /// A rules file's operator has no section in the docs, so no help to repeat its description
    /// with, and no `helpUri`.
    #[test]
    fn a_rule_with_no_section_has_no_help() {
        let own = rule_of("acme/remove-trim", "Drops a `trim()`. Then more.", None);
        assert!(own.get("help").is_none(), "{own}");
        assert!(own.get("helpUri").is_none(), "{own}");
        assert_eq!(own["shortDescription"]["text"], "Drops a trim().");
    }
}
