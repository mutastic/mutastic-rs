//! `.mutastic/ignores.yaml`: the mutants a project has decided not to test, written by `mutastic
//! ignore` and committed, so each decision is a diff someone reviews; and
//! `.mutastic/proposals.yaml`, the ignores proposed, by a coding agent mostly, waiting for a person.
//! The same files, in the same shape, as the Java edition's:
//!
//! ```yaml
//! ignores:
//!   - id: m855c8e3c
//!     at: 'pricing::Pricing::discount, line 26'
//!     change: '`>=` becomes `>`'
//!     code: 'if total >= 100 {'
//!     reason: 'totals are rounded to tens here'
//!     kind: unreachable
//! ```
//!
//! `at` and `change` are for the reader; `code` is the line the decision was made on, and once that
//! line changes, the decision no longer holds and the mutant runs again.

use std::path::{Path, PathBuf};

use crate::failure::{Code, Failure};

/// The sorts of decision, as the Java edition has them: the change can't be told apart, its case
/// can't happen in practice, it only feeds logs or metrics, the code is on its way out, or the risk
/// is accepted.
pub const KINDS: &[&str] = &[
    "equivalent",
    "unreachable",
    "telemetry",
    "deprecated",
    "accepted-risk",
];

/// The ignores, from the project's directory.
pub const FILE: &str = ".mutastic/ignores.yaml";
/// The ignores proposed and waiting for a person, from the project's directory.
pub const PROPOSALS: &str = ".mutastic/proposals.yaml";

const HEADER: &[&str] = &[
    "# Mutants this project has decided not to test, written by `mutastic ignore`. Commit it:",
    "# each entry is a decision to review. One whose code has changed no longer holds; remove",
    "# those with `mutastic ignore --prune`.",
    "ignores:",
];

const PROPOSALS_HEADER: &[&str] = &[
    "# Ignores proposed and waiting for a person, written by `mutastic ignore --propose`: until",
    "# one is accepted (`mutastic ignore --accept ID`), its mutant still counts as missed.",
    "proposals:",
];

/// One decision, with what a reader needs to review it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The mutant's id: `m855c8e3c`.
    pub id: String,
    /// Where it is, for the reader: `pricing::Pricing::discount, line 26`.
    pub at: String,
    /// What it changes, for the reader: `` `>=` becomes `>` ``.
    pub change: String,
    /// The line the decision was made on: once it changes, the decision no longer holds.
    pub code: String,
    /// Why the mutant isn't tested.
    pub reason: String,
    /// The sort of decision, see [`KINDS`]: empty when none was given.
    pub kind: String,
}

impl Entry {
    /// `user: unreachable: totals are rounded (ignored)`: the skip reason its mutant gets.
    pub fn skip_reason(&self) -> String {
        let kind = if self.kind.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.kind)
        };
        format!("user: {kind}{} (ignored)", self.reason)
    }

    /// Whether the decision still holds for the line as it is now.
    pub fn holds_for(&self, line: &str) -> bool {
        self.code == line.trim()
    }
}

/// The ignores in `dir`'s `.mutastic/ignores.yaml`, none without one: one it can't read is a
/// configuration error.
pub fn read(dir: &Path) -> Result<Vec<Entry>, Failure> {
    read_file(&dir.join(FILE), FILE).map_err(|error| Code::Config.with(error))
}

/// The proposals in `dir`'s `.mutastic/proposals.yaml`, none without one: one it can't read is a
/// configuration error.
pub fn proposed(dir: &Path) -> Result<Vec<Entry>, Failure> {
    read_file(&dir.join(PROPOSALS), PROPOSALS).map_err(|error| Code::Config.with(error))
}

/// Writes the ignores: a file it can't write is the system's error.
pub fn write(dir: &Path, entries: &[Entry]) -> Result<(), Failure> {
    write_file(&dir.join(FILE), entries, HEADER).map_err(crate::failure::disk)
}

/// Writes the proposals; with none waiting, there's no file, and nothing to commit.
pub fn propose(dir: &Path, entries: &[Entry]) -> Result<(), Failure> {
    let file = dir.join(PROPOSALS);
    if entries.is_empty() {
        if file.exists() {
            std::fs::remove_file(&file)
                .map_err(|error| crate::failure::disk(format!("{PROPOSALS}: {error}")))?;
        }
        return Ok(());
    }
    write_file(&file, entries, PROPOSALS_HEADER).map_err(crate::failure::disk)
}

fn read_file(file: &PathBuf, name: &str) -> Result<Vec<Entry>, String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Ok(Vec::new());
    };
    parse(&text, name)
}

