//! `mutastic gate`, as `mutastic-core`'s [`gate`](mutastic_core::gate) holds an agent's task for
//! every edition, with the Rust edition's test code: tests in `src` and `tests`, marked by
//! `#[test]`, `#[rstest]` or `#[test_case]` and skipped by `#[ignore]`, named by their `::` paths,
//! and listed from the test binaries mutastic's copy builds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use mutastic_core::gate::{fingerprint, TestCode};
use mutastic_core::parts::Build as _;

use crate::failure::{Code, Failure};
use crate::rust_edition::Rust;

pub use mutastic_core::gate::{
    claude_hook, held_by, session, tree, untouched, Names, Shape, State, Verdict,
};

impl TestCode for Rust {
    const TEST_DIRS: &'static [&'static str] = &["src", "tests"];
    const EXTENSION: &'static str = "rs";
    const SEPARATOR: &'static str = "::";

    fn tests(source: &str) -> BTreeMap<String, String> {
        tests(source)
    }

    fn marked(source: &str) -> (usize, usize) {
        let (mut tests, mut disabled) = (0, 0);
        for attribute in attributes(source) {
            if is_test(&attribute) {
                tests += 1;
            } else if attribute == "ignore" || attribute.starts_with("ignore=") {
                disabled += 1;
            }
        }
        (tests, disabled)
    }

    fn took_out_a_check(line: &str) -> bool {
        took_out_a_check(line)
    }
}

/// The test attributes in the package's sources: for a package that doesn't build.
pub fn shape_of(package: &Path) -> Shape {
    Shape::of::<Rust>(package)
}

/// The function a test, as a run names it, is written as, by name, in the package's sources now.
pub fn function_of(test: &str, package: &Path) -> String {
    mutastic_core::gate::function_of::<Rust>(test, package)
}

/// The failing tests to remember, each with its fingerprint now.
pub fn remember(failing: &[String], package: &Path) -> BTreeMap<String, String> {
    mutastic_core::gate::remember::<Rust>(failing, package)
}

/// The remembered tests no longer there, by name or by fingerprint.
pub fn gone(red: &BTreeMap<String, String>, now: &Names, package: &Path) -> Vec<String> {
    mutastic_core::gate::gone::<Rust>(red, now, package)
}

/// The source files, there when the task started, that it took an assertion out of: by name.
pub fn changed_expectations(package: &Path, base: &str) -> BTreeSet<String> {
    mutastic_core::gate::changed_expectations::<Rust>(package, base)
}

/// Tests that caught mutants and then failed on their own with no mutant in.
pub fn false_caught(report: &crate::engine::Report) -> String {
    mutastic_core::gate::false_caught(report)
}

/// Every test the package has now, from its binaries, built in mutastic's copy with no mutant in:
/// what the gate counts and looks tests up by, as a run names them.
pub fn listed(project: &crate::workspace::Project) -> Result<Names, Failure> {
    let found = crate::engine::find_all(project);
    let none = BTreeSet::new();
    let built =
        crate::compile::Build { recorders: &none }.build(project, &found, &none, &|_| {})?;
    crate::testrun::names_of(
        &built.artifacts,
        &project.copy_dir().join(&project.package_dir),
    )
    .map_err(|listing| Code::Other.with(listing))
}

/// Each outer attribute's inside, whitespace left out: `test`, `tokio::test`, `ignore`.
fn attributes(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("#[") {
        let after = &rest[at + 2..];
        let end = after.find(']').unwrap_or(after.len());
        found.push(
            after[..end]
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect(),
        );
        rest = &after[end..];
    }
    found
}

/// `test`, `tokio::test`, `rstest`, `test_case(..)`: what marks a test, as test code is known.
fn is_test(attribute: &str) -> bool {
    let path = attribute.split(['(', '=']).next().unwrap_or(attribute);
    matches!(
        path.rsplit("::").next().unwrap_or(path),
        "test" | "rstest" | "test_case"
    )
}

