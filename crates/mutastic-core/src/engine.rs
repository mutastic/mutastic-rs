//! A run, as every edition makes it: find the mutants, build them all at once, record what each
//! test reaches, then run each mutant against only the tests that reach it, check every catch on
//! the code as it is, and leave out the tests the run can't trust.
//!
//! The parts an edition plugs in are its finder, its build and its test runner, and what only it
//! knows of a run besides is the rest of [`Running`]: how its build tool names a test's process
//! and its failures, what a crash means in its language, the tests it suggests, and its words for
//! a run that can't judge a mutant.

#![expect(
    clippy::disallowed_methods,
    reason = "the summary's time of day from date"
)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::config::{Configuring, Rule};
use crate::failure::{Code, Failure};
use crate::gate::Names;
use crate::guard::{Alone, Left, Tally, CATCHERS};
use crate::limits::Limits;
use crate::parts::{Building, Built, Outcome, Switches, Test, TestRunner};
use crate::progress::{Progressing, Step};
use crate::project::Project;
use crate::report::Reporting;
use crate::run::{
    Catches, Flaky, LeftOut, MutantResult, OrderDependent, Report, Scope, Suggestion,
};
use crate::shares::Shard;
use crate::since::ChangedLines;
use crate::sites::{Crate, Function, Mutant};
use crate::status::Status;
use crate::watch::History;

mod none_left;
mod settled;

/// What a run tells the person watching, as it goes.
pub type Progress<'a, E> = Step<'a, E>;

/// What a run is asked to do. `O` is what only the edition's run is asked besides
/// ([`Running::Own`]).
#[derive(Clone, Debug)]
pub struct Options<O> {
    /// The ids of the mutants to run, as `--only` or `verify` names them; every mutant when empty.
    pub only: Vec<String>,
    /// `--at`: only these of the mutants the run finds run, those on its lines.
    pub among: Option<BTreeSet<String>>,
    /// The ids of the operators that make the mutants.
    pub operators: Vec<&'static str>,
    /// The score, in percent, the run must reach to pass.
    pub threshold: f64,
    /// How many mutants run at once.
    pub workers: usize,
    /// `--since`: only the mutants on these lines run.
    pub since: Option<ChangedLines>,
    /// `mutastic.yaml`'s rules.
    pub rules: Vec<Rule>,
    /// Look for a test that catches each missed mutant, by running its function.
    pub suggestions: bool,
    /// `--shard`: only this share of the mutants runs.
    pub shard: Option<Shard>,
    /// `--force-coverage`: build and run the coverage pass even when no mutant is there to run.
    pub force_coverage: bool,
    /// `--confirm-catches` and `--kill-matrix`: how a caught mutant's tests run.
    pub catches: Catches,
    /// mutastic.yaml's `exclude-tests:` and `--exclude-tests`: tests the run leaves out, each a
    /// test's name as a run shows it or a module of tests. What only they reach counts as not
    /// covered.
    pub exclude_tests: Vec<LeftOut>,
    /// `MUTASTIC_ARID=audit`: run the mutants mutastic's arid rules skip anyway, and say what
    /// happened to them, out of the score.
    pub audit_arid: bool,
    /// mutastic.yaml's `timeout-ceiling:`: the most one mutant's tests may take in all, in place
    /// of the ceiling the suite's own time gives ([`crate::limits`]).
    pub timeout_ceiling: Option<Duration>,
    /// What earlier runs say of the tests' catches: the last run's results when nothing has
    /// changed, and the tests watched since one was named likely flaky (decision 27).
    pub history: History,
    /// What only the edition's run is asked: the Rust edition's, how much unsafe code it mutates.
    pub own: O,
}

impl<O> Options<O> {
    /// Whether the run is of some mutants: asked for by id, or by their lines.
    pub fn partial(&self) -> bool {
        !self.only.is_empty() || self.among.is_some()
    }
}

/// What the build's own record of what it compiled says of the mutants found before it.
pub enum Judgement {
    /// They're what the mutants were found with, or the build didn't keep a record.
    Kept,
    /// They leave out the same code, counted by what's off as the build has it.
    Recounted(BTreeMap<String, usize>),
    /// They leave out code that was mutated: the mutants are found, and built, again.
    Again,
}

/// How a catch was made, as the edition reads it from the failing test's output.
#[derive(Clone, Debug, Default)]
pub struct Caught {
    /// What failed it: `panic: …`, `panic`.
    pub with: String,
    /// Whether a check of the test's failed, not some other code.
    pub by_assertion: bool,
    /// The input a property test failed on.
    pub input: Option<String>,
    /// Whose code the failure was in: the test's, the code under test's, or another's.
    pub origin: Option<String>,
}

/// A suggested test for a missed mutant, found as it finishes: an edition that suggests none
/// gives none.
pub type Suggester<'a> = Box<dyn Fn(&MutantResult) -> Option<Suggestion> + Sync + 'a>;

/// What a run needs of an edition besides the core's model: its parts, and what only it knows.
pub trait Running:
    Reporting + Progressing + Configuring + TestRunner + Clone + Sized + Sync
{
    /// The build tool's words for `project`, once it's read: [`Progressing::BUILDER`] unless a
    /// project of the edition's builds with another tool, as an Xcode project does with
    /// `xcodebuild`. The first line, before the project is read, keeps the edition's.
    fn builder(&self, _project: &Project<Self>) -> crate::progress::Builder {
        Self::BUILDER
    }

    /// What the edition's build knows besides its artifacts: the Rust edition's, the profile Cargo
    /// built with and the probes that compiled.
    type BuildExt: Sync;
    /// What only the edition's run is asked: the Rust edition's, how much unsafe code it mutates.
    type Own: Clone + std::fmt::Debug + Sync;
    /// How a test artifact ranks among the others, its tests running in that order: the Rust
    /// edition's library first, then by target.
    type Rank: Ord;

    /// What a test name given to [`TestRunner::run`] stands in for, as a word of its own and not
    /// a test's name, when the tests must run one at a time: the mutant is near unsafe code, or a
    /// process is run again to see how it died. It starts `--`, as a test's name never does.
    const ONE_AT_A_TIME: &'static str;
    /// The same, for a run whose output is shown as it comes, not held for a test that fails.
    const UNCAPTURED: &'static str;
    /// The edition's word for what one work directory holds, as a run waiting for another says
    /// it: `waiting for another mutastic run on this package to finish`.
    const WORK_OF: &'static str = "package";

    /// The mutants the operators make, with the unsafe code the run mutates as `own` says, or why
    /// they couldn't be found: none found is never what a failure says.
    fn find(
        &self,
        project: &Project<Self>,
        operators: &[&str],
        own: &Self::Own,
    ) -> Result<Crate<Self>, Failure>;

    /// Every mutant there is, under every operator and in unsafe code: what an id can name. Fails
    /// as [`Self::find`] does.
    fn find_all(&self, project: &Project<Self>) -> Result<Crate<Self>, Failure>;

    /// The one build of the `live` mutants, recording the calls of the functions in `recorders`.
    fn build(
        &self,
        project: &Project<Self>,
        found: &Crate<Self>,
        live: &BTreeSet<usize>,
        recorders: &BTreeSet<usize>,
        progress: &(dyn Fn(Building) + Sync),
    ) -> Result<Built<Self::Artifact, Self::BuildExt>, Failure>;

    /// What the edition reads of the build before the mutants are found, to hold the build to
    /// once it's made: none by default.
    fn judged(&self, _project: &Project<Self>) -> Option<String> {
        None
    }

    /// The build's own record of what it compiled, held to what the mutants were found with:
    /// `refind` finds them again, and `rebuild` builds again. Kept by default.
    fn judge(
        &self,
        _project: &Project<Self>,
        _judged: Option<&str>,
        _found: &Crate<Self>,
        _built: &mut Built<Self::Artifact, Self::BuildExt>,
        _rebuild: &dyn Fn() -> Result<Built<Self::Artifact, Self::BuildExt>, Failure>,
        _refind: &dyn Fn() -> Result<Crate<Self>, Failure>,
    ) -> Result<Judgement, Failure> {
        Ok(Judgement::Kept)
    }

    /// Every path a `mutastic.yaml` rule may name the function at `path` by: the Rust edition's,
    /// as it is, from `crate`, and from the crate's name.
    fn rule_paths(&self, project: &Project<Self>, path: &str) -> Vec<String>;

    /// The call `statement` starts by making, when `mutant` removes it whole: what an `output:`
    /// rule names. None by default.
    fn output_call<'t>(&self, _mutant: &Mutant, _statement: &'t str) -> Option<&'t str> {
        None
    }

    /// What the build says of the property tests' frameworks, for `run-started`.
    fn properties(&self, _project: &Project<Self>) -> Option<Value> {
        None
    }

    /// The build's settings, as `run-started` gives them.
    fn profile(built: &Self::BuildExt) -> &Value;

    /// Every test the artifacts hold, run or skipped, by the name a run shows.
    fn names(&self, artifacts: &[Self::Artifact], cwd: &Path) -> Result<Names, Failure>;

    /// The project's tests are all skipped, so none ran: `ignored` of them.
    fn no_tests_ran(&self, project: &Project<Self>, ignored: usize) -> Failure;

    /// The tests ran and passed, and reached none of the `functions` with mutants.
    fn nothing_covered(&self, project: &Project<Self>, tests: usize, functions: usize) -> Failure;

    /// The tests in `failing` fail with no mutant in, every time: each with its artifact and its
    /// last run, their output written to `log`.
    fn tests_fail(
        &self,
        project: &Project<Self>,
        failing: &[(&Self::Artifact, &Test, &Outcome)],
        log: &Path,
    ) -> Failure;

    /// What `test` failed with, from `output`, a run of it with no mutant in, said when every test
    /// was left out as flaky: the Rust edition's, its panic's message. None by default, and the
    /// test is named alone.
    fn failed_with(&self, _test: &Test, _output: &str) -> Option<String> {
        None
    }

    /// What a flaky test reaches that varies from run to run: in the functions with mutants it
    /// ran, `reached`, by their index, and in its own code.
    fn flaky(
        &self,
        project: &Project<Self>,
        found: &Crate<Self>,
        artifact: &Self::Artifact,
        test: &Test,
        reached: &BTreeSet<usize>,
    ) -> Flaky;

    /// The compiler's version.
    fn toolchain(&self) -> String;

    /// How many tests one test process runs side by side.
    fn test_threads(&self) -> usize;

    /// Where `artifact`'s tests run among the others'.
    fn rank(&self, artifact: &Self::Artifact) -> Self::Rank;

    /// The test that was running when the process exited, from what it printed.
    fn running(&self, stdout: &str) -> Option<String>;

    /// A process that died with no test failing: what that means of the mutant, from its first
    /// run and its run again one test at a time, uncaptured. `near_unsafe`, where it's near
    /// unsafe code.
    fn crashed(
        &self,
        result: &mut MutantResult,
        near_unsafe: Option<&str>,
        first: &Outcome,
        again: &Outcome,
    );

    /// How the test `name` caught the mutant, from `output`, its run's in `cwd`: a property's
    /// input is as the person's shrinking left it, as every test process shrinks as theirs does.
    fn caught(&self, cwd: &Path, name: Option<&str>, output: &str) -> Caught;

    /// The tests that cover a mutant of `function`, in the order its card lists them.
    fn listed(&self, function: &Function<Self>, tests: &mut [String]);

    /// The tests a mutant is judged on instead when its tests in `artifact`, `selection`, fail
    /// with no mutant in, in the order they ran (decision 39), by the name the test library runs
    /// each by: of `kept`, every test of the artifact the run kept, in the order listed. By
    /// default all of them, the artifact's full suite; an edition whose runner works by target or
    /// test class may give only the target or class `selection` is in. Those it names run in
    /// `kept`'s order.
    fn full_suite(
        &self,
        _artifact: &Self::Artifact,
        kept: &[&Test],
        _selection: &[&Test],
    ) -> Vec<String> {
        kept.iter().map(|test| test.name.clone()).collect()
    }

    /// What suggests a test for a missed mutant, when the run looks for one.
    fn suggester<'a>(
        &'a self,
        _project: &Project<Self>,
        _found: &'a Crate<Self>,
        _built: &'a Built<Self::Artifact, Self::BuildExt>,
        _options: &Options<Self::Own>,
    ) -> Option<Suggester<'a>> {
        None
    }

    /// What the edition knows of the run: built as `built` says, or not built at all.
    fn run_ext(
        &self,
        toolchain: String,
        built: Option<&Self::BuildExt>,
        own: &Self::Own,
    ) -> Self::Run;
}

