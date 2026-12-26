//! A run: the core's (`engine`), with what only the Rust edition knows of one. Cargo builds the
//! copy, libtest runs its tests, and a crash, an exit or a panic means what it does in Rust.

#![expect(
    clippy::disallowed_methods,
    reason = "the version of the RUSTC Cargo runs"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mutastic_core::engine::{self as core, Caught, Judgement, Running, Suggester};
use mutastic_core::parts::{Build as _, Built};

use crate::compile::{self, Binary};
use crate::failure::{Code, Failure};
use crate::rust_edition::Rust;
use crate::sites::{self, Crate, UnsafeMode};
use crate::testrun::{self, Outcome, Test};
use crate::workspace::{CargoProject as _, Project};

pub use mutastic_core::engine::{clock, not_a_mutant, source_line, Files};
pub use mutastic_core::progress::stopped_from_outside;
pub use mutastic_core::status::Status;

/// A run's tests, left out, and what each mutant did: the core's.
pub use mutastic_core::run::{Catches, LeftOut, MutantResult, Scope};

/// A run's result, with what the Rust edition knows of it ([`crate::rust_model::Run`]).
pub type Report = mutastic_core::run::Report<crate::rust_edition::Rust>;

/// What a run is asked to do, with how much unsafe code it mutates.
pub type Options = core::Options<UnsafeMode>;

/// What a run tells the person watching, as it goes, as the core's progress takes it.
pub type Progress<'a> = mutastic_core::progress::Step<'a, crate::rust_edition::Rust>;

/// Whether `--exclude-tests` leaves a test out: its name as a run shows it, or a module above it.
pub fn leaves_out(left_out: &[LeftOut], test: &str) -> bool {
    core::leaves_out::<Rust>(left_out, test)
}

/// The tests the run leaves out, each checked against `tests`, every test the package has.
pub fn checked(left_out: &[LeftOut], tests: &BTreeSet<String>) -> Vec<LeftOut> {
    core::checked::<Rust>(left_out, tests)
}

/// Every mutant `operators` make in `project`, unsafe code left alone.
pub fn find(project: &Project, operators: &[&str]) -> Crate {
    find_with(project, operators, UnsafeMode::Skip)
}

/// Every mutant `operators` make in `project`, with unsafe code as `mode` says.
pub fn find_with(project: &Project, operators: &[&str], mode: UnsafeMode) -> Crate {
    sites::Sites { unsafe_mode: mode }.of(project, operators)
}

/// Every mutant, under every operator mutastic has, unsafe code included: what an id can name.
pub fn find_all(project: &Project) -> Crate {
    let all: Vec<&str> = sites::ALL
        .iter()
        .copied()
        .chain(crate::callrules::loaded().iter().map(|rule| rule.id))
        .collect();
    find_with(project, &all, UnsafeMode::All)
}

