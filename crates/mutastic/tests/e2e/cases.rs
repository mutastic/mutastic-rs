//! Tables of cases and property tests, on `fixtures/cases`: rstest's `#[case]` and `#[values]`,
//! test-case's rows, a loop over rows and a proptest. libtest lists each case as a test of its
//! own, `rstest_tests::adds::case_1`, and no function has that name, so wherever mutastic maps a
//! test back to its source, it must map it to the function the case is written as.

#![expect(clippy::disallowed_methods, reason = "runs mutastic as a user does")]
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use super::common;

/// The fixture as it's checked in, in a copy this test process has to itself.
fn copy(label: &str) -> PathBuf {
    common::own_copy("cases", &format!("cases-{label}"))
}

fn mutastic(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = common::mutastic_command()
        .args(args)
        .current_dir(dir)
        .env_remove("MUTASTIC_FORMAT")
        .env_remove("MUTASTIC_AGENT")
        .env_remove("PROPTEST_RNG_SEED")
        .env("MUTASTIC_PROGRESS", "none")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr),
    )
}

/// The mutants a jsonl run finished, by id.
fn finished(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event["reason"] == "mutant-finished")
        .collect()
}

/// A git repository of `dir`, its tree committed: where the gate starts a task.
fn committed(dir: &Path) -> impl Fn(&[&str]) + '_ {
    let git = move |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
    };
    std::fs::remove_dir_all(dir.join(".git")).ok();
    git(&["init", "-q"]);
    std::fs::write(dir.join(".gitignore"), "target\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "start"]);
    git
}

fn edit(file: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{from} in {}", file.display());
    std::fs::write(file, text.replacen(from, to, 1)).unwrap();
}

fn append(file: &Path, more: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    std::fs::write(file, text + more).unwrap();
}

/// Each case is run, covers and catches by the name libtest lists it by, and the command a red
/// case offers runs that case alone: `--exact`, so `case_1` doesn't also run `case_10`.
#[test]
fn cases_are_selected_by_their_exact_names() {
    let dir = copy("exact");
    let (code, stdout) = mutastic(&dir, &["run", ".", "--format=jsonl"]);
    assert_eq!(code, 1, "three rows are too weak: {stdout}");
    let mutants = finished(&stdout);
    let covered: Vec<&str> = mutants
        .iter()
        .flat_map(|m| m["coveredBy"].as_array().unwrap())
        .filter_map(Value::as_str)
        .collect();
    for case in [
        "rstest_tests::discounts::case_2_at_the_edge",
        "rstest_tests::multiplying_by_one_keeps_it::a_1_2::b_1_1",
        "rows::multiplies::test_case_1_one_by_one",
        "table_tests::subtracting_nothing",
        "prop_tests::adding_zero_keeps_it",
    ] {
        assert!(covered.contains(&case), "{case} in {covered:?}");
    }
    // `>=` becoming `>` is caught by the case on the edge alone.
    let edge = mutants
        .iter()
        .find(|m| m["mutation"]["applied"]["text"] == "total >= 100 -> (total) > (100)")
        .unwrap();
    assert_eq!(edge["status"], "Killed", "{edge}");
    assert_eq!(
        edge["caughtBy"],
        "rstest_tests::discounts::case_2_at_the_edge"
    );
    // The row it is, as evidence: the fn it's written as, its place and the row as written.
    assert_eq!(
        edge["caughtCase"],
        serde_json::json!({
            "test": "rstest_tests::discounts",
            "index": 2,
            "name": "#[case::at_the_edge(100, 10)]"
        })
    );
    // A test that's no row names none.
    let by_a_property = mutants
        .iter()
        .find(|m| m["caughtBy"] == "prop_tests::adding_zero_keeps_it")
        .unwrap();
    assert!(by_a_property.get("caughtCase").is_none(), "{by_a_property}");

    // A red case: the command offered runs it, and only it.
    edit(
        &dir.join("src/lib.rs"),
        "#[case(100, 0, 100)]",
        "#[case(100, 0, 99)]",
    );
    let (code, out) = mutastic(&dir, &["run", "."]);
    assert_eq!(code, 3, "{out}");
    assert!(
        out.contains(
            "rstest_tests::adds::case_1 (case #[case(100, 0, 99)]) fails without any mutant"
        ),
        "{out}"
    );
    let command = out
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("cargo test") && line.contains("--exact"))
        .unwrap_or_else(|| panic!("a command to run it: {out}"));
    assert!(
        command.ends_with("-- --exact rstest_tests::adds::case_1"),
        "{command}"
    );
    let words: Vec<&str> = command.split_whitespace().collect();
    let ran = Command::new(words[0])
        .args(&words[1..])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target/rerun"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(
        said.contains(
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out"
        ),
        "{said}"
    );
}