/// The tests in one source file: each name, to its body's fingerprint.
fn tests(source: &str) -> BTreeMap<String, String> {
    let mut tests = BTreeMap::new();
    let mut rest = 0;
    while let Some(at) = source[rest..].find("#[") {
        let start = rest + at + 2;
        let end = source[start..]
            .find(']')
            .map_or(source.len(), |end| start + end);
        let attribute: String = source[start..end]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        rest = end;
        if !is_test(&attribute) {
            continue;
        }
        let Some(fn_at) = source[end..].find("fn ") else {
            break;
        };
        let name_start = end + fn_at + 3;
        let name: String = source[name_start..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            tests
                .entry(name)
                .or_insert_with(|| fingerprint(&body(source, name_start)));
        }
    }
    tests
}

/// The body of a function whose name starts at `from`: its braces and what's between them,
/// strings skipped, so a brace in one doesn't end it.
fn body(source: &str, from: usize) -> String {
    let Some(open) = source[from..].find('{').map(|at| from + at) else {
        return String::new();
    };
    let (mut depth, mut quoted, mut escaped) = (0i32, false, false);
    for (at, ch) in source[open..].char_indices() {
        if quoted {
            quoted = escaped || ch != '"';
            escaped = !escaped && ch == '\\';
        } else if ch == '"' {
            quoted = true;
        } else if ch == '{' || ch == '}' {
            depth += if ch == '{' { 1 } else { -1 };
            if depth == 0 {
                return source[open..=open + at].to_string();
            }
        }
    }
    source[open..].to_string()
}

