//! `cargo xtask tiers`: the unit tier holds only unit tests.
//!
//! A unit test starts no process, opens no connection, never sleeps or waits on the clock, and
//! writes only under a temporary directory or the build directory. Every other test is an
//! integration test, and goes in its crate's one end-to-end test crate, `tests/e2e/main.rs`, or a
//! `mod e2e` beside the private items or the tests of its own binary it needs; `rules` has the
//! closed list of the other exceptions, each with its reason. Size decides, not intent: a test that
//! calls a helper that starts a process is an integration test. So this reads every test, and the
//! functions it calls in the workspace's own crates, and fails on each unit test that can reach a
//! banned call, with the way there, and on each end-to-end test that can't.

mod facts;
mod graph;
mod index;
mod modules;
mod paths;
mod rules;
mod workspace;

use std::fmt::Write as _;
use std::path::Path;

use graph::Edge;
use index::Function;

/// Checks the workspace at `root`, and returns the report of each test in the wrong tier: a unit
/// test that can reach a banned call, or an end-to-end test that can't.
pub fn check(root: &Path) -> Result<Checked, String> {
    let read = read(workspace::packages(root)?)?;
    let mut reports = checked(root, &read);
    reports.extend(blessing_in_tiers(root, &read));
    Ok(Checked {
        reports,
        parked: parked(root, &read),
    })
}

/// What a check found: the tests in the wrong tier, and the `#[ignore]`d tests nothing runs.
pub struct Checked {
    pub reports: Vec<String>,
    pub parked: Vec<String>,
}

/// The report of each test in the wrong tier, of a workspace read.
fn checked(root: &Path, read: &Read) -> Vec<String> {
    let skips = skips_of(read);
    read.functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.test)
        .filter_map(|(index, _)| verdict(root, read, &skips, index))
        .collect()
}

/// The names the unit tier skips beside `e2e::`, and the end-to-end tier runs: the integration
/// tests of the packages whose tests' names are kept where they are.
pub fn skips(root: &Path) -> Result<Vec<String>, String> {
    Ok(skips_of(&read(workspace::packages(root)?)?))
}

fn skips_of(read: &Read) -> Vec<String> {
    read.functions
        .iter()
        .enumerate()
        .filter(|(index, function)| {
            function.test && named_in_place(read, function) && read.next[*index].is_some()
        })
        .map(|(_, function)| function.qualified())
        .collect()
}

/// Whether a test is in a package whose tests keep their names where they are (`rules`).
fn named_in_place(read: &Read, function: &Function) -> bool {
    let package = read.package_of(function);
    read.named_in_place.iter().any(|named| named == package)
}

/// What's wrong with the test at `index`, if anything.
fn verdict(root: &Path, read: &Read, skips: &[String], index: usize) -> Option<String> {
    let function = &read.functions[index];
    let integration = read.next[index].is_some();
    let named = named_in_place(read, function) && integration;
    let says = |what: &str| {
        format!(
            "{}: {} ({}:{}) {what}\n",
            read.package_of(function),
            function.qualified(),
            shown(root, &function.file),
            function.line
        )
    };
    if let Some(reason) = &function.ignored {
        // Neither tier runs an `#[ignore]`d test: only `--ignored`, or an end-to-end test that runs
        // it again by name, in a process of its own, as a golden's case is. So it's held to no
        // tier, but it says why it's ignored, or is run again, so the rule hides no test.
        let rerun = rerun_by_end_to_end(read, function);
        return (reason.is_none() && !rerun).then(|| {
            says("is `#[ignore]`d without a reason, and no end-to-end test runs it again: say why, `#[ignore = \"…\"]`")
        });
    }
    let name = function.qualified();
    let skipped = skips.iter().find(|skip| name.contains(skip.as_str()));
    match (function.end_to_end || named, integration) {
        // The unit tier is run with `--skip e2e::` and the skips, each of which skips any test
        // whose name has it.
        (false, _) if name.contains(workspace::END_TO_END) => Some(says(
            "is a unit test with `e2e` in its name, which the unit tier's `--skip e2e::` would skip: rename it",
        )),
        (false, _) if skipped.is_some() => Some(says(&format!(
            "is a unit test whose name has `{}`, which the unit tier skips: rename it",
            skipped.map_or("", String::as_str)
        ))),
        (false, true) => Some(report(
            root,
            read.package_of(function),
            &read.functions,
            &read.next,
            index,
        )),
        (true, false) => Some(says(
            "is in the end-to-end tier, but reaches nothing a unit test may not do: move it to the unit tier",
        )),
        _ => None,
    }
}