/// Whether `--exclude-tests` leaves a test out: one of `left_out` is its name as a run shows it
/// (`pricing::tests::big_orders`), or a module above it (`pricing::tests`), which leaves out every
/// test in it, as a class named to the Java edition leaves out its methods.
pub fn leaves_out<E: Configuring>(left_out: &[LeftOut], test: &str) -> bool {
    left_out.iter().any(|name| names::<E>(&name.test, test))
}

/// A run whose names leave out every test it runs, `every`: said as that, with the names that left
/// any out, as the Java edition says it, not as a project with no tests.
fn every_test_left_out<E: Running>(
    project: &Project<E>,
    left_out: &[LeftOut],
    every: &[String],
) -> Failure {
    let names: Vec<&str> = left_out
        .iter()
        .filter(|name| every.iter().any(|test| names::<E>(&name.test, test)))
        .map(|name| name.test.as_str())
        .collect();
    Code::NoTests.with(format!(
        "no test ran in {}: every test it runs was left out by --exclude-tests or mutastic.yaml's exclude-tests:, so there's nothing to judge a mutant by. Leave out fewer than all of them. Left out: {}",
        project.package,
        names.join(", ")
    ))
}

/// Whether the name `given` leaves out `test`: one of the names the edition gives it
/// ([`Configuring::test_names`]), the one rule for what a name leaves out, wherever a run leaves
/// tests out.
fn names<E: Configuring>(given: &str, test: &str) -> bool {
    E::test_names(test).iter().any(|name| name == given)
}

/// The tests the run leaves out, each checked against `tests`, every test the project has by the
/// name a run shows, run or skipped (decision 28): one that names none of them left nothing out,
/// and gets the test or module it's close to, if one is.
pub fn checked<E: Configuring>(left_out: &[LeftOut], tests: &BTreeSet<String>) -> Vec<LeftOut> {
    left_out
        .iter()
        .map(|name| {
            if tests.iter().any(|test| names::<E>(&name.test, test)) {
                return name.clone();
            }
            let forms = named::<E>(tests);
            LeftOut {
                matched: false,
                maybe: crate::similar::closest(&name.test, forms.iter().map(String::as_str))
                    .map(str::to_string),
                ..name.clone()
            }
        })
        .collect()
}

/// Every name that leaves out some of `tests`, as [`Configuring::test_names`] gives each's.
fn named<E: Configuring>(tests: &BTreeSet<String>) -> BTreeSet<String> {
    tests.iter().flat_map(|test| E::test_names(test)).collect()
}

/// What the coverage pass found for one test.
#[derive(Clone, Debug, Default)]
pub struct Reach {
    /// How long its recorded run took.
    pub took: Duration,
    /// How long it took run plainly, with nothing recorded, when recording cost it enough to be
    /// run again ([`crate::limits`]).
    pub plain: Option<Duration>,
    /// Whether it made so many calls that recording them cost it time: the switch's line `b`.
    pub busy: bool,
    /// The mutant sites it ran, by id.
    pub hits: BTreeSet<u32>,
    /// Function ordinal → parameter → values.
    pub seen: BTreeMap<u32, BTreeMap<String, BTreeSet<i128>>>,
}

impl Reach {
    /// The test's own time: run plainly, or its recorded run when that was short.
    pub fn own(&self) -> Duration {
        self.plain.unwrap_or(self.took)
    }
}

/// The run's start: when, by the clock that measures it, the time of day and the wall's.
type Began = (Instant, Option<String>, std::time::SystemTime);

/// A run of `project`'s mutants, as `options` asks, telling `progress` as it goes.
pub fn run<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
    progress: &(dyn Fn(Progress<E>) + Sync),
) -> Result<Report<E>, Failure> {
    let began = (Instant::now(), clock(), std::time::SystemTime::now());
    hold_work_dir(project)?;
    run_from(edition, project, options, progress, began, true)
}

/// A run, from `began`. With `judge`, once the build is made, its own record of what it compiled
/// is held to what the mutants were found with, and when it leaves out code that was mutated, the
/// run starts again with it ([`Running::judge`]).
fn run_from<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
    progress: &(dyn Fn(Progress<E>) + Sync),
    began: Began,
    judge: bool,
) -> Result<Report<E>, Failure> {
    let (started, started_at, started_wall) = began.clone();
    let judged = edition.judged(project);
    let (mut found, stale_ignores) = find_for_run(edition, project, options)?;
    let chosen: BTreeSet<&str> = found
        .mutants
        .iter()
        .filter(|m| options.only.is_empty() || options.only.contains(&m.id))
        .filter(|m| options.among.as_ref().is_none_or(|ids| ids.contains(&m.id)))
        .filter(|m| {
            options
                .since
                .as_ref()
                .is_none_or(|changed| changed.touches(&project.workspace.join(&m.file), m.line))
        })
        // A twin doesn't run: the mutant it's the same as runs for it.
        .flat_map(|m| std::iter::once(m.id.as_str()).chain(crate::sites::partner_of(m)))
        .collect();
    let selected: BTreeSet<usize> = found
        .mutants
        .iter()
        .enumerate()
        .filter(|(_, m)| chosen.contains(m.id.as_str()))
        .filter(|(_, m)| options.shard.is_none_or(|shard| shard.holds(&m.id)))
        .map(|(index, _)| index)
        .collect();
    let scope = options.since.as_ref().map(|changed| {
        let ours: Vec<usize> = found
            .files
            .iter()
            .filter_map(|file| {
                let path = std::fs::canonicalize(project.workspace.join(&file.path)).ok()?;
                changed.lines.get(&path).map(|lines| lines.len())
            })
            .collect();
        Scope {
            since: changed.since.clone(),
            lines: ours.iter().sum(),
            files: ours.len(),
        }
    });
    if !options.only.is_empty() {
        for id in &options.only {
            if !found.mutants.iter().any(|m| &m.id == id) {
                return Err(not_a_mutant(id, &project.package, &project.given, &found));
            }
        }
    }
    // A skipped mutant isn't built or run: it's there for its id and its reason.
    let live: BTreeSet<usize> = selected
        .iter()
        .copied()
        .filter(|&m| found.mutants[m].skipped.is_none())
        .collect();
    // In an audit, an arid mutant is built and run too, as if it weren't skipped, on the side.
    let audited: BTreeSet<usize> = selected
        .iter()
        .copied()
        .filter(|&m| options.audit_arid && is_arid(&found.mutants[m]))
        .collect();
    let unskipped = (!audited.is_empty()).then(|| {
        let mut unskipped = found.clone();
        for &m in &audited {
            unskipped.mutants[m].skipped = None;
        }
        unskipped
    });
    let built_set: BTreeSet<usize> = live.union(&audited).copied().collect();
    // With no mutant to run, a build and a pass of every test would take minutes to measure
    // nothing.
    if built_set.is_empty() && !options.force_coverage {
        progress(Progress::NothingToRun);
        let unbuilt = Unbuilt {
            started,
            started_at,
            started_wall,
            stale_ignores,
            scope,
        };
        return Ok(nothing_to_run(
            edition, project, options, found, &selected, unbuilt,
        ));
    }
    let recorders: BTreeSet<usize> = selected
        .iter()
        .map(|&m| found.mutants[m].function)
        .collect();
    progress(Progress::Building {
        mutants: selected.len(),
        builder: edition.builder(project),
    });
    let building = Instant::now();
    let compiling = |building: Building| progress(Progress::Compiling(building));
    let mut built = edition.build(project, &found, &built_set, &recorders, &compiling)?;
    if judge {
        let rebuild = || edition.build(project, &found, &built_set, &recorders, &compiling);
        let refind = || find_for_run(edition, project, options).map(|(found, _)| found);
        match edition.judge(
            project,
            judged.as_deref(),
            &found,
            &mut built,
            &rebuild,
            &refind,
        )? {
            Judgement::Again => return run_from(edition, project, options, progress, began, false),
            Judgement::Recounted(not_built) => found.not_built = not_built,
            Judgement::Kept => {}
        }
    }
    let build_took = building.elapsed();
    let steps: Vec<&str> = built.rounds.iter().map(|round| round.phase).collect();
    progress(Progress::Built {
        mutants: selected.len(),
        took: build_took,
        rounds: &steps,
        withdrawn: built.unviable.len(),
        profile: E::profile(&built.ext),
        properties: edition.properties(project),
    });
    let cwd = project.copy_dir().join(&project.package_dir);
    let mut listed = edition.list(&built.artifacts, &cwd)?;
    if listed.is_empty() {
        let ignored = edition.names(&built.artifacts, &cwd)?.ignored.len();
        if ignored > 0 {
            return Err(edition.no_tests_ran(project, ignored));
        }
    }
    // Each name checked against the tests first, so one that leaves out nothing is said.
    let left_out = left_out_checked(
        edition,
        &options.exclude_tests,
        &listed,
        &built.artifacts,
        &cwd,
    )?;
    // Left out before the coverage pass, so a test that can't run here never runs: what only it
    // reaches is not covered.
    let every: Vec<String> = listed.iter().map(|test| test.display.clone()).collect();
    listed.retain(|test| !leaves_out::<E>(&options.exclude_tests, &test.display));
    if !every.is_empty() && listed.is_empty() {
        return Err(every_test_left_out::<E>(
            project,
            &options.exclude_tests,
            &every,
        ));
    }
    let setup = started.elapsed();

    let coverage_started = Instant::now();
    // The directory the tests run in, listed around the coverage pass (decision 37): every worker
    // shares it, so tests that write a file there run their mutants one at a time. The guard makes
    // a clean copy of it from the same listing (decision 79).
    let working = crate::working_files::WorkingFiles::of(&cwd, &[project.mutastic_dir()]);
    let covered = coverage(
        edition,
        project,
        &built.artifacts,
        &listed,
        options.workers,
        progress,
    )
    .map_err(|failure| with_left_out_nothing(failure, &left_out, &project.package))?;
    let written = if options.workers > 1 {
        working.written()
    } else {
        Vec::new()
    };
    let shared_note = (!written.is_empty()).then(|| crate::working_files::note(&written));
    let flaky: Vec<Flaky> = covered
        .flaky
        .iter()
        .map(|&index| {
            let mut evidence = flaky_evidence(
                edition,
                project,
                &found,
                &built.artifacts,
                &listed[index],
                &covered.reach[index],
            );
            evidence.stopped = covered
                .stopped
                .contains(&index)
                .then(|| crate::run::Stopped {
                    limit: COVERAGE_LIMIT,
                    passed_in: covered.reach[index].took,
                });
            evidence
        })
        .collect();
    let unstarted = !covered.unstarted.is_empty();
    let (tests, reach) = steady(listed, covered);
    // Only a run of every mutant: tests that reach none of some of them can be the honest answer.
    let whole = !options.partial()
        && options.since.is_none()
        && options.shard.is_none_or(|shard| shard.of == 1);
    let with_mutants: BTreeSet<usize> = live
        .iter()
        .filter(|mutant| !built.unviable.contains_key(mutant))
        .map(|&mutant| found.mutants[mutant].function)
        .collect();
    let recorded_nothing = reach.iter().all(|reached| reached.hits.is_empty());
    if whole && !tests.is_empty() && !with_mutants.is_empty() && recorded_nothing {
        return Err(edition.nothing_covered(project, tests.len(), with_mutants.len()));
    }
    let toolchain = edition.toolchain();
    let order: Vec<usize> = selected.iter().copied().collect();
    // No more workers than mutants, as the Java edition starts them: `--only` on one is one; and
    // one when the tests write in the directory they share.
    let workers = if shared_note.is_some() {
        1
    } else {
        options.workers.min(order.len().max(1))
    };
    let limits = limits_for(edition, workers, options, &reach);
    // The tests that fail run one at a time with no mutant in: a mutant's failure by one counts only
    // if it fails alone with the mutant too (decision 40).
    let ordering = |done, total| progress(Progress::Ordering { done, total });
    let suspects = crate::order::suspects(
        (edition, E::ONE_AT_A_TIME),
        &built.artifacts,
        &cwd,
        (&tests, &reach),
        &limits,
        &ordering,
    );
    // The check is the coverage pass's last step, so its time is the pass's, as the person waited.
    let coverage_took = coverage_started.elapsed();
    let notes: Vec<String> = shared_note
        .iter()
        .cloned()
        .chain((!suspects.is_empty()).then(|| {
            let shown: Vec<String> = tests
                .iter()
                .filter(|test| suspects.contains(&test.name))
                .map(|test| test.display.clone())
                .collect();
            crate::order::note(&shown)
        }))
        .collect();
    let first = first_at_site(&found, &built_set, &built.unviable);
    let test_times = tests.iter().zip(&reach);
    let test_times = test_times.map(|(test, reached)| (test.display.clone(), reached.own()));
    let test_times = test_times.collect();
    let sites_measured = measured(&found, &built_set, &built.unviable, &tests, &reach, false);
    let costs: Vec<Cost> = order
        .iter()
        .map(|&mutant| {
            cost(
                &found,
                mutant,
                first[mutant],
                (&built.unviable, &limits),
                &tests,
                &reach,
            )
        })
        .collect();
    progress(Progress::Covered {
        tests: tests.len(),
        toolchain: &toolchain,
        took: coverage_took,
        mutants: selected.len(),
        flaky: flaky.len(),
        cost: costs.iter().map(|cost| cost.expected).sum(),
        runs: costs.iter().map(|cost| cost.runs).sum(),
        notes: &notes,
        found: &found,
        chosen: &order,
        workers,
    });

    let mutants_started = Instant::now();
    let suggester = edition.suggester(project, &found, &built, options);
    let files = Files::new(&found, &order);
    let indexed: Vec<(usize, &Cost)> = order.iter().copied().zip(&costs).collect();
    let clean = Clean::default();
    let alone = crate::order::Alone::default();
    let suite = Suite {
        clean: &clean,
        edition,
        artifacts: &built.artifacts,
        unviable: &built.unviable,
        tests: &tests,
        reach: &reach,
        cwd: &cwd,
        catches: options.catches,
        watched: &options.history.watched,
        limits,
        suspects: &suspects,
        alone: &alone,
        clean_runs: clean_runs(&suspects, flaky.len(), &options.history.watched),
        unstarted,
    };
    let ran = parallel_on(&indexed, workers, |worker, &(mutant, cost)| {
        if cost.expected > Duration::ZERO {
            progress(Progress::MutantStarted {
                worker,
                found: &found,
                mutant,
                expected: cost.expected,
                slow: cost.slow,
                limit: cost.limit,
                tests: cost.tests,
            });
        }
        files.started(&found, mutant);
        let result = with_suggestion(
            suggester.as_ref(),
            result(&found, mutant, first[mutant], &suite),
        );
        files.finished(
            (&found, project),
            &result,
            (worker, cost.expected, cost.runs),
            progress,
        );
        let audit = unskipped
            .as_ref()
            .filter(|_| audited.contains(&mutant))
            .map(|unskipped| self::result(unskipped, mutant, first[mutant], &suite));
        (result, audit)
    });
    let (mut results, audited): (Vec<MutantResult>, Vec<Option<MutantResult>>) =
        ran.into_iter().unzip();
    let audited: Vec<MutantResult> = audited.into_iter().flatten().collect();
    let mutants_took = mutants_started.elapsed();
    progress(Progress::Ran { took: mutants_took });
    // Each catch checked on the code as it is, once the mutants have run: the checking phase.
    let checking_started = Instant::now();
    progress(Progress::Checking {
        doing: crate::guard::CATCHERS,
        done: 0,
        total: 0,
    });
    let runs = BuildRuns {
        progress,
        suite: &suite,
        suggester: suggester.as_ref(),
        found: &found,
        first: &first,
        workers,
        clean: CleanCopies::new(&working, project.mutastic_dir().join("clean")),
        project: project.workspace.join(&project.package_dir),
    };
    let mut guarded = crate::guard::check(&mut results, &runs);
    let likely_flaky = crate::likely::check(
        &mut results,
        &mut guarded,
        &options.history,
        &runs,
        &|mutant| found.mutants[mutant].id.clone(),
    );
    crate::guard::covered_only_by_failing(&mut results, &guarded);
    let left_files = left_files(&guarded, &results, &found);
    // The guard is done: its clean copies go.
    drop(runs);
    let mut flaky = flaky;
    flaky.extend(guarded.failing_alone.iter().filter_map(|failing| {
        let index = tests.iter().position(|test| &test.display == failing)?;
        let mut evidence = flaky_evidence(
            edition,
            project,
            &found,
            &built.artifacts,
            &tests[index],
            &reach[index],
        );
        evidence.fails_alone = true;
        Some(evidence)
    }));
    let revised: BTreeMap<usize, MutantResult> = guarded
        .first
        .into_iter()
        .map(|(index, first)| (results[index].mutant, first))
        .collect();
    let missed = results
        .iter()
        .filter(|r| r.status == Status::Survived)
        .count();
    let checking_took = checking_started.elapsed();
    progress(Progress::Checked {
        missed,
        took: checking_took,
        found: results
            .iter()
            .filter(|r| r.status == Status::Survived && r.suggestion.is_some())
            .count(),
    });
    // As the Java edition's summary has it: the time after the mutants, when there was a miss to
    // say it about.
    let checking = (missed > 0).then_some(checking_took);
    // The tests run against mutants; the coverage pass's runs aren't counted, as in the Java
    // edition, so the count compares with running every test on every mutant.
    let test_runs = results
        .iter()
        .chain(revised.values())
        .map(|r| r.tests_run)
        .sum::<usize>();
    // The suggester borrows the mutants the report takes.
    drop(suggester);
    let order_dependent = clean.order_dependent(&found);
    let took = started.elapsed();
    let ext = edition.run_ext(toolchain, Some(&built.ext), &options.own);
    Ok(Report {
        project: project.clone(),
        found,
        results,
        tests: tests.len(),
        test_runs,
        rounds: built.rounds.len(),
        workers,
        threshold: options.threshold,
        setup,
        build: build_took,
        coverage: coverage_took,
        mutants: mutants_took,
        checking,
        reporting: None,
        streamed: false,
        took,
        slept: crate::slept::since(started_wall, took),
        started_at,
        started: started_wall,
        reports: Vec::new(),
        written: Vec::new(),
        pages: None,
        stale_ignores,
        hints: Vec::new(),
        scope,
        flaky,
        revised,
        likely_flaky,
        watched: Vec::new(),
        order_dependent,
        left_files,
        share: None,
        operators: options.operators.clone(),
        comparison: None,
        fail_on_new: None,
        built: true,
        only: options.partial(),
        at: Vec::new(),
        audited,
        left_out,
        measured: sites_measured,
        test_times,
        ext,
    })
}

