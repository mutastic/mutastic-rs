//! A run's result, as every edition reports it: each mutant's fate ([`MutantResult`]), the run's
//! counts, times and score ([`Report`]), and what the run left out and why: the tests it was told
//! to leave out, the flaky and the likely flaky. What an edition knows of a run besides is its
//! own ([`Extension::Run`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::at::Lines;
use crate::edition::Extension;
use crate::project::Project;
use crate::sites::Crate;
use crate::status::Status;

/// One mutant's result: its fate, the tests that reached and caught it, and what its card says.
#[derive(Clone, Debug)]
pub struct MutantResult {
    /// Index into `Crate::mutants`.
    pub mutant: usize,
    /// Its fate.
    pub status: Status,
    /// Why it was skipped, `unviable: …`.
    pub reason: Option<String>,
    /// The tests that reach it.
    pub covered_by: Vec<String>,
    /// The test that caught it, when one did.
    pub killed_by: Option<String>,
    /// The name the code of the test that caught it gives it to be shown by, as the code gives
    /// it, unescaped ([`crate::parts::Test::display_name`]): the events' `caughtByDisplayName`.
    pub killed_by_display_name: Option<String>,
    /// How the test that caught it failed, such as `panic`, `exit: 1` or `crash: signal 15`.
    pub killed_with: Option<String>,
    /// The input the property test that caught it says it failed on, `xs = [0, 0]`, when one
    /// did and its framework prints it.
    pub killed_input: Option<String>,
    /// With `--kill-matrix`, every covering test that catches it, `killed_by` first, then the
    /// rest in the order they're listed; empty otherwise, and when no test did.
    pub killed_by_all: Vec<String>,
    /// With `--confirm-catches`, a test that failed against the mutant, then passed against it
    /// when run again on its own: its catch didn't count, and the other covering tests decided.
    pub unconfirmed: Option<String>,
    /// Where the catching test's failure came from: `assertion`, `test`, `code` or `unknown`
    /// (the Rust edition's `origin`).
    pub failure_origin: Option<String>,
    /// A test that failed against the mutant, then failed on its own with no mutant in too: its
    /// catch didn't count, and the mutant ran again without it.
    pub false_catch_by: Option<String>,
    /// A test the run named likely flaky that had caught the mutant, so its catch didn't count:
    /// the mutant ran again without it, and this result is what the other covering tests made of it
    /// (decision 27). `false_catch_by` instead when the test failed on its own.
    pub flaky_catch_by: Option<String>,
    /// How many tests ran against it.
    pub tests_run: usize,
    /// A timed-out mutant's time limit: what its tests were stopped at.
    pub limit: Option<Duration>,
    /// How long it took to run.
    pub took: Duration,
    /// The whole numbers its function was called with, by parameter.
    pub inputs: BTreeMap<String, Vec<i128>>,
    /// A test that would catch it, found by running its function with and without it.
    pub suggestion: Option<Suggestion>,
    /// Whether the test that caught it failed on an assertion of its own (`assert!`,
    /// `assert_eq!`), not on a panic in the code it ran: what an audit of the arid rules counts.
    pub by_assertion: bool,
    /// For a mutant not covered only because the tests that reached it fail on their own, with no
    /// mutant in, those tests, sorted (decision 80); empty otherwise.
    pub covered_only_by: Vec<String>,
}

impl MutantResult {
    /// Its tests ran and none started ([`crate::parts::Outcome::none_started`]): no test judged
    /// it, so it's neither caught nor missed, and out of the score, skipped as
    /// [`NONE_STARTED`](crate::parts::NONE_STARTED), `not run: no test started`.
    pub fn none_started(&mut self) {
        self.status = Status::Ignored;
        self.reason = Some(crate::parts::NONE_STARTED.to_string());
    }
}