/// Whether an end-to-end test, or a helper of one, names the test `ignored` in a string, as it
/// does to run it again alone: `child("follows::does_not_follow")`.
fn rerun_by_end_to_end(read: &Read, ignored: &Function) -> bool {
    let name = ignored.qualified();
    // The test by its whole name, or its name in its module, or a filter that picks it.
    let names = |string: &String| {
        *string == name || name.ends_with(&format!("::{string}")) || filters(string, &name)
    };
    read.functions.iter().enumerate().any(|(index, function)| {
        let end_to_end = function.end_to_end || read.next[index].is_some();
        let another = !std::ptr::eq(function, ignored);
        another && end_to_end && function.unit == ignored.unit && function.strings.iter().any(names)
    })
}

/// Whether a string, as libtest's filter, picks the test `name`: each of its parts around a
/// `format!`'s `{…}` is in the name, in order, the last of them in the test's own name, and one
/// long enough not to be there by chance, as `format!("asynchronous::{module}::totals")` picks
/// `asynchronous::workers::totals`.
fn filters(string: &str, name: &str) -> bool {
    let parts: Vec<&str> = string
        .split(['{', '}'])
        .step_by(2)
        .filter(|part| !part.is_empty())
        .collect();
    let mut rest = name;
    let in_order = parts.iter().all(|part| match rest.find(part) {
        Some(at) => {
            rest = &rest[at + part.len()..];
            true
        }
        None => false,
    });
    // The last part reaches into the test's own name, as `threads::alongside_` does
    // `threads::alongside_first`, not only its module's.
    let own = name.rsplit("::").next().unwrap_or(name);
    let into_own = parts
        .last()
        .and_then(|last| last.rsplit("::").next())
        .is_some_and(|tail| !tail.is_empty() && own.contains(tail));
    in_order && into_own && parts.iter().any(|part| part.len() >= MEANINGFUL)
}

/// How long a filter's part is before it picks a test on purpose, not by chance.
const MEANINGFUL: usize = 8;

/// The `#[ignore]`d tests that nothing runs: each has a reason, and no end-to-end test runs it
/// again, so it runs only when a person asks with `--ignored`. Each with its reason.
fn parked(root: &Path, read: &Read) -> Vec<String> {
    let parked = read.functions.iter().filter(|function| {
        function.test
            && matches!(function.ignored, Some(Some(_)))
            && !rerun_by_end_to_end(read, function)
    });
    parked
        .map(|function| {
            let reason = function.ignored.clone().flatten().unwrap_or_default();
            format!(
                "{}: {} ({}:{}): {reason}",
                read.package_of(function),
                function.qualified(),
                shown(root, &function.file),
                function.line
            )
        })
        .collect()
}

/// A report for each environment variable a test's bless mode reads that a tier's command sets:
/// a tier that set one would write into the sources.
fn blessing_in_tiers(root: &Path, read: &Read) -> Vec<String> {
    let justfile = std::fs::read_to_string(root.join("justfile")).unwrap_or_default();
    let tiers: String = TIER_RECIPES
        .iter()
        .flat_map(|recipe| recipe_text(&justfile, recipe))
        .collect();
    let variables: std::collections::BTreeSet<&String> = read
        .functions
        .iter()
        .flat_map(|function| &function.blessed_by)
        .collect();
    variables
        .into_iter()
        .filter(|variable| tiers.contains(variable.as_str()))
        .map(|variable| {
            format!(
                "justfile: a tier's recipe sets {variable}, which lets a test write into the sources: take it out\n"
            )
        })
        .collect()
}