/// A red baseline, `failure`, with a line for each name the run was told to leave out that left
/// out nothing, before where the tests' output is, so the commands that run them alone stay last:
/// its tests ran, so it says so (decision 28), as a name that missed may be why a test meant to be
/// left out failed. Any other failure as it is.
fn with_left_out_nothing(mut failure: Failure, left_out: &[LeftOut], package: &str) -> Failure {
    if failure.code != Code::RedBaseline {
        return failure;
    }
    let lines: Vec<String> = left_out
        .iter()
        .filter(|name| !name.matched)
        .map(|none| {
            format!(
                "left out nothing: {}",
                crate::report::left_out_nothing(none, package)
            )
        })
        .collect();
    if lines.is_empty() {
        return failure;
    }
    let message = &failure.message;
    let at = ["\nIts output is in ", "\nTheir output is in "]
        .iter()
        .filter_map(|said| message.rfind(said))
        .max()
        .unwrap_or(message.len());
    failure.message = format!("{}\n{}{}", &message[..at], lines.join("\n"), &message[at..]);
    failure
}

/// The tests the run leaves out, checked against the tests listed; only when one names none of
/// them are the skipped tests listed too, as a name for one leaves out what it names.
fn left_out_checked<E: Running>(
    edition: &E,
    left_out: &[LeftOut],
    listed: &[Test],
    artifacts: &[E::Artifact],
    cwd: &Path,
) -> Result<Vec<LeftOut>, Failure> {
    let run: BTreeSet<String> = listed.iter().map(|test| test.display.clone()).collect();
    let checked = checked::<E>(left_out, &run);
    if checked.iter().all(|name| name.matched) {
        return Ok(checked);
    }
    let names = edition.names(artifacts, cwd)?;
    let every: BTreeSet<String> = names.run.union(&names.ignored).cloned().collect();
    Ok(self::checked::<E>(left_out, &every))
}

/// The tests the coverage pass found steady, with what each reaches. A flaky test left in would
/// fail at random against mutants too, and its failures would count as catches it never made;
/// one that never started reached nothing anyone saw.
fn steady(listed: Vec<Test>, covered: Covered) -> (Vec<Test>, Vec<Reach>) {
    listed
        .into_iter()
        .zip(covered.reach)
        .enumerate()
        .filter(|(index, _)| !covered.flaky.contains(index) && !covered.unstarted.contains(index))
        .map(|(_, kept)| kept)
        .unzip()
}

/// `mutants --estimate`: builds every mutant `options.operators` make, runs the coverage pass
/// over every test, and gives what a mutant at each site is expected to take, as
/// `measured` has it.
pub fn estimate<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
    progress: &(dyn Fn(Progress<E>) + Sync),
) -> Result<BTreeMap<String, Duration>, Failure> {
    hold_work_dir(project)?;
    estimate_from(edition, project, options, progress, true)
}

/// The project's work directory, held by this process until it ends: one run at a time there.
fn hold_work_dir<E: Running>(project: &Project<E>) -> Result<(), Failure> {
    crate::work_lock::hold(&project.mutastic_dir(), E::WORK_OF)
}

fn estimate_from<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
    progress: &(dyn Fn(Progress<E>) + Sync),
    judge: bool,
) -> Result<BTreeMap<String, Duration>, Failure> {
    let judged = edition.judged(project);
    let (found, _) = find_for_run(edition, project, options)?;
    // A skipped mutant isn't built or run, so it costs nothing and its site needn't be measured.
    let live: BTreeSet<usize> = (0..found.mutants.len())
        .filter(|&m| found.mutants[m].skipped.is_none())
        .collect();
    if live.is_empty() {
        progress(Progress::NothingToRun);
        return Ok(BTreeMap::new());
    }
    progress(Progress::Building {
        mutants: live.len(),
        builder: edition.builder(project),
    });
    let building = Instant::now();
    // No recorder or probe: the pass measures only where each test goes, not what it passes.
    let none = BTreeSet::new();
    let compiling = |building: Building| progress(Progress::Compiling(building));
    let mut built = edition.build(project, &found, &live, &none, &compiling)?;
    if judge {
        let rebuild = || edition.build(project, &found, &live, &none, &compiling);
        let refind = || find_for_run(edition, project, options).map(|(found, _)| found);
        let judgement = edition.judge(
            project,
            judged.as_deref(),
            &found,
            &mut built,
            &rebuild,
            &refind,
        )?;
        if matches!(judgement, Judgement::Again) {
            return estimate_from(edition, project, options, progress, false);
        }
    }
    let steps: Vec<&str> = built.rounds.iter().map(|round| round.phase).collect();
    progress(Progress::Built {
        mutants: live.len(),
        took: building.elapsed(),
        rounds: &steps,
        withdrawn: built.unviable.len(),
        profile: E::profile(&built.ext),
        properties: edition.properties(project),
    });
    let cwd = project.copy_dir().join(&project.package_dir);
    let listed = edition.list(&built.artifacts, &cwd)?;
    let covering = Instant::now();
    let covered = coverage(
        edition,
        project,
        &built.artifacts,
        &listed,
        options.workers,
        progress,
    )?;
    let flaky = covered.flaky.len();
    let (tests, reach) = steady(listed, covered);
    let sites = measured(&found, &live, &built.unviable, &tests, &reach, true);
    let first = first_at_site(&found, &live, &built.unviable);
    let limits = limits_for(edition, options.workers, options, &reach);
    let costs: Vec<Cost> = live
        .iter()
        .map(|&m| {
            let at = (&built.unviable, &limits);
            cost(&found, m, first[m], at, &tests, &reach)
        })
        .collect();
    progress(Progress::Covered {
        tests: tests.len(),
        toolchain: &edition.toolchain(),
        took: covering.elapsed(),
        mutants: live.len(),
        flaky,
        cost: costs.iter().map(|cost| cost.expected).sum(),
        runs: costs.iter().map(|cost| cost.runs).sum(),
        // The estimate runs no mutants, so there's none to run one at a time.
        notes: &[],
        found: &found,
        chosen: &[],
        workers: options.workers,
    });
    Ok(sites)
}

/// Whether one of mutastic's arid rules, or an ignore as arid, skipped the mutant: what an audit
/// runs anyway, as the Java edition's does.
fn is_arid(mutant: &Mutant) -> bool {
    mutant
        .skipped
        .as_deref()
        .is_some_and(|reason| reason.starts_with("arid:"))
}

/// What a run knows before its build: when it started, the ignores that no longer hold, and the
/// change it's scoped to.
struct Unbuilt {
    started: Instant,
    started_at: Option<String>,
    started_wall: std::time::SystemTime,
    stale_ignores: Vec<String>,
    scope: Option<Scope>,
}