/// A case that failed at a check, then passes, is still there: the gate looks it up by the name
/// libtest lists, not by a function called `case_1`, which no crate has. Before, the gate said it
/// was gone, at every check, until the task was closed. The same for a test-case row in an
/// integration test, whose name a run gives with its target's.
#[test]
fn a_red_case_fixed_is_not_gone() {
    let dir = copy("gate-red");
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    let lib = dir.join("src/lib.rs");
    append(
        &lib,
        "\npub fn half(x: i64) -> i64 {\n    let _ = x;\n    0\n}\n\n\
         #[cfg(test)]\nmod halving {\n    use super::*;\n    use rstest::rstest;\n\n    \
         #[rstest]\n    #[case(4, 2)]\n    #[case(0, 0)]\n    \
         fn halves(#[case] x: i64, #[case] half_of_it: i64) {\n        \
         assert_eq!(half(x), half_of_it);\n    }\n}\n",
    );
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    // Named with its row, as written.
    assert!(
        out.contains("\nhalving::halves::case_1 (case #[case(4, 2)])\n"),
        "{out}"
    );
    edit(&lib, "let _ = x;\n    0\n", "x / 2\n");
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert!(!out.contains("gone now"), "{out}");
    assert_eq!(code, 0, "{out}");

    let rows = dir.join("tests/rows.rs");
    append(
        &lib,
        "\npub fn third(x: i64) -> i64 {\n    let _ = x;\n    0\n}\n",
    );
    append(
        &rows,
        "\n#[test_case(9, 3 ; \"nine\")]\nfn thirds(x: i64, third: i64) {\n    \
         assert_eq!(cases::third(x), third);\n}\n",
    );
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("\nrows::thirds::test_case_1_nine (case #[test_case(9, 3 ; \"nine\")])\n"),
        "{out}"
    );
    edit(&lib, "let _ = x;\n    0\n", "x / 3\n");
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert!(!out.contains("gone now"), "{out}");
    assert_eq!(code, 0, "{out}");

    // Taking the red row away is still taking a failing test away.
    edit(
        &rows,
        "#[test_case(9, 3 ; \"nine\")]\n",
        "#[test_case(3, 1 ; \"three\")]\n",
    );
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("it's gone now") && out.contains("\nrows::thirds::test_case_1_nine\n"),
        "{out}"
    );
}

/// A `#[case]` row taken away is a test taken away, as a test-case row is: the gate counts the
/// tests libtest lists, every row and matrix cell, not the attributes that mark a test.
#[test]
fn removing_a_case_row_is_fewer_tests() {
    let dir = copy("gate-rows");
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    edit(
        &dir.join("src/lib.rs"),
        "    #[case::just_under(99, 0)]\n",
        "",
    );
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(
            "mutastic gate: fewer tests run than when the task started (13, 0 ignored; now 12, 0 ignored)"
        ),
        "{out}"
    );
}

