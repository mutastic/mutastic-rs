//! The parts an edition plugs into a run, as traits: reading the project a command names
//! ([`ProjectReader`]), finding its mutants ([`SiteFinder`]), building them all at once
//! ([`Build`]), and listing and running its tests ([`TestRunner`]). The run around them (coverage,
//! each mutant against the tests that reach it, the guard and the report) is every edition's.
//!
//! Each part is generic over the edition's [`Extension`], so what it knows of a function, the
//! project or a run besides the core's model stays its own. The Rust edition's run goes through
//! them, and the Swift edition implements them for SwiftPM and Xcode; the parts have no language's
//! words in them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::edition::Extension;
use crate::failure::Failure;
use crate::project::Project;
use crate::sites::Crate;

/// Reads the project a command names, before anything runs there.
pub trait ProjectReader<X: Extension> {
    /// The project that holds `dir`, as the person gave it, or why there's none: no build tool's
    /// project there, several, or one this edition refuses, each a [`Failure`] with its code.
    fn read(&self, dir: &str) -> Result<Project<X>, Failure>;
}

/// Finds a project's mutants: every site each operator can change, from its source alone.
pub trait SiteFinder<X: Extension> {
    /// The mutants `operators` make in the project's source, by their ids, with their functions
    /// and files. Code the build doesn't compile gets none, and is counted in `not_built`. An
    /// edition whose finder is a program of its own fails when it can't run or be read: no mutants
    /// would pass for code with nothing to test.
    fn find(&self, project: &Project<X>, operators: &[&str]) -> Result<Crate<X>, Failure>;
}

/// Where a build is, for the run's progress line.
#[derive(Clone, Copy, Debug)]
pub struct Building<'a> {
    /// The build's step, in the build tool's word: `build`, or Cargo's `check`.
    pub step: &'a str,
    /// The round, from 1: a round that withdraws unviable mutants builds again.
    pub round: usize,
    /// The units the step has finished: crates, modules or targets.
    pub units: usize,
    /// The build tool's latest line.
    pub last: &'a str,
}

/// One round of a build.
#[derive(Clone, Debug)]
pub struct Round {
    /// The build's step, in the build tool's word.
    pub phase: &'static str,
    /// How long the round took.
    pub took: Duration,
    /// Mutants this round withdrew as unviable.
    pub withdrawn: usize,
    /// Errors blamed only on their whole function.
    pub by_function: usize,
}

/// What a build made: the test artifacts, the rounds it took, the mutants that didn't compile, and
/// what the edition's build knows besides (`ext`).
#[derive(Clone, Debug)]
pub struct Built<A, X = ()> {
    /// What the tests run from, in the order [`TestRunner::list`] numbers them.
    pub artifacts: Vec<A>,
    /// The build's rounds, in the order they ran.
    pub rounds: Vec<Round>,
    /// Each mutant that didn't compile, by its index in `Crate::mutants`, with the compiler's
    /// reason: withdrawn as `unviable:`.
    pub unviable: BTreeMap<usize, String>,
    /// What the edition's build knows besides: the Rust edition's, the profile Cargo built with
    /// and the probes that compiled.
    pub ext: X,
}

/// Builds every mutant into one build, each behind its own switch, and its tests with it.
pub trait Build<X: Extension> {
    /// What a test runs from: a test binary, an `.xctest` bundle, an `.xctestrun`.
    type Artifact;
    /// What the build knows besides its artifacts, rounds and unviable mutants.
    type Ext;

    /// Builds the project with the `live` mutants in, withdrawing each that doesn't compile and
    /// building again, telling `progress` where it is. A build that fails with no mutant to blame
    /// is a [`Failure`].
    fn build(
        &self,
        project: &Project<X>,
        found: &Crate<X>,
        live: &BTreeSet<usize>,
        progress: &(dyn Fn(Building) + Sync),
    ) -> Result<Built<Self::Artifact, Self::Ext>, Failure>;
}