/// A skipped mutant's result: ignored, for `reason`, with nothing run.
fn skipped(index: usize, reason: String) -> MutantResult {
    MutantResult {
        mutant: index,
        status: Status::Ignored,
        reason: Some(reason),
        covered_by: Vec::new(),
        killed_by: None,
        killed_by_display_name: None,
        killed_with: None,
        killed_input: None,
        killed_by_all: Vec::new(),
        unconfirmed: None,
        failure_origin: None,
        false_catch_by: None,
        flaky_catch_by: None,
        tests_run: 0,
        limit: None,
        took: Duration::ZERO,
        inputs: BTreeMap::new(),
        suggestion: None,
        by_assertion: false,
        covered_only_by: Vec::new(),
    }
}

/// The report of a run with no mutant to run: the skipped mutants it selected, with their ids and
/// reasons, and no build, test or score.
fn nothing_to_run<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
    found: Crate<E>,
    selected: &BTreeSet<usize>,
    unbuilt: Unbuilt,
) -> Report<E> {
    let results = selected
        .iter()
        .filter_map(|&index| Some(skipped(index, found.mutants[index].skipped.clone()?)))
        .collect();
    let setup = unbuilt.started.elapsed();
    Report {
        project: project.clone(),
        found,
        results,
        tests: 0,
        test_runs: 0,
        rounds: 0,
        workers: options.workers,
        threshold: options.threshold,
        setup,
        build: Duration::ZERO,
        coverage: Duration::ZERO,
        mutants: Duration::ZERO,
        checking: None,
        reporting: None,
        streamed: false,
        took: setup,
        slept: crate::slept::since(unbuilt.started_wall, setup),
        started_at: unbuilt.started_at,
        started: unbuilt.started_wall,
        reports: Vec::new(),
        written: Vec::new(),
        pages: None,
        stale_ignores: unbuilt.stale_ignores,
        hints: Vec::new(),
        scope: unbuilt.scope,
        flaky: Vec::new(),
        revised: BTreeMap::new(),
        likely_flaky: Vec::new(),
        watched: Vec::new(),
        order_dependent: Vec::new(),
        left_files: Vec::new(),
        share: None,
        operators: options.operators.clone(),
        comparison: None,
        fail_on_new: None,
        built: false,
        only: options.partial(),
        at: Vec::new(),
        audited: Vec::new(),
        left_out: options.exclude_tests.clone(),
        measured: BTreeMap::new(),
        test_times: Vec::new(),
        ext: edition.run_ext(edition.toolchain(), None, &options.own),
    }
}

/// The mutants a run finds, with what the project decided not to test skipped, and the ids of
/// the ignores that no longer hold. An id names its mutant whatever was chosen when it was shown,
/// so `--only` and `verify` look among them all. The code no run can switch, const code and code
/// the build doesn't have, is counted by the run's operators all the same, as a run of every
/// mutant counts it: a `[0u8; 48]` only `stronger` mutates is left out of no default run.
pub fn find_for_run<E: Running>(
    edition: &E,
    project: &Project<E>,
    options: &Options<E::Own>,
) -> Result<(Crate<E>, Vec<String>), Failure> {
    let asked = edition.find(project, &options.operators, &options.own)?;
    let mut found = if options.only.is_empty() {
        asked
    } else {
        Crate {
            not_built: asked.not_built,
            not_mutated_const: asked.not_mutated_const,
            ..edition.find_all(project)?
        }
    };
    let stale_ignores = apply_ignores(project, &mut found)?;
    apply_rules(edition, project, &options.rules, &mut found);
    Ok((found, stale_ignores))
}

/// What a flaky test reaches that varies from run to run: in the functions with mutants it ran,
/// and in its own code.
fn flaky_evidence<E: Running>(
    edition: &E,
    project: &Project<E>,
    found: &Crate<E>,
    artifacts: &[E::Artifact],
    test: &Test,
    reach: &Reach,
) -> Flaky {
    let mut reached: BTreeSet<usize> = reach
        .hits
        .iter()
        .filter_map(|&hit| found.mutants.iter().find(|m| m.ordinal == hit))
        .map(|mutant| mutant.function)
        .collect();
    reached.extend(
        reach
            .seen
            .keys()
            .filter_map(|&ordinal| found.functions.iter().position(|f| f.ordinal == ordinal)),
    );
    edition.flaky(project, found, &artifacts[test.artifact], test, &reached)
}

/// Skips each mutant the project decided not to test, in `.mutastic/ignores.yaml`, while its line
/// is as it was when decided; gives the ids of those whose line has changed, which run again. A
/// mutant a filter already skips keeps the filter's reason.
pub fn apply_ignores<X: crate::edition::Extension>(
    project: &Project<X>,
    found: &mut Crate<X>,
) -> Result<Vec<String>, Failure> {
    let mut stale = Vec::new();
    for ignore in crate::ignores::read(Path::new(&project.given))? {
        let Some(index) = found.mutants.iter().position(|m| m.id == ignore.id) else {
            continue;
        };
        let line = source_line(found, index);
        if !ignore.holds_for(&line) {
            stale.push(ignore.id);
            continue;
        }
        // An ignore of a twin, kept maybe from before mutastic knew the two are the same, is the
        // decision of the mutant that runs for it.
        let partner = crate::sites::partner_of(&found.mutants[index])
            .and_then(|partner| found.mutants.iter().position(|m| m.id == partner));
        let mutant = &mut found.mutants[partner.unwrap_or(index)];
        if mutant.skipped.is_none() {
            mutant.skipped = Some(ignore.skip_reason());
        }
    }
    Ok(stale)
}

/// Skips the mutants in code a `skip:` rule of `mutastic.yaml` covers, with its reason, and the
/// calls an `output:` rule names, as [`apply_rules_with`] does, with the edition's paths and calls.
pub fn apply_rules<E: Running>(
    edition: &E,
    project: &Project<E>,
    rules: &[Rule],
    found: &mut Crate<E>,
) {
    apply_rules_with(
        rules,
        found,
        &|path| edition.rule_paths(project, path),
        &|mutant, statement| edition.output_call(mutant, statement),
    );
}

/// The call a removed statement starts by making, as [`Running::output_call`] reads it.
pub type OutputCall<'a> = &'a dyn for<'t> Fn(&Mutant, &'t str) -> Option<&'t str>;

/// Skips the mutants in code a `skip:` rule of `mutastic.yaml` covers, with its reason. A mutant
/// something else already skips keeps that reason, except that a `mutate:` rule takes back an arid
/// skip, as in the Java edition: the project says that output is a contract. With an `arid:` list,
/// it takes back only the skips of the arid rules it names. A rule names a function by any of
/// the paths `paths` gives for it. First, a statement removed whose call (`output_call`) an
/// `output:` rule names is skipped as arid with the rule's reason, as an output macro's is with
/// mutastic's own: `audit::record(&order);`, `metrics::counter!("orders").increment(1);`.
pub fn apply_rules_with<E: Configuring + crate::edition::Extension>(
    rules: &[Rule],
    found: &mut Crate<E>,
    paths: &dyn Fn(&str) -> Vec<String>,
    output_call: OutputCall,
) {
    own_output::<E>(rules, found, output_call);
    for index in 0..found.mutants.len() {
        let path = &found.functions[found.mutants[index].function].path;
        let named = paths(path);
        let covers = |rule: &&Rule| named.iter().any(|path| rule.covers::<E>(path));
        let skip = rules.iter().filter(|rule| rule.skips()).find(covers);
        let mutant = &mut found.mutants[index];
        if let Some(reason) = mutant.skipped.as_deref() {
            if rules
                .iter()
                .filter(covers)
                .any(|rule| rule.brings_back::<E>(reason))
            {
                mutant.skipped = None;
            }
        }
        if let (Some(rule), None) = (skip, &mutant.skipped) {
            mutant.skipped = Some(rule.skip_reason());
        }
    }
}

/// A statement removed whose call an `output:` rule names, skipped as arid with the rule's reason.
fn own_output<E: Configuring + crate::edition::Extension>(
    rules: &[Rule],
    found: &mut Crate<E>,
    output_call: OutputCall,
) {
    if !rules.iter().any(|rule| rule.output) {
        return;
    }
    for mutant in &mut found.mutants {
        if mutant.skipped.is_some() {
            continue;
        }
        let Some(file) = found.files.iter().find(|file| file.path == mutant.file) else {
            continue;
        };
        let statement = file.text.get(mutant.site.clone()).unwrap_or_default();
        let Some(path) = output_call(mutant, statement) else {
            continue;
        };
        if let Some(rule) = rules.iter().find(|rule| rule.names_call::<E>(path)) {
            mutant.skipped = Some(rule.output_reason(path));
        }
    }
}

/// The source line a mutant is on, as written.
pub fn source_line<X: crate::edition::Extension>(found: &Crate<X>, index: usize) -> String {
    let mutant = &found.mutants[index];
    found
        .files
        .iter()
        .find(|file| file.path == mutant.file)
        .and_then(|file| file.text.lines().nth(mutant.line - 1))
        .unwrap_or_default()
        .to_string()
}

/// Each source file's mutants still running, and the results of those done, so a file's line can
/// be shown the moment its last mutant finishes.
pub struct Files {
    state: std::sync::Mutex<BTreeMap<PathBuf, FileState>>,
}

/// A file's mutants still to finish, the results of those done, and when its first started.
#[derive(Default)]
struct FileState {
    left: usize,
    done: Vec<MutantResult>,
    first: Option<Instant>,
}

impl Files {
    /// Each source file's mutants in `order`, none of them done yet.
    pub fn new<X: crate::edition::Extension>(found: &Crate<X>, order: &[usize]) -> Files {
        let mut state: BTreeMap<PathBuf, FileState> = BTreeMap::new();
        for &index in order {
            state
                .entry(found.mutants[index].file.clone())
                .or_default()
                .left += 1;
        }
        Files {
            state: std::sync::Mutex::new(state),
        }
    }

    /// Notes when a file's first mutant starts, so its line says how long the file took, not the
    /// sum of its mutants' times across the workers.
    pub fn started<X: crate::edition::Extension>(&self, found: &Crate<X>, mutant: usize) {
        if let Ok(mut state) = self.state.lock() {
            if let Some(file) = state.get_mut(&found.mutants[mutant].file) {
                file.first.get_or_insert_with(Instant::now);
            }
        }
    }

    /// Records `result`, and tells `progress` when it was its file's last. The lock is held while
    /// it's told, so two files' lines never interleave.
    pub fn finished<X: crate::edition::Extension>(
        &self,
        (found, project): (&Crate<X>, &Project<X>),
        result: &MutantResult,
        (worker, cost, runs): (usize, Duration, usize),
        progress: &(dyn Fn(Progress<X>) + Sync),
    ) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(file) = state.get_mut(&found.mutants[result.mutant].file) else {
            return;
        };
        file.done.push(result.clone());
        file.left -= 1;
        progress(Progress::MutantFinished {
            result,
            found,
            project,
            worker,
            cost,
            runs,
        });
        if file.left == 0 {
            file.done.sort_by_key(|r| r.mutant);
            let summed = || file.done.iter().map(|r| r.took).sum();
            progress(Progress::FileFinished {
                found,
                results: &file.done,
                took: file.first.map_or_else(summed, |first| first.elapsed()),
            });
        }
    }
}

/// The local time of day, `15:04:05`, from `date`: reading the local clock otherwise takes either
/// unsafe code, which mutastic forbids, or a dependency for one line of the summary.
pub fn clock() -> Option<String> {
    let output = std::process::Command::new("date")
        .arg("+%H:%M:%S")
        .output()
        .ok()?;
    let time = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (output.status.success() && time.len() == 8).then_some(time)
}

/// How far the local clock is ahead of UTC, in seconds, from `date` likewise: none where there's no
/// `date` to say.
pub fn zone() -> Option<i64> {
    let output = std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()?;
    let zone = String::from_utf8(output.stdout).ok()?;
    output
        .status
        .success()
        .then(|| crate::doctor::text::ahead(&zone))
        .flatten()
}

/// What the coverage pass found: each test's reach, which tests are flaky, and which never
/// started.
struct Covered {
    reach: Vec<Reach>,
    /// Indexes of the tests that failed, then passed when run again on their own.
    flaky: Vec<usize>,
    /// Those of `flaky` that never failed, but were stopped at [`COVERAGE_LIMIT`].
    stopped: BTreeSet<usize>,
    /// Indexes of the tests whose library said nothing of them every time they ran
    /// ([`Outcome::said_nothing`]): what they reach isn't known.
    unstarted: Vec<usize>,
}

/// How many times a test that fails in the coverage pass, or whose library says nothing of it,
/// runs again on its own before it's taken to fail, or never to start, every time.
pub const RERUNS: usize = 3;

/// The most time the coverage pass gives a test's run.
const COVERAGE_LIMIT: Duration = Duration::from_secs(300);