/// Runs mutastic on `project` with `options`, telling `progress` how it goes, and gives the
/// report.
pub fn run(
    project: &Project,
    options: &Options,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Report, Failure> {
    core::run(&Rust, project, options, progress)
}

/// `mutants --estimate`: what a mutant at each site is expected to take.
pub fn estimate(
    project: &Project,
    options: &Options,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<BTreeMap<String, Duration>, Failure> {
    core::estimate(&Rust, project, options, progress)
}

/// The mutants a run finds, with what the project decided not to test skipped, and the ids of
/// the ignores that no longer hold.
pub fn find_for_run(project: &Project, options: &Options) -> Result<(Crate, Vec<String>), Failure> {
    core::find_for_run(&Rust, project, options)
}

impl Running for Rust {
    type BuildExt = compile::Cargo;
    type Own = UnsafeMode;
    /// The library's tests first, then each target's by name.
    type Rank = (bool, String, String);

    const ONE_AT_A_TIME: &'static str = "--test-threads=1";
    const UNCAPTURED: &'static str = "--nocapture";

    fn find(
        &self,
        project: &Project,
        operators: &[&str],
        own: &UnsafeMode,
    ) -> Result<Crate, Failure> {
        Ok(find_with(project, operators, *own))
    }

    fn find_all(&self, project: &Project) -> Result<Crate, Failure> {
        Ok(find_all(project))
    }

    fn build(
        &self,
        project: &Project,
        found: &Crate,
        live: &BTreeSet<usize>,
        recorders: &BTreeSet<usize>,
        progress: &(dyn Fn(mutastic_core::parts::Building) + Sync),
    ) -> Result<Built<Binary, compile::Cargo>, Failure> {
        compile::Build { recorders }.build(project, found, live, progress)
    }

    /// The `cfg`s the package's last build in the copy had, which the wrapper keeps.
    fn judged(&self, project: &Project) -> Option<String> {
        crate::cfg::recorded(&project.cfg_record())
    }

    /// Holds the `cfg`s the copy's build had (the wrapper keeps them as it compiles the package) to
    /// `judged`, the ones the mutants were found with. A build that was fresh from before they were
    /// kept is compiled again, its crate roots touched, so it keeps them; once only, so a build that
    /// can't keep them doesn't compile twice every run.
    fn judge(
        &self,
        project: &Project,
        judged: Option<&str>,
        found: &Crate,
        built: &mut Built<Binary, compile::Cargo>,
        rebuild: &dyn Fn() -> Result<Built<Binary, compile::Cargo>, Failure>,
        refind: &dyn Fn() -> Result<Crate, Failure>,
    ) -> Result<Judgement, Failure> {
        let record = project.cfg_record();
        if !record.exists() && touch_roots(project) {
            *built = rebuild()?;
            if !record.exists() {
                let kept = record.parent().map(std::fs::create_dir_all);
                if kept.is_some_and(|made| made.is_ok()) {
                    std::fs::write(&record, "").ok();
                }
            }
        }
        let Some(seen) = crate::cfg::recorded(&record) else {
            return Ok(Judgement::Kept);
        };
        if judged == Some(seen.as_str()) {
            return Ok(Judgement::Kept);
        }
        let refound = refind()?;
        let ids =
            |found: &Crate| -> Vec<String> { found.mutants.iter().map(|m| m.id.clone()).collect() };
        if ids(&refound) == ids(found) {
            Ok(Judgement::Recounted(refound.not_built))
        } else {
            Ok(Judgement::Again)
        }
    }

    /// A rule names a function by its path in the crate, as `generated::checksum`,
    /// `crate::generated::checksum` or, with the crate's name, `shop::generated::checksum`.
    fn rule_paths(&self, project: &Project, path: &str) -> Vec<String> {
        rule_paths(&project.ext.crate_name, path)
    }

    /// A statement removed whose call an `output:` rule names, `audit::record(&order);` or
    /// `metrics::counter!("orders").increment(1);`.
    fn output_call<'t>(&self, mutant: &sites::Mutant, statement: &'t str) -> Option<&'t str> {
        (mutant.operator == sites::REMOVE_VOID_CALL).then(|| called_path(statement))
    }

    fn properties(&self, project: &Project) -> Option<serde_json::Value> {
        crate::properties::started(project)
    }

    fn profile(built: &compile::Cargo) -> &serde_json::Value {
        &built.profile
    }

    fn names(
        &self,
        artifacts: &[Binary],
        cwd: &Path,
    ) -> Result<mutastic_core::gate::Names, Failure> {
        testrun::names_of(artifacts, cwd).map_err(|error| Code::Other.with(error))
    }

    /// The package has tests, and every one is `#[ignore]`d, so none ran: as the Java edition stops
    /// a run whose module has test classes none of which ran. Scored, that would be every mutant
    /// not covered, a 0% that reads as tests that don't reach the code. A package with no tests at
    /// all isn't an error: its mutants are not covered, and the summary says so.
    fn no_tests_ran(&self, project: &Project, ignored: usize) -> Failure {
        Code::NoTests.with(format!(
            "no test ran in {}, so there's nothing to judge a mutant by. mutastic runs the tests \
             `cargo test` runs, and {}: take the #[ignore] off one that calls this code, or write \
             one",
            project.package,
            if ignored == 1 {
                "its only test is #[ignore]d".to_string()
            } else {
                format!("all {ignored} of its tests are #[ignore]d")
            }
        ))
    }

    /// The tests ran and passed, and the coverage pass recorded none of the code with mutants, in a
    /// run of every mutant: as the Java edition stops such a run, since scored it would be every
    /// mutant not covered, which measures nothing.
    fn nothing_covered(&self, project: &Project, tests: usize, functions: usize) -> Failure {
        Code::NothingCovered.with(format!(
            "{} ran and passed in {}, but {} the {}, so a score would measure nothing: every mutant \
             would read as reached by no test. Write a #[test] that calls this code",
            if tests == 1 {
                "1 test".to_string()
            } else {
                format!("{tests} tests")
            },
            project.package,
            if tests == 1 {
                "it reached none of"
            } else {
                "none of them reached any of"
            },
            if functions == 1 {
                "only function with mutants".to_string()
            } else {
                format!("{functions} functions with mutants")
            }
        ))
    }

    fn tests_fail(
        &self,
        project: &Project,
        failing: &[(&Binary, &Test, &Outcome)],
        log: &Path,
    ) -> Failure {
        let named: Vec<crate::flaky::Red> = failing
            .iter()
            .map(|&(binary, test, outcome)| {
                let output = format!("{}\n{}", outcome.stdout, outcome.stderr);
                // A proptest from before 1.7 takes no seed: its command can't repeat the draw.
                let seeded =
                    crate::flaky::seeded(&output) && crate::properties::seeds_proptest(project);
                let command = rerun(project, binary, &test.name);
                crate::flaky::Red {
                    display: test.display.clone(),
                    timed_out: outcome.timed_out,
                    stopped: crate::flaky::stopped(outcome),
                    panic: crate::flaky::panic_message(&output),
                    rerun: if seeded {
                        format!(
                            "PROPTEST_RNG_SEED={} {command}",
                            crate::properties::PROPTEST_SEED
                        )
                    } else {
                        command
                    },
                    seeded,
                    case: crate::cases::of(project, &test.display),
                }
            })
            .collect();
        // From where the person is, as they'd open it.
        let here = std::env::current_dir().unwrap_or_else(|_| project.workspace.clone());
        let shown = crate::workspace::shown(&here, log);
        crate::flaky::code(&named).with(crate::flaky::failed_message(&named, Path::new(&shown)))
    }

    /// The panic's message, as a red baseline says it.
    fn failed_with(&self, _: &Test, output: &str) -> Option<String> {
        crate::flaky::panic_message(output)
    }

    fn flaky(
        &self,
        project: &Project,
        found: &Crate,
        binary: &Binary,
        test: &Test,
        reached: &BTreeSet<usize>,
    ) -> crate::flaky::Flaky {
        let sources = crate::flaky::test_sources(
            found,
            &project.workspace.join(&project.package_dir),
            &binary.kind,
            &binary.target,
        );
        crate::flaky::Flaky {
            test: test.display.clone(),
            fails_alone: false,
            reaches: crate::flaky::reaches(found, reached),
            reaches_in_test: crate::flaky::reaches_in_test(&sources, &test.name),
            stopped: None,
        }
    }

    fn toolchain(&self) -> String {
        rustc_version()
    }

    fn test_threads(&self) -> usize {
        crate::limits::test_threads()
    }

    fn rank(&self, built: &Binary) -> (bool, String, String) {
        (
            built.kind != "lib",
            built.target.clone(),
            built.kind.clone(),
        )
    }

    fn running(&self, stdout: &str) -> Option<String> {
        testrun::running(stdout)
    }

    /// What a crash means. A safe mutant that crashes the process was caught, but by the crash, not
    /// a test's check, so no test is named. Near unsafe code a crash may be undefined behaviour,
    /// and a crash in std's own check of an unsafe precondition is std's catch: neither is in the
    /// score.
    fn crashed(
        &self,
        result: &mut MutantResult,
        near_unsafe: Option<&str>,
        first: &Outcome,
        again: &Outcome,
    ) {
        let signal = first
            .signal
            .or(again.signal)
            .map_or("an abnormal exit".to_string(), testrun::signal_name);
        let output = format!("{}\n{}", again.stdout, again.stderr);
        if output.contains("unsafe precondition(s) violated") {
            result.status = Status::RuntimeError;
            result.reason = Some(format!(
                "crash: std's debug check of an unsafe precondition stopped it ({signal}), not a \
                 test"
            ));
        } else if let Some(near) = near_unsafe {
            result.status = Status::RuntimeError;
            result.reason = Some(format!(
                "crash: {signal} {near}, which may be undefined behaviour"
            ));
        } else if output.contains("panic in a function that cannot unwind") {
            result.status = Status::Killed;
            result.killed_with = Some(format!("crash: aborted at an FFI boundary ({signal})"));
        } else {
            result.status = Status::Killed;
            result.killed_with = Some(format!("crash: {signal}"));
        }
    }

    /// The panic's message and whether an assertion made it; a property's failing input, as the
    /// person's shrinking left it; and whose code panicked, its file from the package, or from the
    /// workspace above it. All of the test `name`'s own failure: another test that failed beside it
    /// prints its own section, and a field read from it would describe a different failure.
    fn caught(&self, cwd: &Path, name: Option<&str>, output: &str) -> Caught {
        let input = name.and_then(|name| crate::properties::failing_input(output, name));
        let own = name.map_or(output, |name| crate::properties::section(output, name));
        let roots: Vec<&Path> = cwd.ancestors().collect();
        Caught {
            with: match testrun::language_panic(own) {
                Some(message) => format!("panic: {message}"),
                None => "panic".into(),
            },
            by_assertion: testrun::assertion_failed(own),
            input,
            origin: name.map(|name| crate::origin::of(output, name, &roots).to_string()),
        }
    }

    fn listed(&self, function: &crate::sites::Function, tests: &mut [String]) {
        listed(&function.module, tests);
    }

    fn suggester<'a>(
        &'a self,
        project: &Project,
        found: &'a Crate,
        built: &'a Built<Binary, compile::Cargo>,
        options: &Options,
    ) -> Option<Suggester<'a>> {
        let suggester = Suggestions::new(project, found, built, options)?;
        Some(Box::new(move |result| suggester.suggest(result)))
    }

    fn run_ext(
        &self,
        rustc: String,
        built: Option<&compile::Cargo>,
        unsafe_mode: &UnsafeMode,
    ) -> crate::rust_model::Run {
        crate::rust_model::Run {
            rustc,
            unsafe_mode: *unsafe_mode,
            profile: match built {
                Some(built) => built.profile.clone(),
                // Nothing was built, so Cargo reported nothing: only what mutastic's own profile
                // forces.
                None => serde_json::json!({ "overflow_checks": true, "debug_assertions": true }),
            },
        }
    }
}