/// The entries of an ignores or proposals file's `text`; `name` is how an error names the file.
pub fn parse(text: &str, name: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut fields: Vec<(String, String)> = Vec::new();
    // The line the entry being read starts on.
    let mut starts = 0;
    for (index, raw) in text.lines().enumerate() {
        let mut line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line == "ignores:" || line == "proposals:" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            add(&mut entries, std::mem::take(&mut fields), name, starts)?;
            line = rest;
        }
        if fields.is_empty() {
            starts = index + 1;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(format!(
                "{name} line {}: can't read `{}`; each line is a `key: value`, as `reason: only logs`",
                index + 1,
                raw.trim()
            ));
        };
        fields.push((key.trim().to_string(), unquoted(value.trim())));
    }
    add(&mut entries, fields, name, starts)?;
    Ok(entries)
}

/// The keys an entry has.
const KEYS: &[&str] = &["id", "code", "reason", "kind", "at", "change"];

fn add(
    entries: &mut Vec<Entry>,
    fields: Vec<(String, String)>,
    name: &str,
    line: usize,
) -> Result<(), String> {
    if fields.is_empty() {
        return Ok(());
    }
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value.clone())
    };
    let (Some(id), Some(reason)) = (get("id"), get("reason")) else {
        let missing = if get("id").is_none() { "id" } else { "reason" };
        // A key of it close to the one missing, as the Java edition says it: `resaon:`.
        let close = fields
            .iter()
            .map(|(key, _)| key.as_str())
            .filter(|key| !KEYS.contains(key))
            .find(|key| crate::similar::closest(key, KEYS.iter().copied()) == Some(missing))
            .map_or(String::new(), |key| {
                format!(". It has {key}:, close to {missing}:.")
            });
        return Err(format!(
            "{name} line {line}: the entry has no {missing}: every entry needs an id and a reason{close}"
        ));
    };
    entries.push(Entry {
        id,
        at: get("at").unwrap_or_default(),
        change: get("change").unwrap_or_default(),
        code: get("code").unwrap_or_default(),
        reason,
        kind: get("kind").unwrap_or_default(),
    });
    Ok(())
}

fn write_file(file: &Path, entries: &[Entry], header: &[&str]) -> Result<(), String> {
    let mut lines: Vec<String> = header.iter().map(|line| line.to_string()).collect();
    for entry in entries {
        lines.push(format!("  - id: {}", entry.id));
        lines.push(format!("    at: {}", quoted(&entry.at)));
        lines.push(format!("    change: {}", quoted(&entry.change)));
        lines.push(format!("    code: {}", quoted(&entry.code)));
        lines.push(format!("    reason: {}", quoted(&entry.reason)));
        if !entry.kind.is_empty() {
            lines.push(format!("    kind: {}", entry.kind));
        }
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(file, lines.join("\n") + "\n")
        .map_err(|error| format!("couldn't write {}: {error}", file.display()))
}

/// In single quotes, as YAML has them: a quote inside is doubled.
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn unquoted(value: &str) -> String {
    if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
        value[1..value.len() - 1].replace("''", "'")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_written_and_read_back_as_the_java_edition_writes_them() {
        let dir = std::env::temp_dir().join(format!("mutastic-ignores-{}", std::process::id()));
        let entry = Entry {
            id: "m855c8e3c".into(),
            at: "pricing::Pricing::discount, line 26".into(),
            change: "`>=` becomes `>`".into(),
            code: "if total >= 100 {".into(),
            reason: "totals can't be 100: it's the shop's".into(),
            kind: "unreachable".into(),
        };
        write(&dir, std::slice::from_ref(&entry)).unwrap();
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(
            text.ends_with(
                "ignores:\n  - id: m855c8e3c\n    at: 'pricing::Pricing::discount, line 26'\n    \
                 change: '`>=` becomes `>`'\n    code: 'if total >= 100 {'\n    \
                 reason: 'totals can''t be 100: it''s the shop''s'\n    kind: unreachable\n"
            ),
            "{text}"
        );
        assert_eq!(read(&dir).unwrap(), vec![entry.clone()]);
        assert_eq!(
            entry.skip_reason(),
            "user: unreachable: totals can't be 100: it's the shop's (ignored)"
        );
        assert!(entry.holds_for("    if total >= 100 {  "));
        assert!(!entry.holds_for("if total > 100 {"));
        propose(&dir, &[]).unwrap();
        assert!(proposed(&dir).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_entry_it_cant_read_is_named_by_its_line() {
        let text = "ignores:\n  - id: m855c8e3c\n    reason: r\n  - id: m95f96847\n    at: x\n";
        assert_eq!(
            parse(text, FILE).unwrap_err(),
            ".mutastic/ignores.yaml line 4: the entry has no reason: every entry needs an id and \
             a reason"
        );
        assert_eq!(
            parse("ignores:\n  - id: m855c8e3c\n    garbage\n", FILE).unwrap_err(),
            ".mutastic/ignores.yaml line 3: can't read `garbage`; each line is a `key: value`, as \
             `reason: only logs`"
        );
        assert_eq!(
            parse("ignores:\n  - id: m855c8e3c\n    resaon: r\n", FILE).unwrap_err(),
            ".mutastic/ignores.yaml line 2: the entry has no reason: every entry needs an id and \
             a reason. It has resaon:, close to reason:."
        );
    }
}