/// Runs each test alone, with the switches recording which sites it reaches and the whole
/// numbers each function was called with, and again plainly, for its own time, when recording
/// cost it time ([`crate::limits`]). A test that fails runs again on its own, up to [`RERUNS`]
/// times: one that passes is flaky, and left out of the run, as in the Java edition. One that
/// fails every time stops the run, since a test that fails with no mutant in would look as if it
/// caught every mutant it met. One whose library says nothing of it runs again the same way, and
/// one that never starts is left out, unstarted ([`settled`]).
fn coverage<E: Running>(
    edition: &E,
    project: &Project<E>,
    artifacts: &[E::Artifact],
    tests: &[Test],
    workers: usize,
    progress: &(dyn Fn(Progress<E>) + Sync),
) -> Result<Covered, Failure> {
    let dir = project.mutastic_dir().join("coverage");
    // Each test's file is written and read again in this pass alone: one an earlier run left, as a
    // run stopped midway does, is never read for this one's.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|error| {
        crate::failure::disk(format!("couldn't make {}: {error}", dir.display()))
    })?;
    let cwd = project.copy_dir().join(&project.package_dir);
    let cover = |index: usize, test: &Test| {
        let file: PathBuf = dir.join(format!("{index}.cov"));
        let _ = std::fs::remove_file(&file);
        let outcome = edition.run(
            &artifacts[test.artifact],
            &cwd,
            &[&test.name],
            Switches::Recording(&file),
            COVERAGE_LIMIT,
        );
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut reach = read_reach(&text);
        if outcome.passed && reach.busy && outcome.took >= crate::limits::PLAIN_FROM {
            reach.plain = plain_time(edition, &artifacts[test.artifact], &cwd, test, outcome.took);
        }
        (outcome, reach)
    };
    let indexed: Vec<(usize, &Test)> = tests.iter().enumerate().collect();
    let tested = AtomicUsize::new(0);
    progress(Progress::Tested {
        done: 0,
        total: tests.len(),
    });
    let mut reached = parallel_on(&indexed, workers, |worker, &(index, test)| {
        progress(Progress::TestStarted {
            worker,
            name: &test.display,
        });
        let covered = cover(index, test);
        progress(Progress::Tested {
            done: tested.fetch_add(1, Ordering::Relaxed) + 1,
            total: tests.len(),
        });
        covered
    });
    // Each test that failed, or that its library said nothing of, runs again, up to RERUNS times,
    // on the workers: a test edition whose every run is a process of its own (Xcode's) takes
    // minutes for a few failing tests in turn.
    let unsettled: Vec<(usize, &Test)> = indexed
        .iter()
        .copied()
        .filter(|&(index, _)| settled::unsettled(&reached[index].0))
        .collect();
    let rerun = parallel_on(&unsettled, workers, |_, &(index, test)| {
        settled::settle(&reached[index].0, || cover(index, test))
    });
    let mut flaky = Vec::new();
    let mut stopped = BTreeSet::new();
    // Each flaky test's run that failed, for the run that has no other test.
    let mut failed_first = Vec::new();
    let mut failing = Vec::new();
    let mut unstarted = Vec::new();
    for (&(index, _), (last, settled)) in unsettled.iter().zip(rerun) {
        if let Some(last) = last {
            reached[index] = last;
        }
        match settled {
            settled::Settled::Steady => {}
            settled::Settled::Flaky(first) => {
                flaky.push(index);
                if first.timed_out {
                    stopped.insert(index);
                }
                failed_first.push((index, first));
            }
            settled::Settled::Failing => failing.push(index),
            settled::Settled::Unstarted => unstarted.push(index),
        }
    }
    if !failing.is_empty() {
        let runs: Vec<(&Test, &Outcome)> = failing
            .iter()
            .map(|&index| (&tests[index], &reached[index].0))
            .collect();
        let log = write_log(project, &runs)?;
        let named: Vec<(&E::Artifact, &Test, &Outcome)> = failing
            .iter()
            .map(|&index| {
                let test = &tests[index];
                (&artifacts[test.artifact], test, &reached[index].0)
            })
            .collect();
        return Err(edition.tests_fail(project, &named, &log));
    }
    if !tests.is_empty() && flaky.len() == tests.len() {
        return Err(none_left(edition, project, tests, &failed_first)?);
    }
    let reach = reached
        .into_iter()
        .map(|(outcome, mut found)| {
            found.took = outcome.took;
            found
        })
        .collect();
    Ok(Covered {
        reach,
        flaky,
        stopped,
        unstarted,
    })
}

/// Each of `runs`' output, under its test's name, written to the run's `tests.log`, which is
/// returned.
fn write_log<E: Running>(
    project: &Project<E>,
    runs: &[(&Test, &Outcome)],
) -> Result<PathBuf, Failure> {
    let log = project.mutastic_dir().join("tests.log");
    let output: String = runs
        .iter()
        .map(|(test, outcome)| {
            format!(
                "── {} ──\n{}{}\n",
                test.display, outcome.stdout, outcome.stderr
            )
        })
        .collect();
    std::fs::write(&log, output).map_err(|error| {
        crate::failure::disk(format!("couldn't write {}: {error}", log.display()))
    })?;
    Ok(log)
}

/// Every test, `tests`, failed and then passed when run again on its own, so none is left to judge
/// a mutant by: a red baseline naming each, with what its run that failed, of `failed_first`,
/// failed with, as a test that ran and failed, never as a project with no tests.
fn none_left<E: Running>(
    edition: &E,
    project: &Project<E>,
    tests: &[Test],
    failed_first: &[(usize, Outcome)],
) -> Result<Failure, Failure> {
    let runs: Vec<(&Test, &Outcome)> = failed_first
        .iter()
        .map(|(index, outcome)| (&tests[*index], outcome))
        .collect();
    let log = write_log(project, &runs)?;
    let flaky: Vec<none_left::LeftOutFlaky> = runs
        .iter()
        .map(|(test, outcome)| none_left::LeftOutFlaky {
            display: &test.display,
            failed_with: if outcome.timed_out {
                let limit = crate::amounts::duration(COVERAGE_LIMIT);
                Some(format!(
                    "it was stopped after {limit}, the most a test gets"
                ))
            } else {
                edition.failed_with(test, &format!("{}\n{}", outcome.stdout, outcome.stderr))
            },
        })
        .collect();
    Ok(none_left::failure(&flaky, &log))
}

/// How long `test` takes run plainly, with no mutant in and nothing recorded: none when it doesn't
/// pass that way in twice its recorded time and ten seconds, and the recorded time stands.
fn plain_time<E: Running>(
    edition: &E,
    artifact: &E::Artifact,
    cwd: &Path,
    test: &Test,
    recorded: Duration,
) -> Option<Duration> {
    let limit = recorded * 2 + Duration::from_secs(10);
    let outcome = edition.run(artifact, cwd, &[&test.name], Switches::Off, limit);
    outcome.passed.then_some(outcome.took.min(recorded))
}