/// One test, as its artifact runs it and as the run shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    /// Index into [`Built::artifacts`].
    pub artifact: usize,
    /// The name its test library runs it by, as the artifact lists it: `testBigOrders()`.
    pub name: String,
    /// The name the run shows: `pricing::big_orders`, `PricingTests/testBigOrders()`.
    pub display: String,
    /// The name its code gives it to be shown by, where it gives one and it isn't blank: Swift
    /// Testing's `@Test("big orders pay less")`. Named beside the test when it catches a mutant
    /// (decision 83).
    pub display_name: Option<String>,
}

/// What the build's switches do in one test process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switches<'a> {
    /// No mutant is live: the code as it is.
    Off,
    /// The mutant whose switch has this number is live, from 1 (`Mutant::ordinal`).
    Live(u32),
    /// No mutant is live, and the process writes each site it reaches, and the whole numbers each
    /// function is called with, to this file.
    Recording(&'a Path),
}

/// How a test process went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the tests passed.
    pub passed: bool,
    /// Whether the process ran past its time limit.
    pub timed_out: bool,
    /// Every test that failed, by the name the test library runs it by, in the order they
    /// finished.
    pub failures: Vec<String>,
    /// How the first failed: `assertion`, a `panic`, or `crash` for a process that died another
    /// way.
    pub failure: Option<String>,
    /// How long the process took.
    pub took: Duration,
    /// What the tests printed.
    pub stdout: String,
    /// What they printed to stderr.
    pub stderr: String,
    /// The signal that ended the process, when one did.
    pub signal: Option<i32>,
    /// The status the process exited with before the test library could say how the tests went.
    pub exited: Option<i32>,
    /// How many tests the test library said it started: none, when the process ran nothing, or
    /// died or stopped before it could say.
    pub started: usize,
    /// How many tests the test library said it skipped, as a disabled test or one that skips
    /// itself is: none started, yet the library said how each went.
    pub skipped: usize,
}

/// The reason a mutant whose tests didn't start is left out of the score.
pub const NONE_STARTED: &str = "not run: no test started";

impl Outcome {
    /// A run of no tests: nothing failed.
    pub fn passed() -> Outcome {
        Outcome {
            passed: true,
            ..Outcome::default()
        }
    }

    /// The first test that failed.
    pub fn failed(&self) -> Option<&str> {
        self.failures.first().map(String::as_str)
    }

    /// Whether no test started, though `baseline` of the same tests started with no mutant in. A
    /// process that ran nothing passes, and a mutant it was run for is neither caught nor missed:
    /// it's not run ([`NONE_STARTED`]).
    pub fn none_started(&self, baseline: usize) -> bool {
        self.started == 0 && baseline > 0
    }

    /// Whether the test library said nothing of any test it was given: none started and none was
    /// skipped, as when the process exited before it could say. Such a run passes, yet it ran
    /// nothing, so what it recorded says nothing of what the tests reach.
    pub fn said_nothing(&self) -> bool {
        self.started == 0 && self.skipped == 0
    }
}

/// Lists and runs the tests a build made.
pub trait TestRunner {
    /// What a test runs from, as the edition's [`Build`] makes it, shared by the workers.
    type Artifact: Sync;

    /// Every test in the artifacts that the project hasn't turned off, in the order the test
    /// library lists them.
    fn list(&self, artifacts: &[Self::Artifact], cwd: &Path) -> Result<Vec<Test>, Failure>;

    /// Runs `tests` of one artifact in one process, from `cwd`, with the build's switches set as
    /// `switches` says, stopped at `timeout`.
    fn run(
        &self,
        artifact: &Self::Artifact,
        cwd: &Path,
        tests: &[&str],
        switches: Switches,
        timeout: Duration,
    ) -> Outcome;