/// A run's result: the project, what the run found, each mutant's result, and the run's counts,
/// times and verdict.
#[derive(Debug)]
pub struct Report<X: Extension = ()> {
    /// The project the run tested.
    pub project: Project<X>,
    /// What the run found: the files, functions and mutants.
    pub found: Crate<X>,
    /// Each mutant's result.
    pub results: Vec<MutantResult>,
    /// How many tests there are.
    pub tests: usize,
    /// How many test runs the mutants took, all told: the coverage pass's aren't counted.
    pub test_runs: usize,
    /// How many times the crate was compiled with mutants in.
    pub rounds: usize,
    /// The workers the mutants ran on.
    pub workers: usize,
    /// The score the run must reach to pass, as a percentage.
    pub threshold: f64,
    /// Reading, building and listing the tests, the build included.
    pub setup: Duration,
    /// The build alone, of `setup`; zero when it wasn't timed here.
    pub build: Duration,
    /// The coverage pass.
    pub coverage: Duration,
    /// Running the mutants.
    pub mutants: Duration,
    /// Checking each catch on the code as it is, after the mutants, when there was a miss.
    pub checking: Option<Duration>,
    /// Writing the report files, after the run, when there were any to write: `took` counts it.
    pub reporting: Option<Duration>,
    /// Whether `run-started` and each `mutant-finished` went out live, with the run's progress,
    /// rather than with the rest.
    pub streamed: bool,
    /// The whole run.
    pub took: Duration,
    /// How long the machine slept during the run, which `took` leaves out, when it's worth saying
    /// (see [`crate::slept`]); else zero.
    pub slept: Duration,
    /// When the run started, `15:04:05` on the local clock, when the clock could be read.
    pub started_at: Option<String>,
    /// When the run started, for `mutation.json`.
    pub started: std::time::SystemTime,
    /// The report files written, as `run-finished` lists them: `target/mutastic/mutation.json`,
    /// from the directory mutastic was pointed at.
    pub reports: Vec<String>,
    /// The same files, each whole: the summary shows them from where mutastic runs, and links
    /// them.
    pub written: Vec<std::path::PathBuf>,
    /// Beside the HTML report this run wrote, the folder of a page for each mutant it didn't catch,
    /// which opens the report on that mutant: what the human output's ids link to.
    pub pages: Option<std::path::PathBuf>,
    /// The ignores whose line has changed since: they no longer hold, and their mutants ran.
    pub stale_ignores: Vec<String>,
    /// What to run next, said after the run (decision 74): none until the command that ran it
    /// says, and none with `MUTASTIC_HINTS=0`.
    pub hints: Vec<crate::hints::Hint>,
    /// The change the run was scoped to, with `--since`.
    pub scope: Option<Scope>,
    /// The tests that failed in the coverage pass and passed when run again, then those that
    /// caught a mutant and failed on their own with no mutant in: left out of the run.
    pub flaky: Vec<Flaky>,
    /// Each mutant that ran again without a test that fails on its own, by its index in
    /// `found.mutants`: its first result, which its `mutant-finished` gives, before the
    /// `mutant-revised` with the result in `results`.
    pub revised: BTreeMap<usize, MutantResult>,
    /// The tests the run named likely flaky: none of their catches count, as each mutant one
    /// reached ran again without it (decision 27).
    pub likely_flaky: Vec<LikelyFlaky>,
    /// The tests an earlier run named, whose catches this run confirmed
    /// [`crate::watch::CONFIRMATIONS`] more times each.
    pub watched: Vec<crate::watch::Watched>,
    /// The tests that failed with no mutant in among a mutant's tests, in their order, so the
    /// mutant was judged on the full suite (decision 39).
    pub order_dependent: Vec<OrderDependent>,
    /// The tests that failed on their own after the mutants only for the files earlier runs left
    /// in the working directory, each passing in a clean copy of it (decision 79), in the order
    /// found.
    pub left_files: Vec<LeftFiles>,
    /// Which share of a split run this is (`--shard`), and what it ran on.
    pub share: Option<Tag>,
    /// The operators the run used, by id: a score is a share of what they make.
    pub operators: Vec<&'static str>,
    /// This run against the last full run under the same operators, when there was one.
    pub comparison: Option<crate::record::Comparison>,
    /// With `--fail-on-new`, the baseline the run is judged by: it passes on the misses the
    /// baseline doesn't hold, not on its score.
    pub fail_on_new: Option<crate::baseline::FailOnNew>,
    /// Whether the build and the coverage pass ran: not when no mutant was there to run, unless
    /// `--force-coverage` asked for them anyway.
    pub built: bool,
    /// Whether the run was of some mutants, asked for by id (`--only`) or by their lines (`--at`):
    /// each one's fate is the verdict, not a score, as the Java edition judges it.
    pub only: bool,
    /// With `--at`, the lines asked for: the count line names them, and `run-started` and
    /// `run-finished` carry them.
    pub at: Vec<Lines>,
    /// In an audit of the arid rules (`MUTASTIC_ARID=audit`), each arid mutant's result when run
    /// anyway, in the order found; none otherwise. Never in `results`, the counts or the score.
    pub audited: Vec<MutantResult>,
    /// The tests the run was told to leave out, mutastic.yaml's `exclude-tests:` then
    /// `--exclude-tests`, as given: the summary names them, each with its reason.
    pub left_out: Vec<LeftOut>,
    /// Each site the coverage pass measured, with the time of the tests that reach it, flaky tests
    /// left out: what `test-times.tsv` keeps. Empty when nothing was built.
    pub measured: BTreeMap<String, Duration>,
    /// Each test the run's mutants were tried against, by its display name, with its own time with
    /// no mutant in: empty when no test ran here, as for shares put together.
    pub test_times: Vec<(String, Duration)>,
    /// What the edition knows of the run besides: the Rust edition's, the compiler's version,
    /// the build's profile and how much unsafe code it mutated.
    pub ext: X::Run,
}