/// The justfile's recipes that run a tier.
const TIER_RECIPES: [&str; 2] = ["test-unit", "test-e2e"];

/// A recipe's text in a justfile: the attributes and comments above it, its line and its body.
fn recipe_text<'a>(justfile: &'a str, recipe: &str) -> Option<&'a str> {
    let lines: Vec<&str> = justfile.lines().collect();
    let at = lines.iter().position(|line| {
        line.starts_with(&format!("{recipe} ")) || line.starts_with(&format!("{recipe}:"))
    })?;
    let start = (0..at)
        .rev()
        .take_while(|index| !lines[*index].is_empty())
        .last()
        .unwrap_or(at);
    let end = (at + 1..lines.len())
        .find(|index| lines[*index].is_empty())
        .unwrap_or(lines.len());
    let from = justfile.find(lines[start])?;
    let to = justfile.find(lines[end.saturating_sub(1)])? + lines[end.saturating_sub(1)].len();
    justfile.get(from..to)
}

/// Each test, its tier as written and as its calls make it, one per line: `unit` or `e2e`, twice.
pub fn list(root: &Path) -> Result<Vec<String>, String> {
    let Read {
        functions, next, ..
    } = read(workspace::packages(root)?)?;
    let tier = |end_to_end: bool| if end_to_end { "e2e" } else { "unit" };
    let lines = functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.test)
        .map(|(index, function)| {
            let file = shown(root, &function.file);
            format!(
                "{}\t{}\t{file}:{}\t{}",
                tier(function.end_to_end),
                tier(next[index].is_some()),
                function.line,
                function.qualified()
            )
        })
        .collect();
    Ok(lines)
}

/// The workspace read: its packages, their units, every function, and for each the next step
/// toward a banned call.
struct Read {
    packages: Vec<workspace::Package>,
    units: Vec<index::Unit>,
    functions: Vec<Function>,
    next: Vec<Option<Option<Edge>>>,
    /// The packages whose integration tests keep their names and places: `rules`'.
    named_in_place: Vec<String>,
}

impl Read {
    fn package_of(&self, function: &Function) -> &str {
        &self.packages[self.units[function.unit].package].name
    }
}

fn read(packages: Vec<workspace::Package>) -> Result<Read, String> {
    let (units, functions) = index::read(&packages)?;
    let edges = graph::edges(&packages, &units, &functions);
    let next = graph::toward_banned(&functions, &edges);
    let named_in_place = rules::NAMED_IN_PLACE
        .iter()
        .map(|(named, _)| (*named).to_owned());
    Ok(Read {
        packages,
        units,
        functions,
        next,
        named_in_place: named_in_place.collect(),
    })
}

/// What one test reaches, and the way from it: each call with its file and line, then the
/// banned call.
fn report(
    root: &Path,
    package: &str,
    functions: &[Function],
    next: &[Option<Option<Edge>>],
    test: usize,
) -> String {
    let start = &functions[test];
    let mut text = format!(
        "{package}: {} ({}:{}) isn't a unit test:\n",
        start.qualified(),
        shown(root, &start.file),
        start.line
    );
    let mut at = test;
    let mut seen = vec![test];
    while let Some(Some(edge)) = next[at] {
        let caller = &functions[at];
        let callee = &functions[edge.to];
        let _ = writeln!(
            text,
            "    {}:{}: {} calls {}",
            shown(root, &caller.file),
            edge.line,
            caller.name,
            callee.qualified()
        );
        if seen.contains(&edge.to) {
            break;
        }
        seen.push(edge.to);
        at = edge.to;
    }
    let last = &functions[at];
    for banned in last.banned.iter().take(1) {
        let _ = writeln!(
            text,
            "    {}:{}: {} {}",
            shown(root, &last.file),
            banned.line,
            last.name,
            banned.what
        );
    }
    text
}

/// A file as a report names it: from the root, with `/` between its parts on every system, so a
/// report reads the same on Windows.
fn shown(root: &Path, file: &Path) -> String {
    let relative = file.strip_prefix(root).unwrap_or(file);
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

#[cfg(test)]
mod tests;