    /// [`run`](Self::run), with each test also stopped at its own limit in `each`, by name, once
    /// the run has gone on for [`FLOOR`](crate::limits::FLOOR), where the runner can tell which
    /// tests are running and since when: one at a time, or side by side when the test library
    /// starts them in an order the runner knows. A runner that can't tell keeps to `timeout`
    /// alone.
    fn run_each(
        &self,
        artifact: &Self::Artifact,
        cwd: &Path,
        tests: &[&str],
        switches: Switches,
        timeout: Duration,
        _each: &BTreeMap<String, Duration>,
    ) -> Outcome {
        self.run(artifact, cwd, tests, switches, timeout)
    }

    /// Where a test that `run` named lives in the project's source, when the runner can say: its
    /// file, from the workspace, for a flaky test's card.
    fn source_of(&self, _test: &Test) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::sites::{Change, Form, Function, Mutant};

    /// An edition of one file with one comparison, whose build makes one artifact holding two
    /// tests, one of which catches the mutant: what the traits ask of an edition, end to end.
    struct Toy;

    impl ProjectReader<()> for Toy {
        fn read(&self, dir: &str) -> Result<Project, Failure> {
            Ok(Project {
                given: dir.to_string(),
                workspace: PathBuf::from(dir),
                target: PathBuf::from(dir).join("target"),
                package: "toy".to_string(),
                package_dir: PathBuf::new(),
                roots: vec![PathBuf::from("Sources/Toy/Toy.swift")],
                ext: (),
            })
        }
    }

    impl SiteFinder<()> for Toy {
        fn find(&self, project: &Project, operators: &[&str]) -> Result<Crate, Failure> {
            let mut found = Crate::default();
            if !operators.contains(&"mutastic/boundary") {
                return Ok(found);
            }
            found.functions.push(Function {
                ordinal: 1,
                name: "discount".to_string(),
                path: "Toy.discount".to_string(),
                module: "Toy".to_string(),
                file: project.roots[0].clone(),
                range: 0..40,
                body_open: 30,
                numbers: vec![("total".to_string(), "Int".to_string())],
                public: true,
                ext: (),
            });
            found.mutants.push(Mutant {
                ordinal: 1,
                id: "m00000001".to_string(),
                fingerprint: String::new(),
                operator: "mutastic/boundary",
                change: Change::Boundary {
                    before: ">=".to_string(),
                    after: ">".to_string(),
                },
                file: project.roots[0].clone(),
                site: 32..42,
                caret: 38..40,
                replacement: "total > 100".to_string(),
                operands: vec!["total".to_string(), "100".to_string()],
                line: 2,
                column: 5,
                function: 0,
                near_unsafe: None,
                form: Form::Expression,
                claimed: None,
                skipped: None,
                twin_keys: Vec::new(),
            });
            Ok(found)
        }
    }

    impl Build<()> for Toy {
        type Artifact = &'static str;
        type Ext = ();