/// What the switches recorded of one test's run, a line each: `h` and a site reached, `s`, a
/// function and the whole numbers it was called with, `name=value`, and `b` when the calls were
/// so many that recording them cost the test time.
pub fn read_reach(text: &str) -> Reach {
    let mut reach = Reach::default();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("b") => reach.busy = true,
            Some("h") => {
                if let Some(id) = words.next().and_then(|id| id.parse().ok()) {
                    reach.hits.insert(id);
                }
            }
            Some("s") => {
                let Some(function) = words.next().and_then(|f| f.parse().ok()) else {
                    continue;
                };
                let values = reach.seen.entry(function).or_default();
                for pair in words {
                    if let Some((name, value)) = pair.split_once('=') {
                        if let Ok(value) = value.parse() {
                            values.entry(name.to_string()).or_default().insert(value);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    reach
}

/// For each mutant, the first live mutant at its site: what the coverage pass records.
fn first_at_site<X: crate::edition::Extension>(
    found: &Crate<X>,
    selected: &BTreeSet<usize>,
    unviable: &BTreeMap<usize, String>,
) -> Vec<u32> {
    let mut first: BTreeMap<(&Path, usize, usize), u32> = BTreeMap::new();
    for &index in selected {
        if unviable.contains_key(&index) {
            continue;
        }
        let mutant = &found.mutants[index];
        let key = (mutant.file.as_path(), mutant.site.start, mutant.site.end);
        let entry = first.entry(key).or_insert(mutant.ordinal);
        *entry = (*entry).min(mutant.ordinal);
    }
    found
        .mutants
        .iter()
        .map(|m| {
            first
                .get(&(m.file.as_path(), m.site.start, m.site.end))
                .copied()
                .unwrap_or(m.ordinal)
        })
        .collect()
}

/// What a mutant should take, and when it's slow: its covering tests' own time, and three times
/// that or half its limit, whichever comes first; and its limit, each artifact's added up, under
/// the ceiling; and its test runs, one for each artifact its covering tests are in. One no test
/// reaches, or that isn't run, costs nothing.
struct Cost {
    expected: Duration,
    slow: Duration,
    limit: Duration,
    tests: usize,
    runs: usize,
}

fn cost<X: crate::edition::Extension>(
    found: &Crate<X>,
    index: usize,
    site: u32,
    (unviable, limits): (&BTreeMap<usize, String>, &Limits),
    tests: &[Test],
    reach: &[Reach],
) -> Cost {
    let none = Cost {
        expected: Duration::ZERO,
        slow: Duration::ZERO,
        limit: Duration::ZERO,
        tests: 0,
        runs: 0,
    };
    let mutant = &found.mutants[index];
    if mutant.skipped.is_some() || unviable.contains_key(&index) {
        return none;
    }
    let (by_artifact, covering) = covering_time(site, tests, reach);
    if by_artifact.is_empty() {
        return none;
    }
    let expected: Duration = by_artifact.values().flatten().sum();
    let limit: Duration = by_artifact
        .values()
        .map(|own| limits.group(own.iter().copied(), mutant.near_unsafe.is_some()))
        .sum::<Duration>()
        .min(limits.ceiling);
    Cost {
        expected,
        slow: (expected * 3).min(limit / 2),
        limit,
        tests: covering,
        runs: by_artifact.len(),
    }
}

/// The own times of the tests that reach `site`, by artifact, and how many there are.
fn covering_time(
    site: u32,
    tests: &[Test],
    reach: &[Reach],
) -> (BTreeMap<usize, Vec<Duration>>, usize) {
    let mut by_artifact: BTreeMap<usize, Vec<Duration>> = BTreeMap::new();
    let mut covering = 0;
    for (t, test) in tests.iter().enumerate() {
        if reach[t].hits.contains(&site) {
            by_artifact
                .entry(test.artifact)
                .or_default()
                .push(reach[t].own());
            covering += 1;
        }
    }
    (by_artifact, covering)
}

/// The run's limits: for `workers` at once, under `timeout-ceiling:` or the one the suite's own
/// time gives.
fn limits_for<E: Running>(
    edition: &E,
    workers: usize,
    options: &Options<E::Own>,
    reach: &[Reach],
) -> Limits {
    let suite = reach.iter().map(Reach::own).sum();
    Limits::new(
        workers,
        edition.test_threads(),
        options.timeout_ceiling,
        suite,
    )
}

/// Where a mutant is, `src/lib.rs:120-131`, by its file and the bytes of its site, as the coverage
/// pass measures it and the tests' times are kept. Every mutant at one site shares it.
pub fn site(mutant: &Mutant) -> String {
    let file: Vec<String> = mutant
        .file
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    format!(
        "{}:{}-{}",
        file.join("/"),
        mutant.site.start,
        mutant.site.end
    )
}

/// Each site the coverage pass measured ([`site`]), with what a mutant there is expected to take:
/// the time of the tests that reach it, as [`cost`] has it, zero when none does. Only a site with
/// a switch built is measured; with `every`, the build had every mutant there is, so a site whose
/// every mutant didn't compile is measured too, at zero, as no mutant there runs.
fn measured<X: crate::edition::Extension>(
    found: &Crate<X>,
    built_set: &BTreeSet<usize>,
    unviable: &BTreeMap<usize, String>,
    tests: &[Test],
    reach: &[Reach],
    every: bool,
) -> BTreeMap<String, Duration> {
    let first = first_at_site(found, built_set, unviable);
    let mut sites = BTreeMap::new();
    for &index in built_set {
        let mutant = &found.mutants[index];
        let site = site(mutant);
        if !unviable.contains_key(&index) {
            let (by_artifact, _) = covering_time(first[index], tests, reach);
            sites.insert(site, by_artifact.values().flatten().sum());
        } else if every {
            sites.entry(site).or_insert(Duration::ZERO);
        }
    }
    sites
}

/// A selection of tests: their artifact, and the names its process ran, in order.
type Selection = (usize, Vec<String>);

/// A selection's runs with no mutant in, shared by the mutants that ask of it.
type Failing = Arc<Mutex<Samples>>;

/// The most times a selection runs with no mutant in, until its catching tests fail there, in a run
/// whose order can change a result (decision 39): one that's order-sensitive (decision 40), or has
/// a likely-flaky test. Any other runs it once: a deterministic order shows a test that fails beside
/// another the first time, and three runs for every selection that caught anything took base64's
/// share from 137 s to 345 s with no result changed.
const CLEAN_RUNS: usize = 3;

/// How many times a run's selections run with no mutant in, at most: [`CLEAN_RUNS`] when its order
/// can change a result, else once.
fn clean_runs(suspects: &BTreeSet<String>, flaky: usize, watched: &BTreeSet<String>) -> usize {
    if suspects.is_empty() && flaky == 0 && watched.is_empty() {
        1
    } else {
        CLEAN_RUNS
    }
}

/// A selection's runs with no mutant in so far.
#[derive(Default)]
struct Samples {
    /// How many of the selection's tests they ran, from the first: a later ask that needs more
    /// starts again from no runs.
    reach: usize,
    runs: usize,
    /// The tests that failed in any of them, by the name the test library runs each by.
    failing: BTreeSet<String>,
    /// Whether any run said which tests failed: one that ran out of time or died says nothing.
    answered: bool,
    /// Whether a run said nothing: the next would likely say nothing either.
    stopped: bool,
}

/// A test named order-dependent: the tests before it where it first failed that way, and the
/// mutants judged on the full suite because of it, by index.
type Named = (Vec<String>, BTreeSet<usize>);

/// What the mutants' tests do with no mutant in, kept for the run by the selection (decision 39):
/// the covering tests a run picks for a mutant can fail together where the full suite passes, as
/// one leaves state behind that another trips on. A catch counts only if its test passes among
/// the same tests, in the same order, with no mutant in; each selection that catches anything is
/// run that way once, and a selection checked already runs nothing more.
#[derive(Default)]
struct Clean {
    /// By selection, its runs with no mutant in so far and the tests that failed in any of them.
    runs: Mutex<BTreeMap<Selection, Failing>>,
    /// By test, the tests listed before it where it first failed that way, and the mutants judged
    /// on the full suite because of it, by index.
    named: Mutex<BTreeMap<String, Named>>,
}

impl Clean {
    /// The tests of `selection` that fail run together with no mutant in, as `run` runs them: run
    /// again, up to `most` times in all, until each of `asked` has failed there. The runs are kept
    /// for the selection, however many mutants ask, so one already run that often runs no more.
    /// None when no run said which tests failed.
    fn failing(
        &self,
        selection: Selection,
        reach: usize,
        asked: &[&str],
        most: usize,
        run: impl Fn() -> Outcome,
    ) -> Option<BTreeSet<String>> {
        let samples = {
            let Ok(mut runs) = self.runs.lock() else {
                return None;
            };
            Arc::clone(runs.entry(selection).or_default())
        };
        let Ok(mut samples) = samples.lock() else {
            return None;
        };
        if samples.reach < reach {
            *samples = Samples {
                reach,
                ..Samples::default()
            };
        }
        while samples.runs < most
            && !samples.stopped
            && !asked.iter().all(|test| samples.failing.contains(*test))
        {
            let outcome = run();
            samples.runs += 1;
            if outcome.passed {
                samples.answered = true;
            } else if outcome.timed_out || outcome.failures.is_empty() {
                samples.stopped = true;
            } else {
                samples.answered = true;
                samples.failing.extend(outcome.failures);
            }
        }
        samples.answered.then(|| samples.failing.clone())
    }

    /// Names `test` order-dependent, after `after`, for `mutant`, judged on the full suite.
    fn name(&self, test: &str, after: Vec<String>, mutant: usize) {
        if let Ok(mut named) = self.named.lock() {
            named
                .entry(test.to_string())
                .or_insert_with(|| (after, BTreeSet::new()))
                .1
                .insert(mutant);
        }
    }

    /// Every test named order-dependent, by name, with its mutants' ids in the order found.
    fn order_dependent<X: crate::edition::Extension>(
        &self,
        found: &Crate<X>,
    ) -> Vec<OrderDependent> {
        let Ok(named) = self.named.lock() else {
            return Vec::new();
        };
        named
            .iter()
            .map(|(test, (after, mutants))| OrderDependent {
                test: test.clone(),
                after: after.clone(),
                mutants: mutants
                    .iter()
                    .map(|&m| found.mutants[m].id.clone())
                    .collect(),
            })
            .collect()
    }
}

/// What a mutant runs against: the build, the tests the coverage pass kept with what each
/// reaches, where they run, and how a catch is taken.
struct Suite<'a, E: Running> {
    /// What the mutants' tests do with no mutant in, by selection (decision 39).
    clean: &'a Clean,
    edition: &'a E,
    artifacts: &'a [E::Artifact],
    unviable: &'a BTreeMap<usize, String>,
    tests: &'a [Test],
    reach: &'a [Reach],
    cwd: &'a Path,
    catches: Catches,
    /// The tests watched since a run named them likely flaky: each catch one makes is confirmed
    /// [`crate::watch::CONFIRMATIONS`] more times.
    watched: &'a BTreeSet<String>,
    limits: Limits,
    /// The tests that fail run one at a time with no mutant in (decision 40): a mutant's failure by
    /// one counts only if it fails alone with the mutant too.
    suspects: &'a BTreeSet<String>,
    /// Whether each suspect fails alone with a mutant in, run once for each.
    alone: &'a crate::order::Alone,
    /// How many times a selection runs with no mutant in, at most ([`clean_runs`]).
    clean_runs: usize,
    /// Whether a test never started in the coverage pass ([`Covered::unstarted`]): a mutant no
    /// other test reaches may be one it reaches, so it's not run, not `not covered`.
    unstarted: bool,
}

impl<E: Running> Clone for Suite<'_, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Running> Copy for Suite<'_, E> {}

fn result<E: Running>(found: &Crate<E>, index: usize, site: u32, suite: &Suite<E>) -> MutantResult {
    let Suite {
        edition,
        artifacts,
        unviable,
        tests,
        reach,
        cwd,
        catches,
        watched,
        limits,
        clean: _,
        suspects,
        alone: _,
        clean_runs: _,
        unstarted,
    } = *suite;
    let mutant = &found.mutants[index];
    let function = &found.functions[mutant.function];
    if let Some(reason) = &mutant.skipped {
        return skipped(index, reason.clone());
    }
    let covering: Vec<usize> = (0..tests.len())
        .filter(|&t| reach[t].hits.contains(&site))
        .collect();
    let mut inputs: BTreeMap<String, BTreeSet<i128>> = BTreeMap::new();
    for &t in &covering {
        if let Some(seen) = reach[t].seen.get(&function.ordinal) {
            for (name, values) in seen {
                inputs.entry(name.clone()).or_default().extend(values);
            }
        }
    }
    let mut result = MutantResult {
        status: Status::Survived,
        reason: None,
        covered_by: covering.iter().map(|&t| tests[t].display.clone()).collect(),
        inputs: function
            .numbers
            .iter()
            .filter_map(|(name, _)| {
                inputs
                    .get(name)
                    .map(|values| (name.clone(), values.iter().copied().collect()))
            })
            .collect(),
        ..skipped(index, String::new())
    };
    edition.listed(function, &mut result.covered_by);
    if let Some(error) = unviable.get(&index) {
        result.status = Status::Ignored;
        result.reason = Some(format!("unviable: doesn't compile ({error})"));
        result.covered_by.clear();
        return result;
    }
    if covering.is_empty() {
        if unstarted {
            result.none_started();
        } else {
            result.status = Status::NoCoverage;
        }
        return result;
    }
    // An artifact at a time, in the edition's order, so the test that catches a mutant is the
    // same in every run; within one, the covering tests run together.
    let mut by_artifact: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &t in &covering {
        by_artifact.entry(tests[t].artifact).or_default().push(t);
    }
    let one_at_a_time = mutant.near_unsafe.is_some();
    let mut groups: Vec<(Duration, usize, Vec<usize>)> = by_artifact
        .into_iter()
        .map(|(artifact, group)| {
            let own = group.iter().map(|&t| reach[t].own());
            (limits.group(own, one_at_a_time), artifact, group)
        })
        .collect();
    groups.sort_by_key(|(_, artifact, _)| edition.rank(&artifacts[*artifact]));
    let started = Instant::now();
    let live = Switches::Live(mutant.ordinal);
    let named = |group: &[usize]| {
        let mut names: Vec<&str> = group.iter().map(|&t| tests[t].name.as_str()).collect();
        // Near unsafe code, one test at a time: a mutant that corrupts memory mustn't make a
        // different test fail and take the credit.
        if mutant.near_unsafe.is_some() {
            names.push(E::ONE_AT_A_TIME);
        }
        names
    };
    // Each test's own limit too, by name, so one that hangs is stopped at its own time and not
    // the group's, where the runner can tell which tests are running.
    let each_limit = |group: &[usize]| -> BTreeMap<String, Duration> {
        group
            .iter()
            .map(|&t| {
                (
                    tests[t].name.clone(),
                    crate::limits::of_test(reach[t].own()),
                )
            })
            .collect()
    };
    // Of a group's tests, those among `failures`, as they're listed, not as they finished: the
    // threads finish in a different order each run.
    let failing = |group: &[usize], failures: &[String]| -> Vec<&Test> {
        group
            .iter()
            .map(|&t| &tests[t])
            .filter(|test| failures.contains(&test.name))
            .collect()
    };
    // A group's limit, or what's left under the ceiling when that's less, and whether it is.
    let under_ceiling = |limit: Duration| {
        let left = limits.ceiling.saturating_sub(started.elapsed());
        (limit.min(left), left < limit)
    };
    // Each group with whether it's its artifact's full suite, which a mutant is judged on when
    // its own tests there fail with no mutant in (decision 39).
    let mut groups: VecDeque<(Duration, usize, Vec<usize>, bool)> = groups
        .into_iter()
        .map(|(limit, artifact, group)| (limit, artifact, group, false))
        .collect();
    while let Some((limit, artifact, group, whole)) = groups.pop_front() {
        let mut names = named(&group);
        let (timeout, ceilinged) = under_ceiling(limit);
        let each = each_limit(&group);
        let run = |names: &[&str]| {
            edition.run_each(&artifacts[artifact], cwd, names, live, timeout, &each)
        };
        let mut outcome: Outcome = run(&names);
        crate::order::without_order(&mut outcome, suspects, &|test| {
            fails_alone_with(suite, artifact, test, live)
        });
        // Each of the group's tests started in the coverage pass: a run that started none
        // judged nothing, so the mutant is neither caught nor missed.
        if outcome.none_started(group.len()) {
            result.none_started();
            break;
        }
        result.tests_run += group.len();
        // Code a test ran exited, status 0: the test library passes, so that test didn't catch
        // it, and the tests that never ran after it run without it.
        while outcome.exited == Some(0) {
            let Some(exit) = exiting(edition, &run, &names) else {
                break;
            };
            names.retain(|name| *name != exit.as_str());
            outcome = if names.iter().any(|name| !name.starts_with("--")) {
                run(&names)
            } else {
                Outcome::passed()
            };
        }
        if outcome.timed_out {
            result.status = Status::Timeout;
            result.limit = Some(timeout);
            if ceilinged {
                result.reason = Some(crate::limits::ceiling_note(limits.ceiling));
            }
            break;
        }
        if outcome.passed {
            continue;
        }
        if let Some(code) = outcome.exited {
            // Code a test ran exited with a status that fails the test library: that test saw
            // the mutant end the process. Not a crash, and its test is the one that was running.
            if let Some(exit) = exiting(edition, &run, &names) {
                result.status = Status::Killed;
                result.killed_with = Some(format!("exit: {code}"));
                let exiting = group.iter().find(|&&t| tests[t].name == exit);
                result.killed_by_display_name =
                    exiting.and_then(|&t| tests[t].display_name.clone());
                result.killed_by = exiting.map(|&t| tests[t].display.clone()).or(Some(exit));
                break;
            }
        }
        if outcome.failed().is_none() {
            // No test failed: the process died. Run again, one test at a time and uncaptured,
            // to see how.
            names.push(E::UNCAPTURED);
            if mutant.near_unsafe.is_none() {
                names.push(E::ONE_AT_A_TIME);
            }
            let again = edition.run(&artifacts[artifact], cwd, &names, live, timeout);
            edition.crashed(&mut result, mutant.near_unsafe, &outcome, &again);
            break;
        }
        let mut failed = failing(&group, &outcome.failures);
        let selection = (&group[..], &names[..], timeout);
        match clean_check(suite, (index, artifact), selection, &mut failed, whole) {
            Checked::Stands => {}
            Checked::NoCatch => continue,
            Checked::FullSuite(tests) => {
                let own = tests.iter().map(|&t| reach[t].own());
                let limit = limits.group(own, one_at_a_time);
                groups.push_front((limit, artifact, tests, true));
                continue;
            }
        }
        // The first that failed catches it; with catches confirmed, the first whose failure
        // repeats when it runs again on its own, and that run's output is its alone.
        let mut first = 0;
        let mut alone = None;
        let confirmations = |test: &Test| {
            if watched.contains(&test.display) {
                crate::watch::CONFIRMATIONS
            } else {
                usize::from(catches.confirm)
            }
        };
        if failed.iter().any(|test| confirmations(test) > 0) {
            match repeated(&run, &failed, &confirmations, &mut result.unconfirmed) {
                Some((at, again)) => {
                    first = at;
                    alone = again.filter(|again| again.failed().is_some());
                }
                // No catch repeated, and the group's other tests passed: the next group decides.
                None => continue,
            }
        }
        let output = alone
            .as_ref()
            .map_or(&outcome.stdout, |again| &again.stdout);
        let catcher = failed.get(first).copied();
        let name = catcher.map(|test| &test.name).or(outcome.failures.first());
        let caught = edition.caught(cwd, name.map(String::as_str), output);
        result.status = Status::Killed;
        result.by_assertion = caught.by_assertion;
        result.killed_with = Some(caught.with);
        result.killed_input = caught.input;
        result.failure_origin = caught.origin;
        result.killed_by_display_name = catcher.and_then(|test| test.display_name.clone());
        result.killed_by = catcher
            .map(|test| test.display.clone())
            .or_else(|| outcome.failures.first().cloned());
        if catches.every {
            result.killed_by_all = failed[first.min(failed.len())..]
                .iter()
                .map(|test| test.display.clone())
                .collect();
        }
        break;
    }
    // Every test that catches it, not only the first: the artifacts after the one that caught it
    // run too, until one doesn't finish. Only a test's catch is added to: a crash names none.
    let by_a_test = result.status == Status::Killed && result.killed_by.is_some();
    if catches.every && by_a_test {
        if result.killed_by_all.is_empty() {
            result.killed_by_all.extend(result.killed_by.clone());
        }
        for (limit, artifact, group, _) in groups {
            let (timeout, _) = under_ceiling(limit);
            let each = each_limit(&group);
            let outcome = edition.run_each(
                &artifacts[artifact],
                cwd,
                &named(&group),
                live,
                timeout,
                &each,
            );
            let failed = failing(&group, &outcome.failures);
            if failed.is_empty() && !outcome.passed {
                break;
            }
            result
                .killed_by_all
                .extend(failed.iter().map(|test| test.display.clone()));
        }
    }
    result.took = started.elapsed();
    result
}

/// What the tests' run with no mutant in makes of a group's catch (decision 39).
enum Checked {
    /// Its test passes there: the catch counts, as do the other failures that pass there.
    Stands,
    /// On the full suite, every test that failed fails there too: no catch.
    NoCatch,
    /// The test that caught it, or one listed before it, fails there too: judged on these tests
    /// instead, the artifact's full suite, by index.
    FullSuite(Vec<usize>),
}

/// Whether the catch by the first of `failed`, of the mutant at `index` in the group `group` of
/// `artifact`, run by the names `names` within `timeout`, holds when they run with no mutant in, up
/// to the catcher, as the tests after it never decide its catch, or all of them on the full suite
/// (up to [`CLEAN_RUNS`] times for each selection). Of `failed`, those that fail there too are no
/// catch, and are taken out. On the full suite (`whole`), that's all. Otherwise, when the test that
/// caught it, or one listed before it, fails there too, and passes in the full suite with no mutant
/// in, it's named order-dependent and the mutant is judged on the full suite instead. One that
/// fails in the full suite too fails whatever the order: if it fails on its own as well, its catch
/// stands, for the false-catch guard to judge; if it passes on its own, it fails only beside the
/// other tests, mutant or not, and is no catch.
fn clean_check<E: Running>(
    suite: &Suite<E>,
    (index, artifact): (usize, usize),
    (group, names, timeout): (&[usize], &[&str], Duration),
    failed: &mut Vec<&Test>,
    whole: bool,
) -> Checked {
    let tests = suite.tests;
    let Some(catcher) = failed.first().map(|test| test.name.clone()) else {
        return Checked::Stands;
    };
    let caught_at = group
        .iter()
        .position(|&t| tests[t].name == catcher)
        .unwrap_or(group.len());
    // Off the full suite, only the tests up to the catcher decide its catch: only they run.
    let reach = if whole { usize::MAX } else { caught_at + 1 };
    let decides = |name: &&str| group.iter().take(reach).any(|&t| tests[t].name == **name);
    let asked: Vec<&str> = failed
        .iter()
        .map(|test| test.name.as_str())
        .filter(|name| decides(name))
        .collect();
    let Some(failing) = clean_failures(suite, artifact, names, reach, &asked, timeout) else {
        return Checked::Stands;
    };
    // Of `failed`, the tests that fail with no mutant in too are no catch: the others decide.
    let without = |failed: &mut Vec<&Test>| {
        failed.retain(|test| !failing.contains(&test.name));
        if failed.is_empty() {
            Checked::NoCatch
        } else {
            Checked::Stands
        }
    };
    if failing.is_empty() {
        return Checked::Stands;
    }
    let before: Vec<usize> = group
        .iter()
        .take(caught_at + 1)
        .copied()
        .filter(|&t| failing.contains(&tests[t].name))
        .collect();
    if whole || before.is_empty() {
        return without(failed);
    }
    let flags = || names.iter().filter(|name| name.starts_with("--"));
    let one_at_a_time = names.contains(&E::ONE_AT_A_TIME);
    let full = full_suite(suite, artifact, group);
    let mut full_names: Vec<&str> = full.iter().map(|&t| tests[t].name.as_str()).collect();
    full_names.extend(flags());
    let own = full.iter().map(|&t| suite.reach[t].own());
    let full_timeout = suite.limits.group(own, one_at_a_time);
    let before_names: Vec<&str> = before.iter().map(|&t| tests[t].name.as_str()).collect();
    let failing_there = clean_failures(
        suite,
        artifact,
        &full_names,
        usize::MAX,
        &before_names,
        full_timeout,
    );
    let dependent: Vec<usize> = match &failing_there {
        Some(failing_there) => before
            .into_iter()
            .filter(|&t| !failing_there.contains(&tests[t].name))
            .collect(),
        None => Vec::new(),
    };
    if dependent.is_empty() {
        // It fails with no mutant in whatever the order: on its own as well, a test the
        // false-catch guard finds; beside the others only, no catch.
        let mut alone: Vec<&str> = vec![catcher.as_str()];
        alone.extend(flags());
        let own = group
            .iter()
            .filter(|&&t| tests[t].name == catcher)
            .map(|&t| suite.reach[t].own());
        let alone_timeout = suite.limits.group(own, true);
        let fails_alone = clean_failures(
            suite,
            artifact,
            &alone,
            usize::MAX,
            &[catcher.as_str()],
            alone_timeout,
        )
        .is_none_or(|fails| fails.contains(&catcher));
        return if fails_alone {
            Checked::Stands
        } else {
            without(failed)
        };
    }
    for &t in &dependent {
        suite
            .clean
            .name(&tests[t].display, after(tests, group, t), index);
    }
    Checked::FullSuite(full)
}

/// The tests of `names`, of `artifact`, that fail run together with no mutant in within
/// `timeout`: run until each of `asked` has failed there, up to [`CLEAN_RUNS`] times for each
/// selection ([`Clean::failing`]).
/// Whether `test`, of `artifact`, fails run alone with the mutant `live` in, within its own
/// limit (decision 40): once for each test and mutant, kept for the run.
fn fails_alone_with<E: Running>(
    suite: &Suite<E>,
    artifact: usize,
    test: &str,
    live: Switches,
) -> bool {
    let Switches::Live(ordinal) = live else {
        return true;
    };
    suite.alone.fails(test, ordinal, || {
        let own = suite
            .tests
            .iter()
            .zip(suite.reach)
            .filter(|(listed, _)| listed.artifact == artifact && listed.name == test)
            .map(|(_, reach)| reach.own());
        let timeout = suite.limits.group(own, true);
        let names = [test, E::ONE_AT_A_TIME];
        let ran = suite
            .edition
            .run(&suite.artifacts[artifact], suite.cwd, &names, live, timeout);
        !ran.passed
    })
}

fn clean_failures<E: Running>(
    suite: &Suite<E>,
    artifact: usize,
    names: &[&str],
    reach: usize,
    asked: &[&str],
    timeout: Duration,
) -> Option<BTreeSet<String>> {
    let selection = (
        artifact,
        names.iter().map(|name| name.to_string()).collect(),
    );
    let (flags, tests): (Vec<&str>, Vec<&str>) =
        names.iter().partition(|name| name.starts_with("--"));
    let reach = reach.min(tests.len());
    let ran: Vec<&str> = tests[..reach].iter().chain(&flags).copied().collect();
    suite
        .clean
        .failing(selection, reach, asked, suite.clean_runs, || {
            suite.edition.run(
                &suite.artifacts[artifact],
                suite.cwd,
                &ran,
                Switches::Off,
                timeout,
            )
        })
}

/// The full suite a mutant whose tests in `group` failed without it is judged on instead, by
/// index: of `artifact`'s tests, those [`Running::full_suite`] names, in the order listed.
fn full_suite<E: Running>(suite: &Suite<E>, artifact: usize, group: &[usize]) -> Vec<usize> {
    let tests = suite.tests;
    let kept: Vec<&Test> = tests
        .iter()
        .filter(|test| test.artifact == artifact)
        .collect();
    let selected: Vec<&Test> = group.iter().map(|&t| &tests[t]).collect();
    let full = suite
        .edition
        .full_suite(&suite.artifacts[artifact], &kept, &selected);
    (0..tests.len())
        .filter(|&t| tests[t].artifact == artifact && full.contains(&tests[t].name))
        .collect()
}

/// The tests listed before `t` in `group`, by the name a run shows; when it's listed first, the
/// others in it.
fn after(tests: &[Test], group: &[usize], t: usize) -> Vec<String> {
    let at = group.iter().position(|&other| other == t).unwrap_or(0);
    let before = if at == 0 { &group[1..] } else { &group[..at] };
    before
        .iter()
        .map(|&other| tests[other].display.clone())
        .collect()
}

/// The first of `failed` whose failure repeats each time it runs again on its own against the
/// mutant, as many times as `confirmations` gives it (`--confirm-catches` once; a watched test
/// [`crate::watch::CONFIRMATIONS`] times; none, and its catch stands): its place among them, and
/// its last run, if it ran again. A test that passes once didn't catch the mutant: it's
/// `unconfirmed`, the last such kept, as the Java edition keeps it, and the next one that failed is
/// tried. A run that fails any other way, or runs out of time, confirms.
fn repeated(
    run: &impl Fn(&[&str]) -> Outcome,
    failed: &[&Test],
    confirmations: &dyn Fn(&Test) -> usize,
    unconfirmed: &mut Option<String>,
) -> Option<(usize, Option<Outcome>)> {
    'tests: for (at, test) in failed.iter().enumerate() {
        let mut last = None;
        for _ in 0..confirmations(test) {
            let again = run(&[test.name.as_str()]);
            if again.passed {
                *unconfirmed = Some(test.display.clone());
                continue 'tests;
            }
            last = Some(again);
        }
        return Some((at, last));
    }
    None
}

/// The false-catch guard's runs ([`crate::guard`]), on the run's build and the tests the coverage
/// pass kept.
struct BuildRuns<'a, E: Running> {
    progress: &'a (dyn Fn(Progress<E>) + Sync),
    suite: &'a Suite<'a, E>,
    found: &'a Crate<E>,
    /// What looks for a test to suggest for a mutant the reruns find missed.
    suggester: Option<&'a Suggester<'a>>,
    /// For each mutant, the first live mutant at its site: what the coverage pass recorded.
    first: &'a [u32],
    workers: usize,
    /// Where a test that fails on its own runs again, without what earlier runs left.
    clean: CleanCopies<'a>,
    /// The package's own directory, which the one the tests run in is a copy of.
    project: PathBuf,
}

/// Clean copies of the working directory, one for each test tried there, each deleted once it
/// has run (decision 79).
struct CleanCopies<'a> {
    working: &'a crate::working_files::WorkingFiles,
    /// Where the copies are made: in mutastic's work directory, outside the one copied.
    under: PathBuf,
    made: AtomicUsize,
}