/// The paths a rule names a function at `path` by, in the crate `crate_name`.
fn rule_paths(crate_name: &str, path: &str) -> Vec<String> {
    vec![
        path.to_string(),
        format!("crate::{path}"),
        format!("{crate_name}::{path}"),
    ]
}

/// Marks the package's crate roots in the copy as changed now, so Cargo compiles the package
/// again: whether any was.
fn touch_roots(project: &Project) -> bool {
    let copy = project.copy_dir();
    let now = std::time::SystemTime::now();
    project
        .roots
        .iter()
        .filter(|root| {
            std::fs::File::options()
                .append(true)
                .open(copy.join(root))
                .and_then(|file| file.set_modified(now))
                .is_ok()
        })
        .count()
        > 0
}

/// The path a statement starts by calling, `audit::record` of `audit::record(&order);` and
/// `metrics::counter` of `metrics::counter!("orders").increment(1);`: empty when it starts with
/// anything else, a method called on a value or an assignment.
fn called_path(statement: &str) -> &str {
    let statement = statement.trim_start();
    let end = statement
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
        .unwrap_or(statement.len());
    let path = statement[..end].trim_end_matches(':');
    let rest = statement[end..].trim_start();
    if rest.starts_with('(') || rest.starts_with('!') {
        path
    } else {
        ""
    }
}