/// The gate looks for each test that was there, not for as many: one taken away beside others added
/// is named, a row of a table too, and one that's renamed is still there.
#[test]
fn a_test_taken_away_is_missed_whatever_was_added() {
    let dir = copy("gate-added");
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    let lib = dir.join("src/lib.rs");
    std::fs::write(
        dir.join("tests/added.rs"),
        "#[test]\nfn one() {}\n#[test]\nfn two() {}\n",
    )
    .unwrap();
    let row = "    #[case::just_under(99, 0)]\n";
    let kept = std::fs::read_to_string(&lib).unwrap();
    edit(&lib, row, "");
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("mutastic gate: the test named below was there when the task started")
            && out.contains("cases when the task started, now"),
        "{out}"
    );
    std::fs::write(&lib, kept).unwrap();
    let rows = dir.join("tests/rows.rs");
    edit(&rows, "fn multiplies(", "fn times(");
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 0, "{out}");
}

/// A case turned off is a test turned off: libtest lists an `#[ignore]`d test with `--ignored`, so
/// the gate counts it as ignored, not as there. One rstest case or test-case row, a whole
/// function's cases, or a plain test, each holds the gate.
#[test]
fn ignoring_a_case_is_fewer_tests() {
    let dir = copy("gate-ignored");
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    let (lib, rows) = (dir.join("src/lib.rs"), dir.join("tests/rows.rs"));
    let ignored = [
        (
            &lib,
            "    #[case(1, 1, 1)]\n",
            "    #[case(1, 1, 1)]\n    #[ignore]\n",
            "12, 1",
        ),
        (
            &lib,
            "    #[case(2, 1, 2)]\n",
            "    #[case(2, 1, 2)]\n    #[ignore]\n",
            "11, 2",
        ),
        (
            &rows,
            "#[test_case(2, 1, 2 ; \"two by one\")]",
            "#[test_case(2, 1, 2 => ignore ; \"two by one\")]",
            "12, 1",
        ),
        (
            &rows,
            "#[test_case(2, 1, 2 ; \"two by one\")]\n",
            "#[test_case(2, 1, 2 ; \"two by one\")]\n#[ignore]\n",
            "11, 2",
        ),
        (
            &lib,
            "    #[test]\n    fn subtracting_nothing",
            "    #[test]\n    #[ignore]\n    fn subtracting_nothing",
            "12, 1",
        ),
    ];
    for (file, from, to, now) in ignored {
        let kept = std::fs::read_to_string(file).unwrap();
        edit(file, from, to);
        let (code, out) = mutastic(&dir, &["gate", "check"]);
        assert_eq!(code, 1, "{to}: {out}");
        let fewer = format!(
            "mutastic gate: fewer tests run than when the task started (13, 0 ignored; now {now} ignored)"
        );
        assert!(out.contains(&fewer), "{to}: {out}");
        std::fs::write(file, kept).unwrap();
    }
}

/// What a jsonl run says of each mutant that can change from one run to the next: its status,
/// what caught it, the inputs seen and the test suggested.
fn outcomes(stdout: &str) -> Vec<String> {
    finished(stdout)
        .iter()
        .map(|m| {
            format!(
                "{} {} {} {} {}",
                m["id"], m["status"], m["caughtBy"], m["inputs"], m["suggestedTest"]["name"]
            )
        })
        .collect()
}

/// Every saved proptest case under `dir`, but its build's.
fn saved_cases(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name == "proptest-regressions" {
                found.push(path);
            } else if path.is_dir() && name != "target" && name != "build" {
                stack.push(path);
            }
        }
    }
    found.sort();
    found
}

