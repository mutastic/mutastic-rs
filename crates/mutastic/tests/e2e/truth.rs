//! A card says what its mutant does. For every mutant of `fixtures/truth`, which holds each shape
//! a mutated expression can take, this writes the card's claim (the `+` line's change) into a copy
//! of the source, builds all those copies in one crate, and checks each behaves as the mutant does
//! in mutastic's own build, over a range of inputs.

#![expect(clippy::disallowed_methods, reason = "runs the fixture's tests")]
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use mutastic::compile::{self, Binary};
use mutastic::{engine, sites, testrun, workspace};

use super::common;

/// What the probe printed, `-3: 2 0 …`, and whether it finished: a mutant can make a loop run
/// until it overflows, or forever, and how far it gets before then depends on the build's speed.
#[derive(Debug, PartialEq)]
struct Probed {
    lines: Vec<String>,
    finished: bool,
}

impl Probed {
    /// The same behaviour: both finish with the same lines, or neither does and the lines both
    /// printed agree.
    fn agrees(&self, other: &Probed) -> bool {
        if self.finished && other.finished {
            return self.lines == other.lines;
        }
        self.finished == other.finished && self.lines.iter().zip(&other.lines).all(|(a, b)| a == b)
    }
}

/// Operators whose mutants can fail to compile, for the build to withdraw.
const ROLLBACK: &[&str] = &[
    sites::ARITHMETIC_REPLACEMENT,
    sites::OTHER_ARITHMETIC,
    sites::KEEP_OPERAND,
    sites::OMIT_CALL,
    sites::SWAP_ARGUMENTS,
    sites::SWAP_INDEX_OF,
    sites::REVERSE_ORDERING,
    sites::SWAP_ENDS,
    sites::REMOVE_SWITCH_ARM,
    sites::UNWRAP_TRY,
    sites::DEFAULT_PARAMETER,
    sites::DROP_VARARG,
    sites::REMOVE_OTHER_STAGE,
    sites::REMOVE_FILTER,
    sites::REMOVE_STEP,
    sites::REMOVE_THROW,
    sites::SWAP_BREAK,
    sites::SWAP_PRESENT,
];

/// How many claims go in one crate: rustc's memory and time grow faster than the crate does.
const CLAIMS_PER_CRATE: usize = 100;

/// How long a probe may run: a probe takes milliseconds, and the few mutants that loop forever
/// wait this out, 15 of them on each run, so it's most of what the test takes. A second is still
/// a hundred times a probe's own time on a slow machine.
const PROBE_LIMIT: Duration = Duration::from_secs(1);

/// How long a probe may run when it's run again, alone, as a probe that disagreed is: on a machine
/// busy with the other tests' builds, a probe that ends can still take more than `PROBE_LIMIT`,
/// and a probe stopped for that isn't one that loops.
const AGAIN_LIMIT: Duration = Duration::from_secs(20);

fn probe(binary: &Binary, cwd: &Path, test: &str, env: &[(&str, String)]) -> Probed {
    probe_within(binary, cwd, test, env, PROBE_LIMIT)
}

fn probe_within(
    binary: &Binary,
    cwd: &Path,
    test: &str,
    env: &[(&str, String)],
    limit: Duration,
) -> Probed {
    let outcome = testrun::run(binary, cwd, &[test, "--nocapture"], env, limit);
    let lines = outcome
        .stdout
        .lines()
        .filter(|line| {
            line.split_once(": ")
                .is_some_and(|(x, _)| x.parse::<i32>().is_ok())
        })
        .map(str::to_string)
        .collect();
    Probed {
        lines,
        finished: outcome.passed,
    }
}