/// A test a run leaves out, by its name as given, and why: the reason under mutastic.yaml's
/// `exclude-tests:`, or none for one `--exclude-tests` adds for one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    /// The test's name, as given.
    pub test: String,
    /// Why it's left out: none for one `--exclude-tests` adds.
    pub reason: Option<String>,
    /// Whether it names one of the run's tests, run or ignored: false for one that left nothing
    /// out, which the run says (decision 28). True until the tests are listed.
    pub matched: bool,
    /// For one that matched no test, the test it's close to by the close-name rule: offered,
    /// never acted on.
    pub maybe: Option<String>,
}

impl LeftOut {
    /// mutastic.yaml's tests, then each of the command line's not among them.
    pub fn listed(configured: &[ExcludedTest], given: &[String]) -> Vec<LeftOut> {
        let mut all: Vec<LeftOut> = configured
            .iter()
            .map(|test| LeftOut {
                test: test.test.clone(),
                reason: Some(test.reason.clone()),
                matched: true,
                maybe: None,
            })
            .collect();
        for test in given {
            if !all.iter().any(|kept| &kept.test == test) {
                all.push(LeftOut {
                    test: test.clone(),
                    reason: None,
                    matched: true,
                    maybe: None,
                });
            }
        }
        all
    }

    /// Each test's name, in order.
    pub fn names(left_out: &[LeftOut]) -> Vec<String> {
        left_out.iter().map(|test| test.test.clone()).collect()
    }
}

impl<X: Extension> Report<X> {
    /// How many mutants have `status` as their fate.
    pub fn count(&self, status: Status) -> usize {
        self.results.iter().filter(|r| r.status == status).count()
    }

    /// Mutants out of the score: skipped, crashed where a crash proves nothing, or not reached.
    pub fn unscored(&self) -> usize {
        self.count(Status::Ignored)
            + self.count(Status::RuntimeError)
            + self.count(Status::NotReached)
    }