impl<'a> CleanCopies<'a> {
    fn new(working: &'a crate::working_files::WorkingFiles, under: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&under);
        CleanCopies {
            working,
            under,
            made: AtomicUsize::new(0),
        }
    }

    /// The files a clean copy left out, when `run` passes in it; none when it fails there too,
    /// runs out of time, or nothing changed to leave out.
    fn passes(&self, run: impl Fn(&Path) -> Outcome) -> Option<Vec<String>> {
        let made = self.made.fetch_add(1, Ordering::Relaxed);
        let into = self.under.join(made.to_string());
        let left_out = self.working.copy_clean_to(&into);
        let passed = left_out.is_some() && {
            let outcome = run(&into);
            outcome.passed && !outcome.timed_out
        };
        let _ = std::fs::remove_dir_all(&into);
        left_out.filter(|_| passed)
    }
}

impl Drop for CleanCopies<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.under);
    }
}

/// Each test that failed on its own only for the files earlier runs left, with the mutants it
/// reached that ran again without it, by id (decision 79).
fn left_files<E: Running>(
    guarded: &crate::guard::Guarded,
    results: &[MutantResult],
    found: &Crate<E>,
) -> Vec<crate::run::LeftFiles> {
    guarded
        .left_files
        .iter()
        .map(|(test, left)| crate::run::LeftFiles {
            test: test.clone(),
            files: left
                .files
                .iter()
                .take(crate::run::LeftFiles::MOST_FILES)
                .cloned()
                .collect(),
            failure: left.failure.clone(),
            rerun: guarded
                .rerun
                .get(test)
                .into_iter()
                .flatten()
                .map(|&at| found.mutants[results[at].mutant].id.clone())
                .collect(),
        })
        .collect()
}