/// A line taken out that said what to expect: an assertion, not a comment, and not a
/// `debug_assert!`, which is the code's own check.
fn took_out_a_check(line: &str) -> bool {
    let Some(removed) = line.strip_prefix('-') else {
        return false;
    };
    let removed = removed.trim_start();
    if removed.starts_with("--") || removed.starts_with("//") || removed.starts_with('*') {
        return false;
    }
    removed.contains("assert") && !removed.contains("debug_assert")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_are_known_by_name_and_body_however_laid_out() {
        let source = "#[test]\nfn adds() {\n    assert_eq!(add(1, 1), 2); // \"}\"\n}\n\
                      #[tokio::test]\nasync fn waits() { let s = \"{\"; }\n\
                      #[test]\n#[ignore]\nfn later() {}\nfn helper() {}\n";
        let found = tests(source);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["adds", "later", "waits"]);
        let reformatted = tests("#[test] fn adds() { assert_eq!(add(1,1),2); // \"}\"\n }");
        assert_eq!(found["adds"], reformatted["adds"]);
        assert_eq!(attributes(source).iter().filter(|a| is_test(a)).count(), 3);
    }

    /// A generated case is looked up by its whole name, as libtest lists it: no function is
    /// called `case_1`. One that failed is there while it's listed, a rename of its function keeps
    /// it, and taking its row away loses it, though its function is still there.
    #[test]
    fn a_case_is_known_by_its_listed_name() {
        let package =
            std::env::temp_dir().join(format!("mutastic-gate-cases-{}", std::process::id()));
        std::fs::create_dir_all(package.join("src")).unwrap();
        let write = |name: &str| {
            let source = format!(
                "#[rstest]\n#[case(4, 2)]\n#[case(0, 0)]\nfn {name}(#[case] x: i64, #[case] half: i64) {{\n    assert_eq!(x / 2, half);\n}}\n"
            );
            std::fs::write(package.join("src/lib.rs"), source).unwrap();
        };
        let names = |run: &[&str]| Names {
            run: run.iter().map(|name| name.to_string()).collect(),
            ignored: BTreeSet::new(),
        };
        write("halves");
        let red = remember(&["tests::halves::case_1".to_string()], &package);
        assert_ne!(
            red["tests::halves::case_1"], "",
            "fingerprinted by its function"
        );
        let both = names(&["tests::halves::case_1", "tests::halves::case_2"]);
        assert!(gone(&red, &both, &package).is_empty(), "still listed");
        assert_eq!(function_of("tests::halves::case_1", &package), "halves");

        write("halving");
        let renamed = names(&["tests::halving::case_1", "tests::halving::case_2"]);
        assert!(
            gone(&red, &renamed, &package).is_empty(),
            "renamed, same case"
        );

        let red = remember(&["tests::halving::case_2".to_string()], &package);
        let one_row = names(&["tests::halving::case_1"]);
        assert_eq!(gone(&red, &one_row, &package), ["tests::halving::case_2"]);
        std::fs::remove_dir_all(&package).ok();
    }

    /// Which tests are gone, by what the binaries list and what the sources say, whatever was
    /// added: a move keeps a test's name and a rename its body, and a table's rows are counted.
    #[test]
    fn a_test_taken_away_is_named_whatever_was_added() {
        use mutastic_core::gate::{running, taken_away};
        let tests_of = |listed: &[&str], bodies: &[(&str, &str)]| {
            let functions = bodies
                .iter()
                .map(|(name, body)| (name.to_string(), body.to_string()))
                .collect();
            let names = Names {
                run: listed.iter().map(|name| name.to_string()).collect(),
                ignored: BTreeSet::new(),
            };
            running::<Rust>(&names, &functions)
        };
        let table = ["a::halves::case_1_one", "a::halves::case_2_two"];
        let before = tests_of(
            &["a::adds", "a::takes", table[0], table[1]],
            &[("adds", "1"), ("takes", "2"), ("halves", "3")],
        );
        let gone = |listed: &[&str], bodies: &[(&str, &str)]| {
            taken_away::<Rust>(&before, &tests_of(listed, bodies))
        };

        let added = gone(
            &["a::adds", table[0], table[1], "a::new", "a::newer"],
            &[("adds", "1"), ("halves", "3"), ("new", "8"), ("newer", "9")],
        );
        assert_eq!(added, ["a::takes"], "hidden by two added");

        let kept: &[&str] = &[];
        let moved = gone(
            &[
                "b::adds",
                "b::takes",
                "b::halves::case_1_one",
                "b::halves::case_2_two",
            ],
            &[("adds", "7"), ("takes", "2"), ("halves", "3")],
        );
        assert_eq!(moved, kept, "moved, one of them rewritten");
        let renamed = gone(
            &[
                "a::sums",
                "a::takes",
                "a::halving::case_1_one",
                "a::halving::case_2_two",
            ],
            &[("sums", "1"), ("takes", "2"), ("halving", "3")],
        );
        assert_eq!(renamed, kept, "renamed");
        let both = gone(
            &["a::sums", "a::takes", table[0], table[1]],
            &[("sums", "7"), ("takes", "2"), ("halves", "3")],
        );
        assert_eq!(both, ["a::adds"], "renamed and rewritten at once");

        let row_added = gone(
            &[
                "a::adds",
                "a::takes",
                table[0],
                "a::halves::case_2_nil",
                "a::halves::case_3_two",
            ],
            &[("adds", "1"), ("takes", "2"), ("halves", "3")],
        );
        assert_eq!(
            row_added, kept,
            "a row put in the middle renumbers the rest"
        );
        let row_gone = gone(
            &["a::adds", "a::takes", table[0], "a::new"],
            &[("adds", "1"), ("takes", "2"), ("halves", "3"), ("new", "8")],
        );
        assert_eq!(
            row_gone,
            ["a::halves (2 cases when the task started, now 1)"]
        );
    }

    /// Two tests of one name in two modules: one new test stands for one of them, not both.
    #[test]
    fn a_new_test_stands_for_one_old_one() {
        use mutastic_core::gate::{running, taken_away};
        let functions: BTreeMap<String, String> = [("works".to_string(), "1".to_string())].into();
        let tests_of = |listed: &[&str]| {
            let names = Names {
                run: listed.iter().map(|name| name.to_string()).collect(),
                ignored: BTreeSet::new(),
            };
            running::<Rust>(&names, &functions)
        };
        let before = tests_of(&["a::works", "b::works"]);
        let now = tests_of(&["a::works", "a::other"]);
        assert_eq!(taken_away::<Rust>(&before, &now), ["b::works"]);
        let now = tests_of(&["c::works", "a::other"]);
        assert_eq!(taken_away::<Rust>(&before, &now), ["b::works"]);
    }

    #[test]
    fn a_check_taken_out_of_a_test_is_seen() {
        assert!(took_out_a_check("-        assert_eq!(total(2), 4);"));
        assert!(!took_out_a_check("-        debug_assert!(x > 0);"));
        assert!(!took_out_a_check("-        // assert_eq!(total(2), 4);"));
        assert!(!took_out_a_check("+        assert_eq!(total(2), 4);"));
        assert!(!took_out_a_check("--- a/src/lib.rs"));
    }
}