    /// (caught + timed out) / (all − unscored), or `None` with nothing to score.
    pub fn score(&self) -> Option<f64> {
        let scored = self.results.len() - self.unscored();
        let detected = self.count(Status::Killed) + self.count(Status::Timeout);
        (scored > 0).then_some(100.0 * detected as f64 / scored as f64)
    }

    /// The score of the code the tests reach.
    pub fn covered_score(&self) -> Option<f64> {
        let scored = self.results.len() - self.unscored() - self.count(Status::NoCoverage);
        let detected = self.count(Status::Killed) + self.count(Status::Timeout);
        (scored > 0).then_some(100.0 * detected as f64 / scored as f64)
    }

    /// The tests that caught mutants and fail on their own with no mutant in.
    pub fn failing_alone(&self) -> Vec<&Flaky> {
        self.flaky
            .iter()
            .filter(|flaky| flaky.fails_alone)
            .collect()
    }

    /// Whether the run passes: never with a test that caught mutants and fails on its own, as its
    /// catches can't be trusted; with `--fail-on-new`, when no mutant no test catches is new;
    /// otherwise when the score reaches the threshold.
    pub fn passed(&self) -> bool {
        if !self.failing_alone().is_empty() {
            return false;
        }
        if self.only {
            return self.results.iter().all(|result| result.status.settled());
        }
        match &self.fail_on_new {
            Some(judged) => judged.passes(self),
            None => self.score().is_none_or(|score| score >= self.threshold),
        }
    }
}

/// How a caught mutant's tests run, as the Java edition's `Catches`: each catch run once more to
/// confirm it (`--confirm-catches`), and every covering test run, not only up to the first catch
/// (`--kill-matrix`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Catches {
    /// `--confirm-catches`: each catch is run once more to confirm it.
    pub confirm: bool,
    /// `--kill-matrix`: every covering test runs, not only up to the first catch.
    pub every: bool,
}

/// The change a run was scoped to: what it's since, and the crate's lines and files it touched.
#[derive(Clone, Debug)]
pub struct Scope {
    /// What the change is measured from, as `--since` names it.
    pub since: String,
    /// The crate's lines the change touched.
    pub lines: usize,
    /// The crate's files the change touched.
    pub files: usize,
}

/// A test `exclude-tests:` leaves out: a test that fails here on its own, until it's fixed, by
/// its name as `--exclude-tests` takes it, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcludedTest {
    /// The test's name, as `--exclude-tests` takes it.
    pub test: String,
    /// Why it's left out.
    pub reason: String,
}

/// What the probe found: the numbers (the receiver's first), what the call gives today, as a
/// literal, and what it gives with the mutant in: a literal, `panics` or `doesn't return`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// The numbers the call is made with, the receiver's first.
    pub values: Vec<i128>,
    /// What the call gives today, as a literal.
    pub today: String,
    /// What it gives with the mutant in: a literal, `panics` or `doesn't return`.
    pub mutated: String,
    /// The covering test the receiver is made as, `tests::small_orders`, when the call makes it
    /// the same way: its reader knows that one, and a field it keeps has the tests' value.
    pub built_by: Option<String>,
}

/// A test left out of the run because it failed, then passed when run again; or because it caught
/// mutants, then failed on its own with no mutant in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flaky {
    /// The test, as the run shows it: `raffle::a_draw_is_a_ticket`.
    pub test: String,
    /// It caught mutants, then failed on its own with no mutant in, run again after them: it
    /// passed among the others, so it counts on what something else sets up or leaves behind.
    pub fails_alone: bool,
    /// What the code it ran reaches that answers differently every run: `SystemTime::now`.
    pub reaches: Vec<String>,
    /// The same, in the test's own code: its module, or its file under `tests/`.
    pub reaches_in_test: Vec<String>,
    /// It never failed: the coverage pass stopped it at its time limit, then it passed. It's slow,
    /// not random.
    pub stopped: Option<Stopped>,
}