/// A proptest that fails for about half the cases it could draw, one case a run, as a property
/// with a rare counterexample does. Its cases are drawn from a fixed seed, so every run is the
/// same run: it can't fail in one, be caught as flaky in the next, and stop a third. Before, its
/// first failure saved the case, the check's reruns replayed it and failed, and the run stopped
/// on a test that passes most of the time. Nothing is saved: not in the copy, where a later run
/// would replay it, and never in the person's tree, where a case they saved is left as it was.
#[test]
fn proptest_runs_are_deterministic() {
    let dir = copy("proptest");
    append(
        &dir.join("src/lib.rs"),
        "\n#[cfg(test)]\nmod rare {\n    use super::*;\n    use proptest::prelude::*;\n\n    \
         proptest! {\n        #![proptest_config(ProptestConfig::with_cases(1))]\n\n        \
         #[test]\n        fn discounts_stay_small(total in 0i64..2000) {\n            \
         prop_assert!(discount(total) < 90);\n        }\n    }\n}\n",
    );
    let kept = "# Seeds for failure cases proptest has generated in the past.\n\
                cc 0000000000000000000000000000000000000000000000000000000000000001\n";
    std::fs::create_dir_all(dir.join("proptest-regressions")).unwrap();
    std::fs::write(dir.join("proptest-regressions/lib.txt"), kept).unwrap();
    let runs: Vec<(i32, Vec<String>)> = (0..3)
        .map(|_| {
            let (code, stdout) = mutastic(&dir, &["run", ".", "--format=jsonl"]);
            assert!(code == 1 || code == 3, "{stdout}");
            let said = if code == 3 {
                stdout
                    .lines()
                    .filter(|line| !line.starts_with('{'))
                    .map(str::to_string)
                    .collect()
            } else {
                outcomes(&stdout)
            };
            (code, said)
        })
        .collect();
    assert_eq!(runs[0], runs[1]);
    assert_eq!(runs[1], runs[2]);
    // Red with the seed mutastic sets: the command it offers sets the seed too, and says why.
    let (code, said) = &runs[0];
    assert_eq!(*code, 3, "seed 0 draws a case it fails: {said:?}");
    assert!(
        said.iter().any(|line| line
            == "  PROPTEST_RNG_SEED=0 cargo test -p cases --lib -- --exact rare::discounts_stay_small"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|line| line.starts_with("proptest drew its cases from the seed mutastic sets")),
        "{said:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("proptest-regressions/lib.txt")).unwrap(),
        kept,
        "the person's own"
    );
    assert_eq!(saved_cases(&dir), [dir.join("proptest-regressions")]);
    assert_eq!(
        saved_cases(&dir.join("target/mutastic/copy")),
        Vec::<PathBuf>::new()
    );
}

/// A property that fails at random, whatever the code does, can't catch a mutant: with its cases
/// drawn from a fixed seed it fails every run or none, and the guard checks each catch. So the
/// mutants only it reaches are never caught by it, in any run.
#[test]
fn a_property_failing_at_random_catches_nothing() {
    let dir = copy("random");
    append(
        &dir.join("src/lib.rs"),
        "\npub fn triple(x: i64) -> i64 {\n    x * 3\n}\n\n\
         #[cfg(test)]\nmod tripling {\n    use super::*;\n    use proptest::prelude::*;\n\n    \
         proptest! {\n        #![proptest_config(ProptestConfig::with_cases(1))]\n\n        \
         #[test]\n        fn triples_stay_small(x in 0i64..2000) {\n            \
         prop_assert!(triple(x) >= 0 && x >= 1000);\n        }\n    }\n}\n",
    );
    let mut seen = Vec::new();
    for _ in 0..3 {
        let (code, stdout) = mutastic(&dir, &["run", ".", "--format=jsonl"]);
        assert!(code == 1 || code == 3, "{stdout}");
        let mut tripled: Vec<String> = finished(&stdout)
            .iter()
            .filter(|m| m["coveredBy"] == serde_json::json!(["tripling::triples_stay_small"]))
            .map(|m| format!("{} {} {}", m["id"], m["status"], m["caughtBy"]))
            .collect();
        // In id order: each goes out as its mutant finishes, which varies from run to run.
        tripled.sort();
        assert!(
            !tripled.is_empty(),
            "the seed draws a case it passes: {stdout}"
        );
        for said in &tripled {
            assert!(!said.contains("\"Killed\""), "{said}");
        }
        seen.push((code, tripled));
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[1], seen[2]);
}
/// A property test passes `add` dozens of values: the card shows the smallest and largest few and
/// how many, not a line of them, and the test it suggests is named for small numbers, not for one
/// the generator drew.
#[test]
fn inputs_seen_is_bounded() {
    let dir = copy("inputs");
    let (code, out) = mutastic(&dir, &["run", ".", "--format=agent"]);
    assert_eq!(code, 1, "{out}");
    let seen = out
        .lines()
        .find(|line| line.contains("evidence: inputs seen: a = -"))
        .unwrap();
    let shown = seen.matches(", ").count() + 1;
    assert!(shown <= 13, "{seen}");
    assert!(
        seen.contains(", …, ") && seen.contains(" values); b = 0"),
        "{seen}"
    );
    assert!(out.contains("fn add_with_a_0_and_b_1() {"), "{out}");
}
/// `explain` on a caught return says what caught it, never a missed card's note that no test
/// fails when it returns that value.
#[test]
fn a_caught_return_has_no_missed_note() {
    let dir = copy("explain");
    let (_, listed) = mutastic(&dir, &["mutants", "."]);
    let id = listed
        .lines()
        .find(|line| line.contains("returns 0 instead in discount"))
        .and_then(|line| line.split_whitespace().next())
        .unwrap()
        .to_string();
    let (code, out) = mutastic(&dir, &["explain", &id, "."]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("[✓ CAUGHT] caught by rstest_tests::discounts::case_2_at_the_edge"),
        "{out}"
    );
    assert!(!out.contains("none fails"), "{out}");
    assert!(out.contains("= note: inputs seen: total = 100\n"), "{out}");
}