/// The command that runs one test alone, as Cargo runs it: its target, then its exact name.
fn rerun(project: &Project, binary: &crate::compile::Binary, name: &str) -> String {
    let target = match binary.kind.as_str() {
        "lib" => "--lib".to_string(),
        kind => format!("--{kind} {}", binary.target),
    };
    project.cargo_command("test", &format!("{target} -- --exact {name}"))
}

/// What looks for a test that catches a missed mutant whose function has a probe, as the mutant
/// finishes: by running the probe on candidate inputs, as the code is and with the mutant in.
struct Suggestions<'a> {
    found: &'a Crate,
    built: &'a Built<Binary, compile::Cargo>,
    /// The probes in the build, by libtest's name, with the binary each is in.
    probes: BTreeMap<String, usize>,
    /// Where the probes write what they found.
    dir: PathBuf,
    cwd: PathBuf,
}

impl<'a> Suggestions<'a> {
    /// `None` when the run doesn't look, or no function has a probe.
    fn new(
        project: &Project,
        found: &'a Crate,
        built: &'a Built<Binary, compile::Cargo>,
        options: &Options,
    ) -> Option<Suggestions<'a>> {
        if !options.suggestions || built.ext.probes.is_empty() {
            return None;
        }
        let cwd = project.copy_dir().join(&project.package_dir);
        let dir = project.mutastic_dir().join("probes");
        std::fs::create_dir_all(&dir).ok()?;
        Some(Suggestions {
            found,
            built,
            probes: testrun::probes(&built.artifacts, &cwd),
            dir,
            cwd,
        })
    }

    /// A test that would catch `result`'s mutant, when it's missed and its function has a probe;
    /// and for a mutant no test reaches, the call to start its function's first test with, found
    /// the same way, as the Java edition finds a starting point.
    fn suggest(&self, result: &MutantResult) -> Option<crate::suggest::Suggestion> {
        if !matches!(result.status, Status::Survived | Status::NoCoverage) {
            return None;
        }
        let found = self.found;
        let mutant = &found.mutants[result.mutant];
        if !self.built.ext.probes.contains(&mutant.function) {
            return None;
        }
        let function = &found.functions[mutant.function];
        // No starting point is offered for the crate's own function, so none is looked for.
        if result.status == Status::NoCoverage && !function.public {
            return None;
        }
        let callable = function.ext.callable.as_ref()?;
        let name = callable.probe_name(function.ordinal);
        let &binary = self.probes.get(&name)?;
        let line = source_line(found, result.mutant);
        let text = found
            .files
            .iter()
            .find(|file| file.path == mutant.file)
            .map_or("", |file| file.text.as_str());
        let mut constants = crate::suggest::constants(&line);
        constants.extend(crate::suggest::named_constants(&line, text));
        // First with the receiver made as a covering test makes it, when one does.
        let made = crate::suggest::built(callable, &result.covered_by);
        let mut candidates = made.as_ref().map_or_else(Vec::new, |made| {
            crate::suggest::candidates_made(
                &callable.types(),
                &constants,
                &result.inputs,
                &made.values,
            )
        });
        candidates.extend(crate::suggest::candidates(
            &callable.types(),
            &constants,
            &result.inputs,
        ));
        let probe = crate::suggest::Probe {
            binary: &self.built.artifacts[binary],
            cwd: &self.cwd,
            name: &name,
        };
        crate::suggest::find(&probe, &self.dir, mutant.ordinal, &candidates).map(|mut found| {
            found.built_by = made
                .filter(|made| found.values.starts_with(&made.values))
                .map(|made| made.test);
            found
        })
    }
}

