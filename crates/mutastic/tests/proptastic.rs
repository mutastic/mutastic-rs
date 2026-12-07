//! proptastic's properties, on `fixtures/proptastic`. proptastic isn't published yet, so the
//! fixture's tests use `surface/`, a stand-in for the surface mutastic depends on: its
//! environment variables, a seed only as `0x` and hex digits, a stream keyed on the test's name,
//! and the report its failure panics with, stacked when a value is wide, its counterexample the
//! value alone, as a closure's draws have no names. The tests reach it through `testkit`, a crate
//! that wraps it, so mutastic finds it in Cargo.lock, not the manifest. With
//! `MUTASTIC_PROPTASTIC` naming proptastic (a version, or a path to its crate), the same runs go
//! against the library, as CI's `proptastic` job does at a pinned commit of proptastic-rs.

#![expect(clippy::disallowed_methods, reason = "runs mutastic as a user does")]
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

mod common;

/// `reversed` returning `Vec::new()`: every list but the empty one fails.
const EMPTY: &str = "ma076681c";
/// `sorted` returning `Vec::new()`: every list but the empty one fails, and the first drawn is
/// wide.
const SORTED_EMPTY: &str = "mc8346ed7";
/// `is_adult` returning `false`: every age from 18 fails.
const NEVER_ADULT: &str = "m23fadaeb";
/// `is_teen`'s `age >= 13` made `age > 13`: the youngest teen is 14.
const FROM_14: &str = "mcd5941d2";
/// `is_teen`'s `age <= 19` made `age < 19`: the youngest teen is still 13.
const TO_18: &str = "mf2854d64";
const YOUNGEST_TEEN: &str = "props::the_youngest_teen_is_thirteen";
/// `stamps`'s `grams > 500` made `grams >= 500`: only 500 grams catches it, which the stand-in's
/// 100 tries from `0x0` never draw, and 1,000 do.
const FROM_500: &str = "mbfd538a2";
/// What a person's shell and build can ask of proptastic that would change which mutants its
/// tries catch: a nightly profile's ten times the tries, and tries of their own.
const NIGHTLY: [(&str, &str); 2] = [
    ("PROPTASTIC_PROFILE", "nightly"),
    ("PROPTASTIC_TRIES", "5000"),
];

fn copy(label: &str) -> PathBuf {
    common::own_copy("proptastic", &format!("proptastic-{label}"))
}

/// The copy at `dir` asking for [`NIGHTLY`] in its Cargo configuration too, over any shell's.
fn nightly_build(dir: &Path) {
    let forced: String = NIGHTLY
        .iter()
        .map(|(name, value)| format!("{name} = {{ value = \"{value}\", force = true }}\n"))
        .collect();
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::write(dir.join(".cargo/config.toml"), format!("[env]\n{forced}")).unwrap();
}

/// Runs mutastic on the copy at `dir` twice, the second time with [`NIGHTLY`] asked by the shell
/// and the build: the events and stderr of each.
fn plain_then_nightly(dir: &Path) -> [(Vec<Value>, String); 2] {
    let run = |env: &[(&str, &str)]| {
        let (code, stdout, stderr) = mutastic(dir, &["run", ".", "--format=jsonl"], env);
        assert_eq!(code, 0, "{stdout}{stderr}");
        (events(&stdout), stderr)
    };
    let plain = run(&[]);
    nightly_build(dir);
    [plain, run(&NIGHTLY)]
}

/// mutastic's exit code, stdout and stderr, with `env` set besides.
fn mutastic(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut command = common::mutastic_command();
    command
        .args(args)
        .current_dir(dir)
        .env_remove("MUTASTIC_FORMAT")
        .env_remove("MUTASTIC_AGENT")
        .env_remove("PROPTEST_RNG_SEED")
        .env_remove("PROPTASTIC_SEED")
        .env("MUTASTIC_PROGRESS", "none")
        .env("NO_COLOR", "1")
        .envs(env.iter().copied());
    let output = command.output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn events(stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect()
}

fn finished(events: &[Value]) -> BTreeMap<String, Value> {
    events
        .iter()
        .filter(|event| event["reason"] == "mutant-finished")
        .map(|event| (event["id"].as_str().unwrap().to_string(), event.clone()))
        .collect()
}

fn started(events: &[Value]) -> &Value {
    &events
        .iter()
        .find(|event| event["reason"] == "run-started")
        .unwrap()["propertyTests"]
}

/// Each mutant's status and the input that caught it.
fn said(events: &[Value]) -> Vec<String> {
    finished(events)
        .values()
        .map(|mutant| {
            format!(
                "{} {} {}",
                mutant["id"], mutant["status"], mutant["caughtInput"]
            )
        })
        .collect()
}

/// What proptastic writes in a project, anywhere under `dir`: its events and saved failures under
/// `target/proptastic/`, its corpus under `.proptastic/`.
fn written(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut next = vec![dir.to_path_buf()];
    while let Some(dir) = next.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let parent = dir.file_name().unwrap_or_default();
            if name == ".proptastic" || (name == "proptastic" && parent == "target") {
                found.push(path);
            } else if name != "debug" && name != "release" && name != ".fingerprint" {
                next.push(path);
            }
        }
    }
    found
}