#[test]
fn every_card_claim_behaves_as_its_mutant_does() {
    std::env::set_var("MUTASTIC_EXE", env!("CARGO_BIN_EXE_mutastic"));
    let truth = common::own_copy("truth", "truth");
    let project = workspace::read(&truth.display().to_string()).unwrap();
    let found = engine::find(&project, sites::ALL);
    assert!(found.mutants.len() > 40, "{} mutants", found.mutants.len());
    let all: BTreeSet<usize> = (0..found.mutants.len()).collect();
    let built = compile::build(&project, &found, &all, &BTreeSet::new(), &|_| {}).unwrap();
    // Only the operators that lean on the build may make a mutant that doesn't compile.
    let wrongly_unviable: Vec<String> = built
        .unviable
        .iter()
        .filter(|(&index, _)| !ROLLBACK.contains(&found.mutants[index].operator))
        .map(|(&index, error)| format!("{} {error}", found.mutants[index].operator))
        .collect();
    assert!(
        wrongly_unviable.is_empty(),
        "every mutant of these operators compiles: {wrongly_unviable:?}"
    );
    let viable: Vec<&sites::Mutant> = found
        .mutants
        .iter()
        .enumerate()
        .filter(|(index, _)| !built.unviable.contains_key(index))
        .map(|(_, mutant)| mutant)
        .collect();
    let schema = built.artifacts.iter().find(|b| b.kind == "lib").unwrap();

    // The claims, each in a module of its own, a hundred to a crate. One crate of them all took
    // rustc 14 GB to build on Linux, and a mutant that changes one claim built it all again; this
    // way it builds the crate that claim is in, in a few seconds, and no crate takes 1 GB.
    let file = &found.files[0];
    // Lints are capped in mutastic's build, so a claim that divides by a constant zero compiles
    // there and panics when run; here too.
    let allow = "#[allow(warnings, unconditional_panic, arithmetic_overflow)]";
    let mut modules = vec![(0, format!("{allow}\nmod v0 {{\n{}\n}}\n", file.text))];
    for mutant in &viable {
        let (range, with) = mutant.claim();
        let mut text = file.text.clone();
        text.replace_range(range, &with);
        modules.push((
            mutant.ordinal,
            format!("{allow}\nmod v{} {{\n{text}\n}}\n", mutant.ordinal),
        ));
    }
    let dir = claims_dir();
    let chunks: Vec<&[(u32, String)]> = modules.chunks(CLAIMS_PER_CRATE).collect();
    let members: Vec<String> = (0..chunks.len()).map(|i| format!("\"c{i}\"")).collect();
    // No debug info: the claims are run, never debugged, and it's a third of rustc's memory.
    workspace::write_if_changed(
        &dir.join("Cargo.toml"),
        &format!(
            "[workspace]\nresolver = \"2\"\nmembers = [{}]\n\n[profile.dev]\ndebug = false\n",
            members.join(", ")
        ),
    )
    .unwrap();
    let mut crate_of = BTreeMap::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let member = dir.join(format!("c{i}"));
        workspace::write_if_changed(
            &member.join("Cargo.toml"),
            &format!("[package]\nname = \"claims{i}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
        )
        .unwrap();
        let text: String = chunk.iter().map(|(_, module)| module.as_str()).collect();
        workspace::write_if_changed(&member.join("src/lib.rs"), &text).unwrap();
        for (ordinal, _) in *chunk {
            crate_of.insert(*ordinal, format!("claims{i}"));
        }
    }
    let output = Command::new(workspace::cargo())
        .args([
            "test",
            "--no-run",
            "--workspace",
            "--lib",
            "--message-format=json",
        ])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        // Incremental builds of crates this size keep gigabytes, more with each change.
        .env("CARGO_INCREMENTAL", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let claims_binaries: BTreeMap<String, Binary> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|message| {
            let target = message["target"]["name"].as_str()?.to_string();
            let path = PathBuf::from(message["executable"].as_str()?);
            Some((
                target.clone(),
                Binary {
                    target,
                    kind: "lib".into(),
                    path,
                    env: Vec::new(),
                },
            ))
        })
        .collect();
    let claims_binary = |ordinal: u32| &claims_binaries[&crate_of[&ordinal]];

    let cwd = project.copy_dir().join(&project.package_dir);
    let ordinals: Vec<u32> = std::iter::once(0)
        .chain(viable.iter().map(|m| m.ordinal))
        .collect();
    let compared = testrun::parallel(&ordinals, 4, |&ordinal| {
        let mutant = probe(
            schema,
            &cwd,
            "tests::probe",
            &[("MUTASTIC_ACTIVE", ordinal.to_string())],
        );
        let claim = probe(
            claims_binary(ordinal),
            &dir,
            &format!("v{ordinal}::tests::probe"),
            &[],
        );
        (ordinal, mutant, claim)
    });
    // A pair that disagrees because one of them was stopped is run again, one probe at a time,
    // with longer to end: the mutants that loop forever do so both times.
    let compared: Vec<(u32, Probed, Probed)> = compared
        .into_iter()
        .map(|(ordinal, mutant, claim)| {
            if mutant.agrees(&claim) || (mutant.finished && claim.finished) {
                return (ordinal, mutant, claim);
            }
            let active = [("MUTASTIC_ACTIVE", ordinal.to_string())];
            let mutant = probe_within(schema, &cwd, "tests::probe", &active, AGAIN_LIMIT);
            let test = format!("v{ordinal}::tests::probe");
            let claim = probe_within(claims_binary(ordinal), &dir, &test, &[], AGAIN_LIMIT);
            (ordinal, mutant, claim)
        })
        .collect();
    let original = &compared[0].1;
    assert!(
        original.finished && original.lines.len() == 16,
        "the probe ran: {original:?}"
    );
    let mut wrong = Vec::new();
    let mut changed = 0;
    for (ordinal, mutant, claim) in &compared {
        if mutant != original {
            changed += 1;
        }
        if !mutant.agrees(claim) {
            let Some(m) = (*ordinal as usize)
                .checked_sub(1)
                .map(|i| &found.mutants[i])
            else {
                wrong.push(format!(
                    "the code without a mutant differs from its copy in the claims\n  code:   {mutant:?}\n  claims: {claim:?}"
                ));
                continue;
            };
            wrong.push(format!(
                "{} {} at line {}: the card says `{}`, but the mutant differs\n  mutant: {:?}\n  claim:  {:?}",
                m.id,
                m.operator,
                m.line,
                m.claim().1,
                mutant.lines.first(),
                claim.lines.first()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    skipped_as_equivalent_behave_as_the_original(&found, &compared);
    twins_behave_as_the_one_they_are_the_same_as(&found, &compared);
    // Most mutants change something the probe sees, so the comparison means something.
    assert!(
        changed * 10 > compared.len() * 8,
        "{changed} of {}",
        compared.len()
    );
}

/// A twin behaves as the mutant it's the same as on every input the probe gives: it doesn't run,
/// and that one's result is its own, so a twin that isn't one would hide a mutant a test could
/// catch. The same code made by two operators, and the changes to a comparison of an unsigned
/// value with 0 that agree for 0 and above, are each found.
#[expect(
    clippy::expect_used,
    reason = "a test's helper: its expect is the test's assertion"
)]
fn twins_behave_as_the_one_they_are_the_same_as(
    found: &sites::Crate,
    compared: &[(u32, Probed, Probed)],
) {
    let mutant_of = |ordinal: u32| &found.mutants[ordinal as usize - 1];
    let function_of = |ordinal: u32| found.functions[mutant_of(ordinal).function].name.as_str();
    let probed = |id: &str| {
        compared
            .iter()
            .skip(1)
            .find(|(ordinal, ..)| mutant_of(*ordinal).id == id)
    };
    let mut differ = Vec::new();
    let mut pairs = BTreeSet::new();
    for (ordinal, twin, _) in compared.iter().skip(1) {
        let mutant = mutant_of(*ordinal);
        let Some(partner) = sites::twins::partner_of(mutant) else {
            continue;
        };
        let (runs, runs_probed, _) = probed(partner).expect("the mutant a twin is the same as");
        let runs = mutant_of(*runs);
        assert!(
            runs.skipped.is_none() && runs.function == mutant.function,
            "{} is the same as {}, which doesn't run beside it",
            mutant.id,
            runs.id
        );
        if !twin.agrees(runs_probed) {
            differ.push(format!(
                "{} {} `{}` and {} {} `{}` in {}: {:?} and {:?}",
                mutant.id,
                mutant.operator,
                mutant.replacement,
                runs.id,
                runs.operator,
                runs.replacement,
                function_of(*ordinal),
                twin.lines.first(),
                runs_probed.lines.first()
            ));
        }
        pairs.insert(format!(
            "{} {} = {}",
            function_of(*ordinal),
            mutant.operator,
            runs.operator
        ));
    }
    assert!(
        differ.is_empty(),
        "twins that behave differently:\n{}",
        differ.join("\n")
    );
    // The same code: a returned comparison made `false` by both. The answers for 0 and above: `n
    // == 0` made `n >= 0`, and `(x as u8) > 0` made `>= 0`, are each always true.
    for pair in [
        "is_one mutastic/remove-conditional = mutastic/return-value",
        "unsigned_zero mutastic/comparison = mutastic/remove-conditional",
        "unsigned_zero mutastic/remove-conditional = mutastic/boundary",
    ] {
        assert!(pairs.contains(pair), "{pair}: {pairs:?}");
    }
}

/// A mutant skipped as equivalent behaves as the original on every input the probe gives: a skip
/// whose mutant a test could catch hides a gap. The `NonZero*` zero checks are skipped, and their
/// near misses (a plain `u32`, a `NonZero*` against 1, a signed one below 0) run, and differ. So
/// are the comparisons inside a guard that their sides differ, and their near misses (a side
/// reassigned, another side, a guard on other sides, one that doesn't hold, floats) run. So are the
/// boundaries where both sides give the same value at the edge, and theirs (a branch that isn't a
/// side, a store of more, floats). So are the zero checks on values proved unsigned, and a signed
/// one's runs; the boundaries the test before them decides, and an undecided one runs; and
/// `cfg!(debug_assertions)` forced true, and forced false runs.
#[expect(
    clippy::expect_used,
    reason = "a test's helper: its expect is the test's assertion"
)]
fn skipped_as_equivalent_behave_as_the_original(
    found: &sites::Crate,
    compared: &[(u32, Probed, Probed)],
) {
    let original = &compared[0].1;
    let mutant_of = |ordinal: u32| &found.mutants[ordinal as usize - 1];
    let function_of = |ordinal: u32| found.functions[mutant_of(ordinal).function].name.as_str();
    let equivalent: Vec<&(u32, Probed, Probed)> = compared
        .iter()
        .skip(1)
        .filter(|(ordinal, ..)| {
            mutant_of(*ordinal)
                .skipped
                .as_deref()
                .is_some_and(|reason| reason.starts_with("equivalent:"))
        })
        .collect();
    let differ: Vec<String> = equivalent
        .iter()
        .filter(|(_, mutant, _)| !mutant.agrees(original))
        .map(|(ordinal, mutant, _)| {
            let m = mutant_of(*ordinal);
            format!(
                "{} {} `{}` in {}: {:?}",
                m.id,
                m.operator,
                m.replacement,
                function_of(*ordinal),
                mutant.lines.first()
            )
        })
        .collect();
    assert!(
        differ.is_empty(),
        "skipped as equivalent, but behaves differently:\n{}",
        differ.join("\n")
    );
    let skipped_in: BTreeSet<&str> = equivalent
        .iter()
        .map(|(ordinal, ..)| function_of(*ordinal))
        .collect();
    for function in [
        "per_part",
        "not_zero_flipped",
        "above_zero",
        "share",
        "below_zero",
        "newer",
        "sign_of",
        "order_of",
        "rising",
        "above_nought",
        "kept_max",
        "smaller",
        "fee_floor",
        "raised",
        "decided_or",
        "decided_and",
        "unsigned_zero",
        "unsigned_more",
        "debug_checked",
    ] {
        assert!(skipped_in.contains(function), "{function}: {skipped_in:?}");
    }
    // The signed near miss, `x == 0` made `x <= 0`, runs, and differs below 0.
    let signed = compared
        .iter()
        .skip(1)
        .find(|(ordinal, ..)| {
            function_of(*ordinal) == "unsigned_zero"
                && mutant_of(*ordinal).replacement == "(x) <= (0)"
        })
        .expect("unsigned_zero's signed `x == 0` made `<=`");
    assert!(
        mutant_of(signed.0).skipped.is_none() && !signed.1.agrees(original),
        "a signed zero check made `<=` runs, and differs"
    );
    // `cfg!(debug_assertions)` forced false, the other way from the profile, runs, and differs.
    let forced_off = compared
        .iter()
        .skip(1)
        .find(|(ordinal, ..)| {
            function_of(*ordinal) == "debug_checked"
                && mutant_of(*ordinal).operator == sites::REMOVE_CONDITIONAL
                && mutant_of(*ordinal).replacement == "false"
        })
        .expect("debug_checked's condition forced false");
    assert!(
        mutant_of(forced_off.0).skipped.is_none() && !forced_off.1.agrees(original),
        "debug_checked's condition forced false runs, and differs"
    );
    let boundary_in = |function: &str| {
        compared
            .iter()
            .skip(1)
            .find(|(ordinal, ..)| {
                function_of(*ordinal) == function && mutant_of(*ordinal).operator == sites::BOUNDARY
            })
            .unwrap_or_else(|| panic!("{function} has a boundary"))
    };
    for function in [
        "reassigned",
        "other_side",
        "other_guard",
        "not_dominating",
        "not_a_side",
        "stored_more",
    ] {
        let (ordinal, mutant, _) = boundary_in(function);
        assert!(
            mutant_of(*ordinal).skipped.is_none() && !mutant.agrees(original),
            "{function}'s boundary runs, and differs: skipped {:?}, agrees {}",
            mutant_of(*ordinal).skipped,
            mutant.agrees(original)
        );
    }
    for function in ["float_below", "smaller_float"] {
        let (ordinal, ..) = boundary_in(function);
        assert!(
            mutant_of(*ordinal).skipped.is_none(),
            "{function}: a boundary on floats runs"
        );
    }
    for function in ["per_part_u32", "is_one", "below_zero"] {
        let never = compared
            .iter()
            .skip(1)
            .find(|(ordinal, ..)| {
                function_of(*ordinal) == function && mutant_of(*ordinal).replacement == "false"
            })
            .unwrap_or_else(|| panic!("{function} has a condition made false"));
        assert!(
            mutant_of(never.0).skipped.is_none() && !never.1.agrees(original),
            "{function}'s condition made false runs, and differs"
        );
    }
}