        fn build(
            &self,
            _project: &Project,
            found: &Crate,
            live: &BTreeSet<usize>,
            progress: &(dyn Fn(Building) + Sync),
        ) -> Result<Built<&'static str>, Failure> {
            progress(Building {
                step: "build",
                round: 1,
                units: found.files.len(),
                last: "Compiling Toy",
            });
            Ok(Built {
                artifacts: vec!["ToyTests.xctest"],
                rounds: vec![Round {
                    phase: "build",
                    took: Duration::ZERO,
                    withdrawn: 0,
                    by_function: 0,
                }],
                // Every live mutant but the first doesn't compile.
                unviable: live
                    .iter()
                    .filter(|&&mutant| mutant > 0)
                    .map(|&mutant| (mutant, "error: no such mutant".to_string()))
                    .collect(),
                ext: (),
            })
        }
    }

    impl TestRunner for Toy {
        type Artifact = &'static str;

        fn list(&self, artifacts: &[&'static str], _cwd: &Path) -> Result<Vec<Test>, Failure> {
            Ok(artifacts
                .iter()
                .enumerate()
                .flat_map(|(artifact, _)| {
                    ["testSmallOrders()", "testAtTheEdge()"].map(|name| Test {
                        artifact,
                        name: name.to_string(),
                        display: format!("ToyTests/{name}"),
                        display_name: None,
                    })
                })
                .collect())
        }

        fn run(
            &self,
            _artifact: &&'static str,
            _cwd: &Path,
            tests: &[&str],
            switches: Switches,
            _timeout: Duration,
        ) -> Outcome {
            let caught: Vec<String> = tests
                .iter()
                .filter(|test| switches == Switches::Live(1) && **test == "testAtTheEdge()")
                .map(|test| test.to_string())
                .collect();
            Outcome {
                passed: caught.is_empty(),
                failure: (!caught.is_empty()).then(|| "assertion".to_string()),
                failures: caught,
                started: tests.len(),
                ..Outcome::default()
            }
        }
    }

    /// Finds, builds, lists and runs as a run does, through the traits alone.
    fn caught_by<E>(edition: &E) -> Option<String>
    where
        E: ProjectReader<()>
            + SiteFinder<()>
            + Build<()>
            + TestRunner<Artifact = <E as Build<()>>::Artifact>,
    {
        let project = edition.read("toy").ok()?;
        let found = edition.find(&project, &["mutastic/boundary"]).ok()?;
        let built = edition
            .build(&project, &found, &BTreeSet::from([0, 1]), &|_| {})
            .ok()?;
        if built.unviable.keys().ne([&1]) {
            return None;
        }
        let tests = edition.list(&built.artifacts, &project.workspace).ok()?;
        let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
        let ordinal = found.mutants[0].ordinal;
        let outcome = edition.run(
            &built.artifacts[0],
            &project.workspace,
            &names,
            Switches::Live(ordinal),
            Duration::from_secs(1),
        );
        outcome.failed().map(str::to_string)
    }

    #[test]
    fn an_edition_runs_through_its_parts() {
        assert_eq!(caught_by(&Toy).as_deref(), Some("testAtTheEdge()"));
        let plain = Toy.run(
            &"ToyTests.xctest",
            Path::new("toy"),
            &["testAtTheEdge()"],
            Switches::Off,
            Duration::ZERO,
        );
        assert!(plain.passed);
        assert_eq!(
            Toy.source_of(&Test {
                artifact: 0,
                name: String::new(),
                display: String::new(),
                display_name: None,
            }),
            None
        );
    }

    #[test]
    fn a_run_that_started_no_test_is_not_run() {
        let nothing = Toy.run(
            &"ToyTests.xctest",
            Path::new("toy"),
            &[],
            Switches::Live(1),
            Duration::ZERO,
        );
        assert!(nothing.passed);
        assert_eq!(nothing.started, 0);
        assert!(nothing.none_started(2));
        assert!(!nothing.none_started(0));
        let both = Toy.run(
            &"ToyTests.xctest",
            Path::new("toy"),
            &["testSmallOrders()", "testAtTheEdge()"],
            Switches::Live(1),
            Duration::ZERO,
        );
        assert!(!both.none_started(2));
        assert!(nothing.said_nothing());
        assert!(!both.said_nothing());
        let skipped = Outcome {
            skipped: 1,
            ..Outcome::passed()
        };
        assert!(!skipped.said_nothing());
    }

    /// What an edition knows of a function, its project or a run, with no default.
    #[derive(Clone, Debug)]
    enum Given {}

    /// An edition whose extension's types have no default.
    enum Bare {}

    impl Extension for Bare {
        type Function = Given;
        type Project = Given;
        type Run = Given;
    }

    #[test]
    fn an_edition_finds_nothing_without_a_default_of_its_own() {
        let found: Crate<Bare> = Crate::default();
        assert!(found.mutants.is_empty() && found.functions.is_empty());
    }
}