/// A test the coverage pass stopped at its time limit, which passed when run again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The most time the coverage pass gives a test.
    pub limit: std::time::Duration,
    /// How long it took when it passed.
    pub passed_in: std::time::Duration,
}

/// What named a test, in the order the events list them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// With the code unchanged, a mutant it caught changed result since the last run.
    Changed,
    /// A catch of it didn't repeat when confirmed.
    NotRepeated,
    /// Run again after the mutants on its own with no mutant in, it failed.
    FailsAlone,
}

impl Reason {
    /// As the events say it.
    pub fn name(self) -> &'static str {
        match self {
            Reason::Changed => "changed-since-last-run",
            Reason::NotRepeated => "catch-not-repeated",
            Reason::FailsAlone => "fails-alone",
        }
    }

    /// The reason the events name `name`.
    pub fn named(name: &str) -> Option<Reason> {
        [Reason::Changed, Reason::NotRepeated, Reason::FailsAlone]
            .into_iter()
            .find(|reason| reason.name() == name)
    }
}

/// A test that failed with no mutant in among the tests a mutant ran, in their order, where the
/// full suite passes (decision 39): one that trips on what a test before it left behind. Its
/// failures there weren't catches, and those mutants were judged on the full suite instead. Not
/// flaky: its other catches count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderDependent {
    /// The test, as the run shows it.
    pub test: String,
    /// The tests listed before it where it first failed that way; when it was listed first, the
    /// others there.
    pub after: Vec<String>,
    /// The mutants judged on the full suite because it failed without them, by id, in the order
    /// found.
    pub mutants: Vec<String>,
}

/// A test that caught mutants, failed on its own after them with no mutant in, and passed in a
/// clean copy of the working directory, or once the files earlier runs damaged were put back
/// (decision 79): what earlier runs left there made it fail. It doesn't stop the run passing, but
/// none of its catches count, as it may have failed for those files with a mutant in too: each
/// mutant it reached ran again without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftFiles {
    /// The test, as the run shows it: `outbox::a_sent_message_is_not_left_unsent`.
    pub test: String,
    /// The files the run's tests made, changed or deleted in the working directory, which the
    /// clean copy left out: by path from it, with `/`, sorted, at most [`LeftFiles::MOST_FILES`].
    pub files: Vec<String>,
    /// What it failed with in the working directory, as `caughtWith` says it (`panic`); empty when
    /// the run didn't say.
    pub failure: String,
    /// The mutants it reached that ran again without it, by id.
    pub rerun: Vec<String>,
}

impl LeftFiles {
    /// The most files named.
    pub const MOST_FILES: usize = 10;
}

/// A test the run named likely flaky, and what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LikelyFlaky {
    /// The test, as the run shows it.
    pub test: String,
    /// What named it, each with the ids of the mutants whose results it changed that way.
    pub by_reason: BTreeMap<Reason, BTreeSet<String>>,
    /// The ids of the mutants it reached that ran again without it.
    pub rerun: BTreeSet<String>,
}

impl LikelyFlaky {
    /// Every mutant whose result it changed, whatever the reason.
    pub fn mutants(&self) -> BTreeSet<String> {
        self.by_reason.values().flatten().cloned().collect()
    }

    /// The mutants it changed for `reason`: none when that didn't name it.
    pub fn mutants_for(&self, reason: Reason) -> Vec<String> {
        self.by_reason
            .get(&reason)
            .map(|ids| ids.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Which share of a split run this is, and what it ran on, as `run-started` says it: the shares of
/// one run are of the same count, mutastic and code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Which share this is, from 1.
    pub number: usize,
    /// How many shares the run is split into.
    pub of: usize,
    /// The version of mutastic that ran it.
    pub version: String,
    /// What it ran on, as `run-started` says it: the same in every share of one run.
    pub code: String,
}

impl Tag {
    /// As `run-started` gives it.
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "number": self.number,
            "of": self.of,
            "version": self.version,
            "code": self.code,
        })
    }
}