/// Where the claims crate is built: under the workspace's own `target`, written over by each run,
/// so repeated runs don't grow it and `cargo clean` removes it; one place for each run of this
/// test at once.
fn claims_dir() -> PathBuf {
    common::slot(Path::new(env!("CARGO_TARGET_TMPDIR")), "truth-claims").0
}

/// A copy of a fixture this test process has to itself, to paste tests into.
fn copy_of(name: &str) -> PathBuf {
    common::own_copy(name, &format!("truth-suggested-{name}"))
}

fn mutastic_in(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = common::mutastic_command()
        .args(args)
        .current_dir(dir)
        .env_remove("MUTASTIC_FORMAT")
        .env_remove("MUTASTIC_AGENT")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr),
    )
}

/// `code` pasted into the module `module` names in `text`: after the brace that opens it, found by
/// each of its names in turn (the first may be the file's own module, with no `mod` line); or, when
/// there's no such module, in a new test module at the end, as the card says.
fn pasted(text: &str, module: &str, code: &str) -> String {
    let names: Vec<&str> = module.split("::").collect();
    let mut at = 0;
    let mut opened = false;
    for name in &names {
        let open = format!("mod {name} {{");
        opened = match text[at..].find(&open) {
            Some(found) => {
                at += found + open.len();
                true
            }
            None => false,
        };
    }
    if opened {
        format!("{}\n{code}{}", &text[..at], &text[at..])
    } else {
        format!("{text}\n#[cfg(test)]\nmod tests {{\n{code}}}\n")
    }
}