/// The compiler's version, `1.83.0`, from `--version` of `RUSTC` or else `rustc`; `unknown` when
/// it can't be read.
pub fn rustc_version() -> String {
    std::process::Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into()))
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.split_whitespace().nth(1).map(str::to_string))
        .unwrap_or_else(|| "unknown".into())
}

/// The covering tests in the order the cards list them, as the Java edition lists them: the
/// mutant's own test module's first (`pricing::tests::…` for a function in `pricing`), then by
/// name.
fn listed(module: &str, tests: &mut [String]) {
    let own = if module.is_empty() {
        "tests::".to_string()
    } else {
        format!("{module}::tests::")
    };
    tests.sort_by(|a, b| (!a.starts_with(&own), a).cmp(&(!b.starts_with(&own), b)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_rules(rules: &[crate::config::Rule], crate_name: &str, found: &mut Crate) {
        core::apply_rules_with(
            rules,
            found,
            &|path| rule_paths(crate_name, path),
            &|mutant, statement| Rust.output_call(mutant, statement),
        );
    }

    /// `--exclude-tests` takes a test by the name a run shows, or a module of tests, whole: never
    /// part of a name.
    #[test]
    fn a_test_is_left_out_by_its_name_or_a_module_above_it() {
        let left_out = LeftOut::listed(
            &[crate::config::ExcludedTest {
                test: "pricing::tests".to_string(),
                reason: "shares a port".to_string(),
            }],
            &[
                "orders::rounds_up".to_string(),
                "pricing::tests".to_string(),
            ],
        );
        assert_eq!(
            LeftOut::names(&left_out),
            ["pricing::tests", "orders::rounds_up"],
            "the file's reason is kept for a test given twice"
        );
        assert_eq!(left_out[0].reason.as_deref(), Some("shares a port"));
        assert_eq!(left_out[1].reason, None);
        assert!(leaves_out(&left_out, "pricing::tests::big_orders"));
        assert!(leaves_out(&left_out, "pricing::tests::edge::at_a_hundred"));
        assert!(leaves_out(&left_out, "orders::rounds_up"));
        assert!(!leaves_out(&left_out, "pricing::tests_of_shipping::free"));
        assert!(!leaves_out(&left_out, "orders::rounds_up_twice"));
        assert!(!leaves_out(&left_out, "orders::rounds_down"));
        assert!(!leaves_out(&left_out, "tests::big_orders"));
        assert!(!leaves_out(&[], "pricing::tests::big_orders"));
    }

    #[test]
    fn a_name_that_matches_no_test_is_said_with_the_one_its_close_to() {
        let tests: BTreeSet<String> = ["pricing::tests::big_orders", "orders::rounds_up"]
            .map(str::to_string)
            .into();
        let given = [
            "pricing::tests",
            "orders::rounds_up",
            "pricing::tests::big_order",
            "pricing::test",
            "shipping",
        ]
        .map(str::to_string);
        let checked = checked(&LeftOut::listed(&[], &given), &tests);
        let said: Vec<(&str, bool, Option<&str>)> = checked
            .iter()
            .map(|name| (name.test.as_str(), name.matched, name.maybe.as_deref()))
            .collect();
        assert_eq!(
            said,
            [
                ("pricing::tests", true, None),
                ("orders::rounds_up", true, None),
                (
                    "pricing::tests::big_order",
                    false,
                    Some("pricing::tests::big_orders")
                ),
                ("pricing::test", false, Some("pricing::tests")),
                ("shipping", false, None),
            ]
        );
    }

    #[test]
    fn covering_tests_are_listed_own_module_first_then_by_name() {
        let mut tests = vec![
            "window::tests::b".to_string(),
            "pricing::tests::z".to_string(),
            "integration::a".to_string(),
            "pricing::tests::a".to_string(),
        ];
        listed("pricing", &mut tests);
        assert_eq!(
            tests,
            [
                "pricing::tests::a",
                "pricing::tests::z",
                "integration::a",
                "window::tests::b"
            ]
        );
        let mut root = vec!["other::tests::a".to_string(), "tests::b".to_string()];
        listed("", &mut root);
        assert_eq!(root, ["tests::b", "other::tests::a"]);
    }

    /// A `mutate:` rule takes back an arid skip, and only that: a `skip:` rule still skips.
    #[test]
    fn a_mutate_rule_takes_back_an_arid_skip() {
        let dir = std::env::temp_dir().join(format!("mutastic-rules-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let source = "pub fn told(b: i32) { eprintln!(\"{b}\"); }\n\
                      pub fn quiet(b: i32) { eprintln!(\"{b}\"); }\n";
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let found = sites::find(
            &dir,
            "shop",
            &[PathBuf::from("src/lib.rs")],
            &[sites::REMOVE_VOID_CALL],
        );
        std::fs::remove_dir_all(&dir).ok();
        let rule = |mutate: bool, target: &str| crate::config::Rule {
            mutate,
            target: target.into(),
            reason: "the log is what the operator reads".into(),
            ..crate::config::Rule::default()
        };
        let only = |target: &str, id: &str| crate::config::Rule {
            arid: vec![id.to_string()],
            ..rule(true, target)
        };
        let skipped = |rules: &[crate::config::Rule]| {
            let mut found = found.clone();
            apply_rules(rules, "shop", &mut found);
            found
                .mutants
                .iter()
                .map(|m| m.skipped.clone())
                .collect::<Vec<_>>()
        };
        let output = Some("arid: only writes output".to_string());
        assert_eq!(
            skipped(&[rule(true, "shop::told"), rule(false, "quiet")]),
            [None, output.clone()]
        );
        // An `arid:` list takes back only its rules' skips.
        assert_eq!(
            skipped(&[
                only("told", "mutastic:output"),
                only("quiet", "mutastic:null-checks")
            ]),
            [None, output.clone()]
        );
        // Two rules over the same code take back what either names.
        assert_eq!(
            skipped(&[
                only("quiet", "mutastic:null-checks"),
                only("quiet", "mutastic:output")
            ]),
            [output, None]
        );
    }

    /// A value a `let` works out only for a log line comes back with `mutastic:output`, the rule it
    /// belongs to, and with no list; another rule's list leaves it skipped.
    #[test]
    fn a_mutate_rule_takes_back_a_value_only_logged() {
        let dir =
            std::env::temp_dir().join(format!("mutastic-logged-rules-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let source =
            "pub fn timed(a: i64, b: i64) {\n    let d = a - b;\n    log::info!(\"{d}\");\n}\n";
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let found = sites::find(&dir, "shop", &[PathBuf::from("src/lib.rs")], &[sites::MATH]);
        std::fs::remove_dir_all(&dir).ok();
        let rule = |arid: &[&str]| crate::config::Rule {
            mutate: true,
            target: "shop::timed".into(),
            reason: "the log is what the operator reads".into(),
            arid: arid.iter().map(|id| id.to_string()).collect(),
            ..crate::config::Rule::default()
        };
        let skipped = |rules: &[crate::config::Rule]| {
            let mut found = found.clone();
            apply_rules(rules, "shop", &mut found);
            found
                .mutants
                .iter()
                .map(|m| m.skipped.clone())
                .collect::<Vec<_>>()
        };
        let logged = || vec![Some(crate::arid::ONLY_FEEDS_A_LOG_LINE.to_string())];
        assert_eq!(skipped(&[]), logged());
        assert_eq!(skipped(&[rule(&[])]), [None]);
        assert_eq!(skipped(&[rule(&["mutastic:output"])]), [None]);
        assert_eq!(skipped(&[rule(&["mutastic:null-checks"])]), logged());
    }

    /// An `output:` rule makes the statements that call what it names arid, with its reason, by
    /// the path as written; other calls stay counted, and a `mutate:` rule takes them back.
    #[test]
    fn an_output_rule_skips_the_calls_it_names() {
        let dir = std::env::temp_dir().join(format!("mutastic-own-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let source = "mod audit { pub fn record(_b: i32) {} pub fn keep(_b: i32) {} }\n\
                      use audit::record;\n\
                      pub fn told(b: i32) {\n\
                      audit::record(b);\n\
                      record(b + 1);\n\
                      crate::audit::record(b);\n\
                      audit::keep(b);\n\
                      }\n";
        std::fs::write(dir.join("src/lib.rs"), source).unwrap();
        let found = sites::find(
            &dir,
            "shop",
            &[PathBuf::from("src/lib.rs")],
            &[sites::REMOVE_VOID_CALL],
        );
        std::fs::remove_dir_all(&dir).ok();
        let own = crate::config::Rule {
            output: true,
            target: "crate::audit::record".into(),
            reason: "the audit trail".into(),
            ..crate::config::Rule::default()
        };
        let skipped = |rules: &[crate::config::Rule]| {
            let mut found = found.clone();
            apply_rules(rules, "shop", &mut found);
            found
                .mutants
                .iter()
                .map(|m| m.skipped.clone().unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            skipped(std::slice::from_ref(&own)),
            [
                "arid: only calls audit::record (the audit trail)",
                "arid: only calls record (the audit trail)",
                "arid: only calls crate::audit::record (the audit trail)",
                "",
            ]
        );
        assert_eq!(skipped(&[]), ["", "", "", ""]);
        let kept = crate::config::Rule {
            mutate: true,
            target: "told".into(),
            reason: "the audit is checked".into(),
            arid: vec!["mutastic:output".into()],
            ..crate::config::Rule::default()
        };
        assert_eq!(skipped(&[own, kept]), ["", "", "", ""]);
    }

    /// libtest's output when two tests catch a mutant, failing differently: one on its
    /// assertion, the other on the language's own overflow panic, each in its own section.
    const TWO_CATCHES: &str = "running 2 tests
tests::one_more_in_is_one_more_out --- FAILED
tests::zero_changes_nothing --- FAILED

failures:

---- tests::one_more_in_is_one_more_out stdout ----

thread 'tests::one_more_in_is_one_more_out' (410563793) panicked at src/lib.rs:13:14:
assertion `left == right` failed
  left: 9
 right: 11

one_more_in_is_one_more_out failed after 1 try (seed 0xe4ee532f7f54ef65)
  shrunk counterexample: 10, 0
                 pin it: .example((10_u64, 0_u64))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- tests::zero_changes_nothing stdout ----

thread 'tests::zero_changes_nothing' (410563794) panicked at src/lib.rs:18:62:
attempt to subtract with overflow

zero_changes_nothing failed after 1 try (seed 0x215d2dbcf4dd04d1)
  shrunk counterexample: 1
                 pin it: .example(1_u64)


failures:
    tests::one_more_in_is_one_more_out
    tests::zero_changes_nothing

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out
";

    /// Every field of a catch describes the one test named, never another that failed beside it:
    /// what it failed with, whether an assertion failed it, its input and the failure's origin.
    #[test]
    fn a_catch_is_described_by_its_own_tests_failure_alone() {
        let nowhere = Path::new("/nonexistent/mutastic");
        let asserted = Rust.caught(
            nowhere,
            Some("tests::one_more_in_is_one_more_out"),
            TWO_CATCHES,
        );
        assert_eq!(asserted.with, "panic");
        assert!(asserted.by_assertion);
        assert_eq!(asserted.input.as_deref(), Some("10, 0"));
        assert_eq!(asserted.origin.as_deref(), Some("assertion"));
        let overflowed = Rust.caught(nowhere, Some("tests::zero_changes_nothing"), TWO_CATCHES);
        assert_eq!(overflowed.with, "panic: attempt to subtract with overflow");
        assert!(!overflowed.by_assertion);
        assert_eq!(overflowed.input.as_deref(), Some("1"));
        assert_eq!(overflowed.origin.as_deref(), Some("unknown"));
    }

    /// The tests that start a process or wait on the clock: the end-to-end tier.
    mod e2e;
}