/// Two runs are one run, with proptastic found through the crate that wraps it, seeded from
/// `0x0` (the stand-in refuses a bare number, so nothing would pass), and its counterexample read
/// as it shrank it, as the person has proptastic shrink: the second's tries are the first's,
/// though the person's shell and build ask for a nightly profile and 5,000 tries. No run writes
/// the person's files: no events, no saved failure, no corpus.
#[test]
fn a_run_with_the_same_seed_is_the_same_run() {
    let dir = copy("twice");
    let [(plain, stderr), (nightly, _)] = plain_then_nightly(&dir);
    assert_eq!(said(&plain), said(&nightly));
    assert!(!stderr.contains("note: property tests"), "{stderr}");
    assert_eq!(
        started(&plain),
        &json!({"frameworks": ["proptastic"], "seed": "0", "seeded": ["proptastic"]})
    );
    assert_eq!(finished(&plain)[SORTED_EMPTY]["caughtInput"], "[0]");
    assert_eq!(finished(&nightly)[FROM_500]["status"], "Survived");
    assert_eq!(written(&dir), Vec::<PathBuf>::new());
}

/// A test can check what proptastic shrank a failure to, as proptastic's own tests do, and as
/// `the_youngest_teen_is_thirteen` does. mutastic never turns proptastic's shrinking off, so that
/// test isn't taken for one that fails on its own, and catches only the mutants that change what
/// the failure shrinks to: never one that leaves it as it was.
#[test]
fn a_test_of_what_a_failure_shrank_to_judges_the_code() {
    let dir = copy("shrunk");
    let (code, stdout, stderr) = mutastic(&dir, &["run", ".", "--format=jsonl"], &[]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let all = events(&stdout);
    let ended = all
        .iter()
        .find(|event| event["reason"] == "run-finished")
        .unwrap();
    assert_eq!(ended["flaky"], json!([]), "{stderr}");
    let mutants = finished(&all);
    assert_eq!(mutants[FROM_14]["caughtBy"], YOUNGEST_TEEN);
    assert_eq!(mutants[TO_18]["status"], "Survived");
}

/// Where the person turns proptastic's shrinking off, a run keeps it off: a mutant's run reports
/// as their own tests do, the first list that failed, stacked when it's wide.
#[test]
fn the_persons_own_shrinking_is_kept() {
    let dir = copy("unshrunk");
    let only = format!("--only={SORTED_EMPTY}");
    // It checks a shrunk input, so with shrinking off it fails whatever the code does.
    let exclude = format!("--exclude-tests={YOUNGEST_TEEN}");
    let theirs = [("PROPTASTIC_SHRINK", "false")];
    let args = ["run", ".", "--format=jsonl", &only, &exclude];
    let (code, stdout, stderr) = mutastic(&dir, &args, &theirs);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let wide = finished(&events(&stdout))[SORTED_EMPTY]["caughtInput"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        wide.starts_with('[') && wide.matches(',').count() > 5,
        "the first list that failed, stacked: {wide}"
    );
}

/// A mutant run by id has its input shrunk, as every run has, for its card. The person's seed, `0x` and hex
/// digits, is the run's, said in decimal, and their colour setting doesn't reach the report
/// mutastic reads.
#[test]
fn a_named_mutants_input_is_shrunk_for_its_card() {
    let dir = copy("named");
    let only = format!("--only={EMPTY},{SORTED_EMPTY},{NEVER_ADULT}");
    let theirs = [("PROPTASTIC_SEED", "0x2a"), ("PROPTASTIC_COLOR", "always")];
    let (code, stdout, stderr) = mutastic(&dir, &["run", ".", "--format=jsonl", &only], &theirs);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let all = events(&stdout);
    let mutants = finished(&all);
    assert_eq!(mutants[EMPTY]["caughtInput"], "[0]");
    assert_eq!(mutants[SORTED_EMPTY]["caughtInput"], "[0]");
    assert_eq!(mutants[NEVER_ADULT]["caughtInput"], "18");
    assert_eq!(started(&all)["seed"], "42");

    let (code, out, err) = mutastic(&dir, &["verify", SORTED_EMPTY, "."], &[]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        format!("{out}{err}").contains(&format!(
            "{SORTED_EMPTY} is caught by props::sorts_as_std_does with `[0]`"
        )),
        "{out}{err}"
    );
}

/// A seed proptastic can't read is the person's to fix: it's passed on as they set it, proptastic
/// refuses it, and the run names proptastic as one mutastic couldn't seed.
#[test]
fn a_seed_proptastic_cannot_read_is_left_as_it_is() {
    let dir = copy("bare");
    let (code, stdout, stderr) = mutastic(
        &dir,
        &["run", ".", "--format=jsonl"],
        &[("PROPTASTIC_SEED", "12345")],
    );
    assert_ne!(code, 0, "{stdout}{stderr}");
    assert!(
        stderr.contains("PROPTASTIC_SEED is 12345, which isn't a seed"),
        "{stderr}"
    );
}

/// The same runs against proptastic itself: `MUTASTIC_PROPTASTIC` names it, a version on crates.io
/// or the path to its crate. Its counterexamples read as the stand-in's do, the value alone, `[0]`:
/// a closure's parameter names can't be read at run time, so proptastic names no draws (its
/// contract's `drawNames` binding for Rust). Each setting a run passes is held to what proptastic
/// does with it: the seeds mutastic gives it and the person's, the `local` profile's tries whatever
/// the person's shell and build ask, shrinking as the person has it, no
/// colour in what mutastic reads, nothing written, and a seed it can't read refused in its words.
#[test]
fn the_library_itself_is_seeded_and_read_the_same() {
    let Some(library) = std::env::var("MUTASTIC_PROPTASTIC")
        .ok()
        .filter(|library| !library.trim().is_empty())
    else {
        eprintln!("MUTASTIC_PROPTASTIC isn't set: proptastic itself isn't run");
        return;
    };
    let dir = copy("library");
    on_the_library(&dir, &library);

    let runs = plain_then_nightly(&dir).map(|(events, _)| events);
    assert_eq!(said(&runs[0]), said(&runs[1]));
    assert_eq!(
        started(&runs[0]),
        &json!({"frameworks": ["proptastic"], "seed": "0", "seeded": ["proptastic"]})
    );
    assert_eq!(finished(&runs[0])[FROM_14]["caughtBy"], YOUNGEST_TEEN);
    assert_eq!(finished(&runs[0])[TO_18]["status"], "Survived");

    let only = format!("--only={EMPTY},{SORTED_EMPTY},{NEVER_ADULT}");
    let theirs = [("PROPTASTIC_SEED", "0x2a"), ("PROPTASTIC_COLOR", "always")];
    let (code, stdout, stderr) = mutastic(&dir, &["run", ".", "--format=jsonl", &only], &theirs);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let all = events(&stdout);
    let mutants = finished(&all);
    assert_eq!(mutants[EMPTY]["caughtInput"], "[0]");
    assert_eq!(mutants[SORTED_EMPTY]["caughtInput"], "[0]");
    assert_eq!(mutants[NEVER_ADULT]["caughtInput"], "18");
    assert_eq!(started(&all)["seed"], "42");

    the_libraries_own_shrinking_is_kept(&dir);
    let (code, stdout, stderr) = mutastic(
        &dir,
        &["run", ".", "--format=jsonl"],
        &[("PROPTASTIC_SEED", "12345")],
    );
    assert_ne!(code, 0, "{stdout}{stderr}");
    assert!(
        stderr.contains("PROPTASTIC_SEED is 12345, which isn't a seed"),
        "{stderr}"
    );
    assert_eq!(written(&dir), Vec::<PathBuf>::new());
}

/// Points the copy at `dir` at proptastic itself, `library`, in place of the stand-in.
fn on_the_library(dir: &Path, library: &str) {
    let spec = if library.starts_with(['/', '.']) {
        format!("{{ path = {library:?} }}")
    } else {
        format!("{library:?}")
    };
    let testkit = dir.join("testkit/Cargo.toml");
    let manifest = std::fs::read_to_string(&testkit).unwrap();
    let manifest = manifest.replace(r#"{ path = "../surface" }"#, &spec);
    std::fs::write(&testkit, manifest).unwrap();
    let root = dir.join("Cargo.toml");
    let manifest = std::fs::read_to_string(&root).unwrap();
    std::fs::write(&root, manifest.replace(r#", "surface""#, "")).unwrap();
    let _ = std::fs::remove_file(dir.join("Cargo.lock"));
}

/// With the person's shrinking off, proptastic reports the first list that failed, and in 40
/// columns a list of two or more stacks its facts, as its pin line passes the width: mutastic reads
/// the stacked value, on one line.
fn the_libraries_own_shrinking_is_kept(dir: &Path) {
    let only = format!("--only={SORTED_EMPTY}");
    let exclude = format!("--exclude-tests={YOUNGEST_TEEN}");
    let theirs = [("PROPTASTIC_SHRINK", "false"), ("COLUMNS", "40")];
    let args = ["run", ".", "--format=jsonl", &only, &exclude];
    let (code, stdout, stderr) = mutastic(dir, &args, &theirs);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let first = finished(&events(&stdout))[SORTED_EMPTY]["caughtInput"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        first.starts_with('[') && first.contains(", ") && !first.contains('\n'),
        "the first list that failed, stacked and read on one line: {first}"
    );
}