impl<E: Running> BuildRuns<'_, E> {
    fn test(&self, display: &str) -> Option<usize> {
        self.suite
            .tests
            .iter()
            .position(|test| test.display == display)
    }

    /// The test at `index` run on its own in `cwd`, with no mutant active, under the time limit
    /// a mutant's run of it has.
    fn run_alone(&self, index: usize, cwd: &Path) -> Outcome {
        let suite = self.suite;
        let test = &suite.tests[index];
        let limit = suite.limits.group([suite.reach[index].own()], true);
        suite.edition.run(
            &suite.artifacts[test.artifact],
            cwd,
            &[&test.name],
            Switches::Off,
            limit,
        )
    }
}

impl<E: Running> BuildRuns<'_, E> {
    /// What `display` does on its own, and what it failed with in the working directory.
    fn alone_with_failure(&self, display: &str) -> (Alone, String) {
        let Some(index) = self.test(display) else {
            return (Alone::Passes, String::new());
        };
        let outcome = self.run_alone(index, self.suite.cwd);
        let ran = outcome.failed().is_some() || outcome.failure.as_deref() == Some("crash");
        if outcome.passed || outcome.timed_out || !ran {
            return (Alone::Passes, String::new());
        }
        let failure = outcome.failure.unwrap_or_default();
        let alone = match self.clean.passes(|clean| self.run_alone(index, clean)) {
            Some(files) => Alone::LeftFiles(Left {
                files,
                failure: failure.clone(),
            }),
            None => Alone::Fails,
        };
        (alone, failure)
    }

    /// Tries each of `tests` that `found` says fails again, where it failed, with the files earlier
    /// runs changed there put back: one that passes failed only for those. It may read a file by
    /// its whole path, which a clean copy elsewhere doesn't change. One at a time, as each has the
    /// directory to itself.
    fn try_put_back(&self, tests: &[String], found: &mut [(Alone, String)]) {
        let mut files = BTreeSet::new();
        for (test, (alone, failure)) in tests.iter().zip(found) {
            if *alone != Alone::Fails {
                continue;
            }
            files.extend(self.clean.working.put_back(&self.project));
            let Some(index) = self.test(test).filter(|_| !files.is_empty()) else {
                continue;
            };
            let outcome = self.run_alone(index, self.suite.cwd);
            if outcome.passed && !outcome.timed_out {
                *alone = Alone::LeftFiles(Left {
                    files: files.iter().cloned().collect(),
                    failure: std::mem::take(failure),
                });
            }
        }
    }
}

impl<E: Running> crate::guard::Runs for BuildRuns<'_, E> {
    fn time_of(&self, test: &str) -> Duration {
        self.test(test)
            .map_or(Duration::ZERO, |index| self.suite.reach[index].own())
    }

    /// On its own, with no mutant active, under the time limit a mutant's run of it has. A process
    /// that couldn't start, or ran out of time, isn't evidence; one that failed or crashed is.
    fn fails_alone(&self, display: &str) -> bool {
        self.alone(display) != Alone::Passes
    }

    /// As [`BuildRuns::fails_alone`]; one that fails runs once more in a clean copy of the working
    /// directory, and passing there failed only for what earlier runs left (decision 79).
    fn alone(&self, display: &str) -> Alone {
        self.alone_with_failure(display).0
    }

    /// Each on its own, on the run's workers: an edition whose every run is a process of its own
    /// (Xcode's) took minutes to run a few dozen catching tests one after another.
    fn checking(&self, doing: &'static str, done: usize, total: usize) {
        (self.progress)(Progress::Checking { doing, done, total });
    }

    fn failing_alone(&self, tests: &[String]) -> BTreeMap<String, Alone> {
        let tally = Tally::start(CATCHERS, tests.len(), |doing, done, total| {
            self.checking(doing, done, total)
        });
        let mut found = parallel(tests, self.workers, |test| {
            let alone = self.alone_with_failure(test);
            tally.one_done();
            alone
        });
        self.try_put_back(tests, &mut found);
        tests
            .iter()
            .zip(found.into_iter().map(|(alone, _)| alone))
            .filter(|(_, alone)| *alone != Alone::Passes)
            .map(|(test, alone)| (test.clone(), alone))
            .collect()
    }

    fn run_again(
        &self,
        results: &[MutantResult],
        indexes: &[usize],
        left_out: &BTreeSet<String>,
        doing: &'static str,
    ) -> Vec<MutantResult> {
        let (tests, reach): (Vec<Test>, Vec<Reach>) = self
            .suite
            .tests
            .iter()
            .zip(self.suite.reach)
            .filter(|(test, _)| !left_out.contains(&test.display))
            .map(|(test, reach)| (test.clone(), reach.clone()))
            .unzip();
        let mutants: Vec<usize> = indexes.iter().map(|&at| results[at].mutant).collect();
        let suite = Suite {
            tests: &tests,
            reach: &reach,
            ..*self.suite
        };
        let tally = Tally::start(doing, mutants.len(), |doing, done, total| {
            self.checking(doing, done, total)
        });
        parallel(&mutants, self.workers, |&mutant| {
            let again = result(self.found, mutant, self.first[mutant], &suite);
            let again = with_suggestion(self.suggester, again);
            tally.one_done();
            again
        })
    }
}

/// `result` with the test that would catch it, when there's one to find.
fn with_suggestion(suggester: Option<&Suggester>, mut result: MutantResult) -> MutantResult {
    if let Some(suggester) = suggester {
        result.suggestion = suggester(&result);
    }
    result
}

/// The test whose code exits the process, found by running `names` again one at a time: `None`
/// if, run that way, none does.
fn exiting<E: Running>(
    edition: &E,
    run: &impl Fn(&[&str]) -> Outcome,
    names: &[&str],
) -> Option<String> {
    let mut one_at_a_time = names.to_vec();
    if !one_at_a_time.contains(&E::ONE_AT_A_TIME) {
        one_at_a_time.push(E::ONE_AT_A_TIME);
    }
    let again = run(&one_at_a_time);
    again.exited.and_then(|_| edition.running(&again.stdout))
}

/// `id` names no mutant of the project: one a digit or a swap away, if there is one, with the
/// line corrected to it; else the command that lists them all, without running anything.
pub fn not_a_mutant<X: crate::edition::Extension>(
    id: &str,
    package: &str,
    dir: &str,
    found: &Crate<X>,
) -> Failure {
    let ids = found.mutants.iter().map(|mutant| mutant.id.as_str());
    match crate::similar::closest_within(id, ids, 1) {
        Some(close) => Code::UnknownId
            .with(format!(
                "{id} isn't a mutant of {package}. There's one called {close}."
            ))
            .correcting(id, close),
        None => Code::UnknownId.with(format!(
            "{id} isn't a mutant of {package}. To see its mutants:\n  mutastic mutants {}",
            tastic_output::untrusted::shell_word(dir)
        )),
    }
}

/// Runs `work` on each item on `workers` threads, keeping the items' order in the results.
/// A panic in `work` is the caller's: it's raised again here, never a shorter result.
pub fn parallel<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    parallel_on(items, workers, |_, item| work(item))
}

/// [`parallel`], telling `work` which worker, from 0, runs each item: for a line per worker.
pub fn parallel_on<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    work: impl Fn(usize, &T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let (next, work) = (&next, &work);
    let mut results: Vec<(usize, R)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.max(1))
            .map(|worker| {
                scope.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break;
                        };
                        done.push((index, work(worker, item)));
                    }
                    done
                })
            })
            .collect();
        // A worker that panicked takes its results with it: the run fails, rather than going on as
        // if those items had never been, which a kept record would then compare against.
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// An edition whose tests are named by `.`, with the default names, and one that also takes a
    /// suite's name without its module, as its own names say.
    struct Dotted;
    struct Suites;

    macro_rules! configuring {
        () => {
            const SEPARATOR: &'static str = ".";
            const ROOT: &'static str = "";
            const NO_FILTERS: &'static str = "";
            fn arid_rule(_: &str) -> Option<&'static str> {
                None
            }
            fn arid_ids() -> Vec<&'static str> {
                Vec::new()
            }
            fn set(_: &str) -> Vec<&'static str> {
                Vec::new()
            }
            fn operators() -> Vec<&'static str> {
                Vec::new()
            }
        };
    }

    impl Configuring for Dotted {
        configuring!();
    }

    impl Configuring for Suites {
        configuring!();
        fn test_names(test: &str) -> Vec<String> {
            let mut names = vec![test.to_string()];
            names.extend(test.split_once('.').map(|(_, rest)| rest.to_string()));
            names
        }
    }

    fn left_out(test: &str) -> LeftOut {
        LeftOut {
            test: test.into(),
            reason: None,
            matched: true,
            maybe: None,
        }
    }

    #[test]
    fn a_name_leaves_out_what_the_editions_names_for_a_test_say() {
        assert_eq!(Dotted::test_names("a.b.c"), ["a.b.c", "a.b", "a"]);
        let tests: BTreeSet<String> = ["Module.Suite"].map(String::from).into();
        assert!(!checked::<Dotted>(&[left_out("Suite")], &tests)[0].matched);
        assert!(checked::<Suites>(&[left_out("Suite")], &tests)[0].matched);
        assert!(leaves_out::<Suites>(&[left_out("Suite")], "Module.Suite"));
        assert!(!leaves_out::<Dotted>(&[left_out("Suite")], "Module.Suite"));
    }

    /// A run with no mutant in that fails `failures`, or passes with none.
    fn outcome(failures: &[&str]) -> Outcome {
        Outcome {
            passed: failures.is_empty(),
            failures: failures.iter().map(|name| name.to_string()).collect(),
            ..Outcome::default()
        }
    }

    /// Runs that go as `script` says, one after another, counted.
    fn scripted<'a>(
        script: &'a RefCell<Vec<Outcome>>,
        runs: &'a Cell<usize>,
    ) -> impl Fn() -> Outcome + 'a {
        move || {
            runs.set(runs.get() + 1);
            script.borrow_mut().remove(0)
        }
    }

    fn selection() -> Selection {
        (0, vec!["a".to_string(), "b".to_string()])
    }

    /// A run whose order can change a result checks each selection up to [`CLEAN_RUNS`] times: one
    /// with tests that depend on their order, a flaky test, or a watched one. Any other, once.
    #[test]
    fn a_selection_runs_once_unless_order_can_change_a_result() {
        let none = BTreeSet::new();
        let one = BTreeSet::from(["t".to_owned()]);
        assert_eq!(clean_runs(&none, 0, &none), 1);
        assert_eq!(clean_runs(&one, 0, &none), CLEAN_RUNS);
        assert_eq!(clean_runs(&none, 1, &none), CLEAN_RUNS);
        assert_eq!(clean_runs(&none, 0, &one), CLEAN_RUNS);
    }

    /// The tests that start a process or wait on the clock: the end-to-end tier.
    mod e2e;
}