/// Runs `dir` with `operators`, pastes every test its cards suggest into its module, and checks
/// they compile, pass as the code is (or `verify` couldn't run), and catch the mutants they were
/// found for. Gives the events that had one.
fn suggested_tests_hold(dir: &Path, operators: &str) -> Vec<serde_json::Value> {
    let (_, jsonl) = mutastic_in(
        dir,
        &[
            "run",
            "--format=jsonl",
            "--report=none",
            &format!("--operators={operators}"),
        ],
    );
    let suggested: Vec<serde_json::Value> = jsonl
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|event| event.get("suggestedTest").is_some())
        .collect();
    let mut by_place: BTreeMap<(String, String), BTreeMap<String, String>> = BTreeMap::new();
    for event in &suggested {
        let test = &event["suggestedTest"];
        let indented: String = test["code"]
            .as_str()
            .unwrap()
            .lines()
            .map(|line| format!("    {line}\n"))
            .collect();
        by_place
            .entry((
                event["location"]["file"].as_str().unwrap().to_string(),
                test["testClass"].as_str().unwrap().to_string(),
            ))
            .or_default()
            .insert(test["name"].as_str().unwrap().to_string(), indented);
    }
    for ((file, module), tests) in &by_place {
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let code: String = tests.values().cloned().collect();
        std::fs::write(&path, pasted(&text, module, &code)).unwrap();
    }
    if suggested.is_empty() {
        return suggested;
    }
    let ids: Vec<&str> = suggested
        .iter()
        .map(|event| event["id"].as_str().unwrap())
        .collect();
    let (code, out) = mutastic_in(dir, &["verify", &ids.join(",")]);
    assert_eq!(
        code, 0,
        "every suggested test compiles, passes and catches: {out}"
    );
    for id in ids {
        assert!(
            out.contains(&format!("mutastic: {id} is caught by ")),
            "{out}"
        );
    }
    suggested
}