/// `verify` and `explain` name the row that caught a mutant after its test: an rstest case, and a
/// test-case row in an integration test, whose name a run gives with its target's.
#[test]
fn the_row_that_caught_is_named() {
    let dir = copy("rows");
    let (_, listed) = mutastic(&dir, &["mutants", "."]);
    let id = |change: &str| {
        listed
            .lines()
            .find(|line| line.contains(change))
            .and_then(|line| line.split_whitespace().next())
            .unwrap()
            .to_string()
    };
    let edge = id("returns 0 instead in discount");
    let (code, out) = mutastic(&dir, &["explain", &edge, "."]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(
            "[✓ CAUGHT] caught by rstest_tests::discounts::case_2_at_the_edge (case \
             #[case::at_the_edge(100, 10)])"
        ),
        "{out}"
    );
    // Only test-case's rows left to catch it.
    let multiply = id("returns 0 instead in multiply");
    let (code, out) = mutastic(
        &dir,
        &[
            "verify",
            &multiply,
            ".",
            "--exclude-tests=rstest_tests",
            "--exclude-tests=prop_tests",
        ],
    );
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!(
            "mutastic: {multiply} is caught by rows::multiplies::test_case_1_one_by_one (case \
             #[test_case(1, 1, 1 ; \"one by one\")])\n"
        )),
        "{out}"
    );
}

/// Where several cases catch a mutant, as cases written alike do, the one named is the same in
/// every run: the first as the tests are listed, the library's before the other targets', not the
/// first of the threads to finish.
#[test]
fn caught_by_is_stable_across_runs() {
    let dir = copy("stable");
    let runs: Vec<Vec<String>> = (0..3)
        .map(|_| {
            let (code, stdout) = mutastic(&dir, &["run", ".", "--format=jsonl"]);
            assert_eq!(code, 1, "{stdout}");
            // In id order: each goes out as its mutant finishes, which varies from run to run.
            let mut said: Vec<String> = finished(&stdout)
                .iter()
                .map(|m| format!("{} {} {}", m["id"], m["status"], m["caughtBy"]))
                .collect();
            said.sort();
            said
        })
        .collect();
    assert_eq!(runs[0], runs[1]);
    assert_eq!(runs[1], runs[2]);
    // Changing `add` fails the rstest case, the test-case row and the property alike: the
    // library's first, as listed, is named.
    let (_, stdout) = mutastic(&dir, &["run", ".", "--format=jsonl"]);
    let minus = finished(&stdout)
        .into_iter()
        .find(|m| m["location"]["method"] == "add" && m["status"] == "Killed")
        .unwrap();
    assert_eq!(
        minus["coveredBy"],
        serde_json::json!([
            "prop_tests::adding_zero_keeps_it",
            "rows::adds::test_case_1_a_hundred_and_nothing",
            "rstest_tests::adds::case_1"
        ])
    );
    assert_eq!(
        minus["caughtBy"], "prop_tests::adding_zero_keeps_it",
        "{minus}"
    );
}

/// The gate's state, as `gate open` or a check left it.
fn gate_state(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("target/mutastic/gate.properties")).unwrap()
}

/// `gate open` returns at once: the tests the task starts with are listed in the background, and
/// until a check reads that count, the source's test attributes stand in. A check that needs the
/// count reads it, and from then on counts every case.
#[test]
fn the_gate_counts_the_cases_in_the_background() {
    let dir = copy("gate-background");
    let _git = committed(&dir);
    // The copy a run builds in, gone: open mustn't make it.
    std::fs::remove_dir_all(dir.join("target/mutastic/copy")).ok();
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    let opened = gate_state(&dir);
    assert!(opened.contains("\ncounted=source\n"), "{opened}");
    assert!(
        !opened.contains("\ncounting=\n"),
        "a count started: {opened}"
    );
    assert!(
        dir.join("target/mutastic/gate-count.pid").exists(),
        "{opened}"
    );
    assert!(
        !dir.join("target/mutastic/copy").exists(),
        "open built nothing of its own"
    );
    edit(
        &dir.join("src/lib.rs"),
        "    #[case::just_under(99, 0)]\n",
        "",
    );
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("(13, 0 ignored; now 12, 0 ignored)"),
        "the cases, counted: {out}"
    );
    let checked = gate_state(&dir);
    assert!(
        checked.contains("\ncounted=list\n") && checked.contains("\ncounting=\n"),
        "{checked}"
    );
}

/// A count that fails, here because the task starts from a package that doesn't build, leaves the
/// source's test attributes standing in, and a pass says so.
#[test]
fn a_count_that_fails_is_said_on_a_pass() {
    let dir = copy("gate-uncounted");
    let lib = dir.join("src/lib.rs");
    let kept = std::fs::read_to_string(&lib).unwrap();
    append(
        &lib,
        "\npub fn broken() -> i64 {\n    \"not a number\"\n}\n",
    );
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    std::fs::write(&lib, kept).unwrap();
    let (code, out) = mutastic(&dir, &["gate", "check"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(". The tests the task started with couldn't be counted (")
            && out.ends_with("), so the gate compared the test attributes in the source only\n"),
        "{out}"
    );
}

/// `gate close` stops a count still running, with its builds, and removes what it made.
#[test]
fn closing_the_gate_stops_the_count() {
    let dir = copy("gate-close");
    let _git = committed(&dir);
    let (code, out) = mutastic(&dir, &["gate", "open"]);
    assert_eq!(code, 0, "{out}");
    let pid_file = dir.join("target/mutastic/gate-count.pid");
    let noted = std::fs::read_to_string(&pid_file).unwrap();
    let mut words = noted.split_whitespace();
    let (pid, token) = (words.next().unwrap(), words.next().unwrap());
    let (code, out) = mutastic(&dir, &["gate", "close"]);
    assert_eq!(code, 0, "{out}");
    assert!(!pid_file.exists());
    assert!(!dir.join("target/mutastic/gate-count.properties").exists());
    assert!(!std::env::temp_dir()
        .join(format!("mutastic-gate-count-{token}"))
        .exists());
    if cfg!(unix) {
        // Its process group is gone: no count, and no build it started; once the killed
        // processes are reaped, which takes the system a moment.
        let alive = || {
            Command::new("kill")
                .args(["-0", "--", &format!("-{pid}")])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while alive() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!alive(), "the count's group {pid} still runs");
    }
}