/// A suggested test says something true. Pasted into its module, every test the fixtures' cards
/// suggest compiles, passes as the code is, and catches the mutants it was found for; and a
/// function that answers one call two ways gets none.
#[test]
fn every_suggested_test_compiles_and_catches_its_mutant() {
    for (name, operators, least) in [
        ("pricing", "defaults", 1),
        ("suggestions", "defaults", 3),
        ("operators", "extended", 10),
    ] {
        let dir = copy_of(name);
        let suggested = suggested_tests_hold(&dir, operators);
        assert!(suggested.len() >= least, "{name}: {}", suggested.len());
        if name == "suggestions" {
            names_the_values_the_source_names(&suggested);
        }
        assert!(
            suggested
                .iter()
                .all(|e| e["location"]["method"] != "jitter"),
            "a clock's answer can't be pinned"
        );
    }
}

/// A suggested test says a value the way the source does: a `const` the comparison reads is
/// passed by name, its value in the comment, and a field the receiver is made with has the value
/// the covering test makes it with; each test is named for it.
fn names_the_values_the_source_names(suggested: &[serde_json::Value]) {
    let code = |function: &str| -> Vec<String> {
        suggested
            .iter()
            .filter(|e| e["location"]["method"] == function)
            .map(|e| e["suggestedTest"]["code"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(
        code("discount").contains(
            &"#[test]\nfn discount_at_free_from() {\n    assert_eq!(discount(FREE_FROM), 10); // FREE_FROM = 100 · today 10 · with this mutant 0\n}".to_string()
        ),
        "{:?}",
        code("discount")
    );
    // The receiver is made as the covering test makes it, and its field's value is the test's.
    assert!(
        code("is_free").contains(
            &"#[test]\nfn is_free_at_free_from() {\n    let delivery = Delivery { free_from: 20 }; // as delivery::tests::big_orders_go_free builds it\n    assert!(delivery.is_free(20)); // total == free_from · today true · with this mutant false\n}".to_string()
        ),
        "{:?}",
        code("is_free")
    );
}

/// The library `cargo new --lib` makes: its test calls `add(2, 2)`, which can't tell `+` from `*`,
/// and the card gives a call that can, with the values running it gave.
#[test]
fn a_new_librarys_add_gets_a_test_that_tells_plus_from_times() {
    let dir = std::env::temp_dir().join(format!("mutastic-new-lib-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"mylib\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub fn add(left: u64, right: u64) -> u64 {\n    left + right\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn it_works() {\n        let result = add(2, 2);\n        assert_eq!(result, 4);\n    }\n}\n",
    )
    .unwrap();
    let suggested = suggested_tests_hold(&dir, "stronger");
    let times = suggested
        .iter()
        .find(|e| e["mutation"]["replacement"] == "*")
        .expect("+ becoming * is missed, and gets a test");
    assert_eq!(
        times["suggestedTest"]["code"],
        "#[test]\nfn add_with_left_2_and_right_0() {\n    assert_eq!(add(2, 0), 2); // today 2 · with this mutant 0\n}"
    );
    std::fs::remove_dir_all(&dir).ok();
}
