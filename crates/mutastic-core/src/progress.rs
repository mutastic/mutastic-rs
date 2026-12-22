//! What a run says while it runs, on stderr, so stdout stays the result: a line for every phase,
//! a live block redrawn in place on a terminal, and a heartbeat line everywhere else, so a run is
//! never silent. `PROGRESS.md` at the repository's root is the contract, shared with the Java
//! edition word for word.
//!
//! A run tells it where it is with a [`Step`]. What only an edition knows, it gives through
//! [`Progressing`]: its build tool's words, its compiler's name, what `run-started` says of its
//! build, and the terminal, whose width, keys and signals an edition reads as it can
//! ([`Terminal`]).

#![expect(
    clippy::disallowed_methods,
    reason = "whether a CI, an agent or a dumb terminal is watching"
)]

pub mod frames;

use std::io::{IsTerminal as _, Write as _};
use std::marker::PhantomData;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::amounts::count;
use crate::edition::Extension;
use crate::parts::Building;
use crate::project::Project;
use crate::report::{self, Reporting, Style};
use crate::run::MutantResult;
use crate::sites::Crate;
use crate::status::Status;

pub use frames::{Builder, Counts, Phase, View, Worker};

/// A line to stderr that can't panic.
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

/// What an edition's progress says that only it knows.
pub trait Progressing: Reporting {
    /// Its build tool's words, as the progress lines say them.
    const BUILDER: Builder;
    /// Its compiler's name, before the version the coverage line gives.
    const COMPILER: &'static str;
    /// What `run-started` says of a run besides its build's settings, as the run starts: the Rust
    /// edition's, how unsafe code is treated.
    type Started: Send;
    /// The terminal the live block is drawn on.
    type Terminal: Terminal;

    /// `run-started`'s own fields, from the build's settings and [`Progressing::Started`].
    fn started(settings: &Value, started: &Self::Started) -> Map<String, Value>;
}

/// The terminal a run's progress is drawn on: its width, its keys, the signals that stop a run,
/// and the tab's progress (OSC 9;4). An edition reads them as its platform lets it.
pub trait Terminal {
    /// Holds the terminal while the live block is drawn, and gives it back as it was when dropped.
    type Guard: Send;
    /// Listens for `t` on the terminal's input while it's held.
    type Keys: Send;
    /// What clears the tab's progress.
    const TAB_CLEARED: &'static str;

    /// Takes hold of the terminal for the live block, until the guard is dropped.
    fn guard() -> Self::Guard;
    /// Starts listening for keys on the terminal's input.
    fn keys() -> Self::Keys;
    /// Whether `keys` hears a key.
    fn listening(keys: &Self::Keys) -> bool;
    /// Whether the terminal, as `var` reads its environment, draws the tab's progress.
    fn tab_progress(var: impl Fn(&str) -> Option<String>) -> bool;
    /// Notes whether the tab's progress is shown, to clear it if the run is stopped.
    fn tab_shown(shown: bool);
    /// Starts listening for the signals that stop a run, or ask what's running.
    fn listen_for_signals();
    /// Whether a signal has asked the run to stop.
    fn stopping() -> bool;
    /// Whether someone has asked what's running since the last time this said so.
    fn asked() -> bool;
    /// The terminal's width, in columns, when it's one.
    fn width() -> Option<usize>;
}

/// Where a run is, as it tells its progress.
pub enum Step<'a, X: Extension> {
    /// The one build of every mutant is starting, by the build tool the project's read named.
    Building {
        /// The mutants chosen to run.
        mutants: usize,
        /// The build tool, as the progress names it.
        builder: Builder,
    },
    /// The build tool is at work on the build.
    Compiling(Building<'a>),
    /// The build is done: each round's step, the mutants withdrawn as they didn't compile, and
    /// the settings it built with.
    Built {
        /// The mutants chosen to run.
        mutants: usize,
        /// How long the build took.
        took: Duration,
        /// Each round's step, in the order built.
        rounds: &'a [&'a str],
        /// How many mutants were withdrawn as they didn't compile.
        withdrawn: usize,
        /// The settings it built with, the build's profile for `run-started`.
        profile: &'a Value,
        /// `run-started`'s `propertyTests`, read once the build has resolved the frameworks'
        /// versions.
        properties: Option<Value>,
    },
    /// A worker of the coverage pass starts a test.
    TestStarted {
        /// The worker that runs it.
        worker: usize,
        /// The test's name.
        name: &'a str,
    },
    /// The coverage pass has run `done` of its `total` tests.
    Tested {
        /// How many tests have run.
        done: usize,
        /// How many tests the pass runs.
        total: usize,
    },
    /// The check for tests that depend on their order, after the coverage pass, has run `done` of
    /// its `total` test binaries.
    Ordering {
        /// How many test binaries have run.
        done: usize,
        /// How many test binaries the check runs.
        total: usize,
    },
    /// The tests ran once each, recording what they reach; the mutants run next.
    Covered {
        /// How many tests the coverage pass has.
        tests: usize,
        /// The compiler's version.
        toolchain: &'a str,
        /// How long the coverage pass took.
        took: Duration,
        /// How many mutants run next.
        mutants: usize,
        /// The tests left out because they failed, then passed when run again.
        flaky: usize,
        /// What the mutants should take, all told: each the time its covering tests took.
        cost: Duration,
        /// How many test runs the mutants take, all told: one for each artifact a mutant's covering
        /// tests are in. Each costs a start-up of its own whatever its tests take.
        runs: usize,
        /// What the run found of its tests, a line each after the coverage line: that they write
        /// in the directory they share, so the mutants run one at a time (decision 37), and that
        /// they depend on their order (decision 40).
        notes: &'a [String],
        /// The mutants found, and those of them about to run, by index: what a run of every
        /// mutant plans by, such as how many a run of a change would take of them (decision 74).
        found: &'a Crate<X>,
        /// Those of `found` about to run, by index: none for an estimate.
        chosen: &'a [usize],
        /// The workers the mutants run on.
        workers: usize,
    },
    /// The results are the shares' (`--from-shards`): none run here.
    FromShares {
        /// The line to show: how many shares, from where, with how many mutants.
        summary: &'a str,
        /// How many mutants have results.
        mutants: usize,
    },
    /// No mutant is there to run, so nothing is built and no test runs.
    NothingToRun,
    /// A worker starts a mutant, expected to take `expected`, as its covering tests did; it's
    /// slow past `slow`, and timed out at `limit`.
    MutantStarted {
        /// The worker that runs it.
        worker: usize,
        /// The mutants found.
        found: &'a Crate<X>,
        /// The mutant, by its index in `found`.
        mutant: usize,
        /// What it's expected to take.
        expected: Duration,
        /// How long it runs before it's slow.
        slow: Duration,
        /// How long it runs before it's timed out.
        limit: Duration,
        /// The tests that cover it.
        tests: usize,
    },
    /// One mutant has its first result, the result itself, in the project and among the mutants
    /// it's of; `cost` is what it was expected to take, in `runs` test runs. Its
    /// `mutant-finished` goes out live.
    MutantFinished {
        /// The mutant's result.
        result: &'a MutantResult,
        /// The mutants it's one of.
        found: &'a Crate<X>,
        /// The project it's in.
        project: &'a Project<X>,
        /// The worker that ran it.
        worker: usize,
        /// What it was expected to take.
        cost: Duration,
        /// The test runs it was expected to take.
        runs: usize,
    },
    /// Every mutant of one source file has its result, in the order found, `took` after its first
    /// started.
    FileFinished {
        /// The mutants found.
        found: &'a Crate<X>,
        /// The file's results, in the order found.
        results: &'a [MutantResult],
        /// How long since the file's first mutant started.
        took: Duration,
    },
    /// Every mutant has its result.
    Ran {
        /// How long the mutants took.
        took: Duration,
    },
    /// Every mutant has its result, and what comes after them is under way: `doing`, with `done`
    /// of its `total` done, or both 0 for a step that isn't counted.
    Checking {
        /// What's under way.
        doing: &'static str,
        /// How many of `total` are done.
        done: usize,
        /// How many there are in all: 0 for a step that isn't counted.
        total: usize,
    },
    /// The check is over: of the `missed` mutants, a test to suggest was found for `found`.
    Checked {
        /// How many mutants no test caught.
        missed: usize,
        /// How long the check took.
        took: Duration,
        /// How many of the missed mutants have a test to suggest.
        found: usize,
    },
}

/// Whether `result` is a catch by a test that a signal from outside the run ended: a hang-up,
/// Ctrl-C or a kill (SIGHUP, SIGINT, SIGTERM), which `timeout` and Ctrl-C send the run's tests
/// with the run. That's the run being stopped, not the mutant caught, so what's kept of a stopped
/// run leaves it out; the run's own result, if it gets one, judges it as ever.
pub fn stopped_from_outside(result: &MutantResult) -> bool {
    result
        .killed_with
        .as_deref()
        .is_some_and(ended_from_outside)
}

/// Whether a catch's `killed_with`, `crash: signal 15`, is a signal from outside the run's.
fn ended_from_outside(with: &str) -> bool {
    with.starts_with("crash:")
        && ["signal 1", "signal 2", "signal 15"].iter().any(|signal| {
            with.match_indices(signal)
                .any(|(at, _)| !with[at + signal.len()..].starts_with(|c: char| c.is_ascii_digit()))
        })
}

/// How progress is shown: `bar`, a live block redrawn in place on a terminal; `counter`, a plain
/// line at each phase and a heartbeat between, for logs, CI and agents; or `none`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    /// A live block redrawn in place on a terminal.
    Bar,
    /// A plain line at each phase, and a heartbeat between.
    Counter,
    /// No progress at all.
    None,
}

impl Shown {
    /// `auto` as `Some(None)`: the choice is left to [`resolve`].
    pub fn parse(value: &str) -> Option<Option<Shown>> {
        match value {
            "auto" => Some(None),
            "bar" => Some(Some(Shown::Bar)),
            "counter" => Some(Some(Shown::Counter)),
            "none" => Some(Some(Shown::None)),
            _ => None,
        }
    }
}

/// Set by a CI service; `CI` itself is read apart, as some set it to `false`.
const CI: &[&str] = &[
    "TF_BUILD",
    "GITHUB_ACTIONS",
    "GITLAB_CI",
    "BUILDKITE",
    "JENKINS_URL",
    "TEAMCITY_VERSION",
    "CIRCLECI",
];

/// Whether a CI service runs this: some pretend to be a terminal, and a redrawn line in a log is
/// noise.
pub fn in_ci() -> bool {
    std::env::var("CI").is_ok_and(|value| !matches!(value.as_str(), "" | "false" | "0"))
        || CI.iter().any(|name| std::env::var_os(name).is_some())
}

/// Whether a coding agent runs this: it reads the output as text, after the fact, and a harness
/// stops a process that's quiet for too long. Progress comes as lines for it
/// ([`crate::harness::agent_progress`]).
pub fn under_agent() -> bool {
    crate::harness::agent_progress(&crate::harness::process)
}

/// `--progress`, else `MUTASTIC_PROGRESS`, else a live block on a terminal that isn't `dumb`,
/// isn't CI's and isn't an agent's, and heartbeat lines anywhere else.
pub fn resolve(asked: Option<Shown>) -> Shown {
    asked
        .or_else(|| {
            std::env::var("MUTASTIC_PROGRESS")
                .ok()
                .and_then(|value| Shown::parse(&value))
                .flatten()
        })
        .unwrap_or_else(|| {
            let dumb = std::env::var("TERM").is_ok_and(|term| term == "dumb");
            if std::io::stderr().is_terminal() && !dumb && !in_ci() && !under_agent() {
                Shown::Bar
            } else {
                Shown::Counter
            }
        })
}

/// How long a log may go without a line: 30 seconds, or `MUTASTIC_HEARTBEAT` seconds.
pub fn heartbeat() -> Duration {
    std::env::var("MUTASTIC_HEARTBEAT")
        .ok()
        .and_then(|value| seconds(&value))
        .unwrap_or(tastic_output::progress::HEARTBEAT)
}

/// `value` as a number of seconds above 0, as `MUTASTIC_HEARTBEAT` takes it: `30`, `0.5`.
pub fn seconds(value: &str) -> Option<Duration> {
    tastic_output::progress::seconds(value)
}

impl Counts {
    fn add(&mut self, status: Status) {
        self.done += 1;
        match status {
            Status::Killed => self.caught += 1,
            Status::Survived => self.missed += 1,
            Status::NoCoverage => self.not_covered += 1,
            Status::Timeout => self.timed_out += 1,
            Status::Ignored | Status::RuntimeError | Status::NotReached => self.unscored += 1,
        }
    }
}

/// A test, or a mutant, a worker has started.
struct Running {
    doing: String,
    id: String,
    started: Instant,
    expected: Duration,
    /// Past this it's SLOW.
    slow: Duration,
    /// When it's timed out; zero for a test of the coverage pass.
    limit: Duration,
    tests: usize,
}

/// What the mutants running past their SLOW mark have left of their limits, the most of it: a
/// mutant that has run that long may well run until it's timed out.
fn stuck(workers: &[Option<Running>]) -> Option<Duration> {
    workers
        .iter()
        .flatten()
        .filter(|running| running.started.elapsed() > running.slow.max(SLOW_FLOOR))
        .map(|running| running.limit.saturating_sub(running.started.elapsed()))
        .max()
}

/// A test in the coverage pass is SLOW after a minute: there's nothing to measure it against yet.
const SLOW_TEST: Duration = Duration::from_secs(60);

/// What the mutants cost, done and all told: each its covering tests' own time, and a start-up
/// for each of its test runs. A run's start-up is measured from the mutants finished so far, as
/// what they took beyond their tests' own time, a run each: for an Xcode project it's seconds of
/// `xcodebuild` around tests of milliseconds, and an estimate by the tests' time alone said days
/// for a run of an hour.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    /// What the mutants' tests should take, all told, and those of the mutants finished.
    cost: Duration,
    cost_done: Duration,
    /// The test runs the mutants take, all told, and those of the mutants finished.
    runs: usize,
    runs_done: usize,
    /// What the finished mutants took beyond their tests' own time, all told, and the runs it's
    /// of. A timed-out mutant's isn't counted: its time is its limit, not its start-up.
    start_up: Duration,
    start_up_runs: usize,
}

impl Tally {
    /// A mutant expected to take `cost` in `runs` runs finished, `took` after it started.
    fn finished(&mut self, cost: Duration, runs: usize, took: Duration, status: Status) {
        self.cost_done += cost;
        self.runs_done += runs;
        if runs > 0 && status != Status::Timeout {
            self.start_up += took.saturating_sub(cost);
            self.start_up_runs += runs;
        }
    }

    /// One run's start-up, as measured so far.
    fn start_up(&self) -> Duration {
        match u32::try_from(self.start_up_runs) {
            Ok(runs) if runs > 0 => self.start_up / runs,
            _ => Duration::ZERO,
        }
    }

    /// The seconds of `runs` runs' start-up and `cost` of tests.
    fn seconds(&self, cost: Duration, runs: usize) -> f64 {
        cost.as_secs_f64() + self.start_up().as_secs_f64() * runs as f64
    }

    fn done(&self) -> f64 {
        self.seconds(self.cost_done, self.runs_done)
    }

    fn total(&self) -> f64 {
        self.seconds(self.cost, self.runs)
    }

    /// The share done, from 0 to 1.
    fn weighted(&self) -> f64 {
        let total = self.total();
        if total > 0.0 {
            (self.done() / total).min(1.0)
        } else {
            0.0
        }
    }

    /// The time left, after `elapsed`: `elapsed` scaled by the work still to do. None before any
    /// work is done.
    fn left(&self, elapsed: Duration) -> Option<Duration> {
        let done = self.done();
        (done > 0.0).then(|| elapsed.mul_f64((self.total() - done).max(0.0) / done))
    }
}

/// Nothing is SLOW before two seconds: a mutant whose tests take milliseconds would otherwise be
/// marked for being a little slower than that, and the mark would flash on every line.
const SLOW_FLOOR: Duration = Duration::from_secs(2);

struct State<S> {
    phase: Phase,
    since: Instant,
    counts: Counts,
    /// What each worker is running.
    workers: Vec<Option<Running>>,
    /// What the mutants should take, all told, and what those finished took.
    work: Tally,
    /// Lines of the live block on screen now.
    drawn: usize,
    /// When the last progress line was written, for the heartbeat.
    printed: Instant,
    frame: usize,
    stopped: bool,
    package: String,
    /// The build tool's words: the edition's, until the project is read and names its own.
    builder: Builder,
    /// Whether the score has fallen below the threshold: the tab stays red from then.
    red: bool,
    /// The live events on stdout, for `--format=jsonl`, once asked for.
    events: Option<Events<S>>,
    /// A share's events file, written as the run goes: what's finished is kept however the run
    /// ends, Ctrl-C, a kill or the machine running out of memory included.
    record: Option<Record<S>>,
    /// The phase the events last said started, and when.
    event_phase: Option<(&'static str, Instant)>,
    /// Whether `run-started` has gone out: `progress` events wait for it.
    started_sent: bool,
    /// When the last `progress` event went out.
    evented: Instant,
}

/// What `run-started` says besides the build's profile, for the live events: the edition's own
/// ([`Progressing::Started`]), the share, for `--shard`, and the lines asked for, for `--at`.
pub struct Events<S> {
    /// The edition's own fields of `run-started`.
    pub started: S,
    /// The share, for `--shard`: `None` for a whole run.
    pub share: Option<serde_json::Value>,
    /// The lines asked for, for `--at`, as typed.
    pub at: Vec<String>,
}

/// A share's events file as the run writes it: `run-started` once the build is done, then each
/// mutant's `mutant-finished` as it finishes, each line written whole as it comes. A run that
/// ends with its result writes the file again, whole; one stopped first leaves this, with no
/// `run-finished`, so `--from-shards` won't take it for a finished share.
struct Record<S> {
    file: std::fs::File,
    events: Events<S>,
}

impl<S> Record<S> {
    fn line(&mut self, event: &serde_json::Value) {
        // Each line whole in one write: a kill between two writes leaves no line cut short.
        let _ = self.file.write_all(format!("{event}\n").as_bytes());
    }
}

struct Inner<E: Progressing> {
    shown: Shown,
    style: Style,
    /// Whether each source file's line is printed as its last mutant finishes.
    files: bool,
    workers: usize,
    heartbeat: Duration,
    /// Whether `t` asks what's running: on a terminal that's also stdin.
    keys: bool,
    /// Whether the tab shows progress (OSC 9;4): on a terminal that draws it.
    tab: bool,
    /// The score below which the tab turns red; none when the threshold doesn't decide.
    threshold: Option<f64>,
    state: Mutex<State<E::Started>>,
    wake: Condvar,
    edition: PhantomData<fn() -> E>,
}

/// The run's progress on stderr, with a ticker thread that moves the clock on a terminal and
/// writes the heartbeat elsewhere, so nothing waits on the next event to say something.
pub struct Progress<E: Progressing> {
    inner: Arc<Inner<E>>,
    ticker: Mutex<Option<std::thread::JoinHandle<()>>>,
    keys: Mutex<Option<<E::Terminal as Terminal>::Keys>>,
    guard: Mutex<Option<<E::Terminal as Terminal>::Guard>>,
}

impl<E: Progressing> Progress<E> {
    /// Starts the run's progress: its first line, before anything slow, and the ticker. Below
    /// `threshold`, the tab's progress turns red.
    pub fn start(
        shown: Shown,
        style: Style,
        (files, workers): (bool, usize),
        threshold: Option<f64>,
    ) -> Progress<E> {
        let now = Instant::now();
        let guard = (shown == Shown::Bar).then(E::Terminal::guard);
        let keys = (shown == Shown::Bar).then(E::Terminal::keys);
        let tab = shown == Shown::Bar && E::Terminal::tab_progress(|name| std::env::var(name).ok());
        let inner = Arc::new(Inner {
            shown,
            style,
            files,
            workers,
            heartbeat: heartbeat(),
            keys: keys.as_ref().is_some_and(E::Terminal::listening),
            tab,
            threshold,
            state: Mutex::new(State {
                phase: Phase::Reading,
                since: now,
                counts: Counts::default(),
                workers: (0..workers).map(|_| None).collect(),
                work: Tally::default(),
                drawn: 0,
                printed: now,
                frame: 0,
                stopped: false,
                package: String::new(),
                builder: E::BUILDER,
                red: false,
                events: None,
                record: None,
                event_phase: None,
                started_sent: false,
                evented: now,
            }),
            wake: Condvar::new(),
            edition: PhantomData,
        });
        let progress = Progress {
            inner: Arc::clone(&inner),
            ticker: Mutex::new(None),
            keys: Mutex::new(keys),
            guard: Mutex::new(guard),
        };
        let ticking = Arc::clone(&inner);
        if let Ok(mut ticker) = progress.ticker.lock() {
            *ticker = Some(std::thread::spawn(move || ticking.tick()));
        }
        if shown == Shown::None {
            return progress;
        }
        E::Terminal::listen_for_signals();
        progress.line(&format!(
            "mutastic {} · reading {}…",
            E::VERSION,
            E::BUILDER.project
        ));
        progress
    }

    /// Writes the run's phases and progress as events on stdout as they happen, for
    /// `--format=jsonl`: `run-started` as soon as the build is done, and before it, phases only.
    pub fn stream(&self, events: Events<E::Started>) {
        if let Some(mut state) = self.inner.lock() {
            let started = state.since;
            state.events = Some(events);
            self.inner.phase_event(&mut state, Some("reading"));
            if let Some((_, at)) = state.event_phase.as_mut() {
                *at = started;
            }
        }
    }

    /// Keeps the run's `run-started` and each `mutant-finished` in `file` as they happen, for a
    /// share (see `Record`). Nothing is kept when the file can't be made.
    pub fn keep_live(&self, file: &std::path::Path, events: Events<E::Started>) {
        let made = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::File::create(file));
        if let (Ok(file), Some(mut state)) = (made, self.inner.lock()) {
            state.record = Some(Record { file, events });
        }
    }

    /// Whether `run-started` went out live, so the result doesn't say it again.
    pub fn streamed(&self) -> bool {
        self.inner.lock().is_some_and(|state| state.started_sent)
    }

    /// The package whose files the file lines name, once it's read.
    pub fn package(&self, package: &str) {
        if let Some(mut state) = self.inner.lock() {
            state.package = package.to_string();
        }
    }

    /// A permanent line, above the live block.
    fn line(&self, text: &str) {
        if let Some(mut state) = self.inner.lock() {
            self.inner.write(&mut state, text);
        }
    }

    /// Takes the run's next step, to show it and send its events.
    pub fn step(&self, step: Step<E>) {
        let Some(mut state) = self.inner.lock() else {
            return;
        };
        self.inner.take(&mut state, step);
    }

    /// Stops the ticker, clears the live block before the result, and gives the terminal its
    /// input back.
    pub fn finished(&self) {
        if let Some(mut state) = self.inner.lock() {
            state.stopped = true;
            let tab = if self.inner.tab {
                E::Terminal::TAB_CLEARED
            } else {
                ""
            };
            self.inner
                .send(&format!("{}{tab}", self.inner.clear(&mut state)));
            E::Terminal::tab_shown(false);
            self.inner.wake.notify_all();
        }
        let ticker = self.ticker.lock().ok().and_then(|mut ticker| ticker.take());
        if let Some(ticker) = ticker {
            let _ = ticker.join();
        }
        if let Ok(mut keys) = self.keys.lock() {
            keys.take();
        }
        if let Ok(mut guard) = self.guard.lock() {
            guard.take();
        }
    }
}

impl<E: Progressing> Drop for Progress<E> {
    /// A run that stops with an error leaves no live block behind its message.
    fn drop(&mut self) {
        self.finished();
    }
}

impl<E: Progressing> Inner<E> {
    fn lock(&self) -> Option<MutexGuard<'_, State<E::Started>>> {
        self.state.lock().ok()
    }

    fn enter(&self, state: &mut State<E::Started>, phase: Phase) {
        state.phase = phase;
        state.since = Instant::now();
        state.workers.iter_mut().for_each(|worker| *worker = None);
    }

    fn take(&self, state: &mut State<E::Started>, step: Step<E>) {
        match step {
            Step::Building { mutants, builder } => {
                state.builder = builder.clone();
                self.phase_event(state, Some("building"));
                self.enter(
                    state,
                    Phase::Building {
                        step: builder.steps.first().copied().unwrap_or_default().into(),
                        round: 1,
                        units: 0,
                        last: String::new(),
                    },
                );
                let line = format!(
                    "{}{} in one build · {}",
                    frames::word("building"),
                    count(mutants, "mutant"),
                    // No more workers than mutants run, as the run starts.
                    count(self.workers.min(mutants.max(1)), "worker")
                );
                self.write(state, &line);
            }
            Step::Compiling(Building {
                step,
                round,
                units,
                last,
            }) => {
                state.phase = Phase::Building {
                    step: step.to_string(),
                    round,
                    units,
                    last: last.to_string(),
                };
            }
            Step::Built {
                mutants,
                took,
                rounds,
                withdrawn,
                profile,
                properties,
            } => {
                // `run-started` first, then the build's `phase-finished`, as the Java edition
                // writes them: the run is named before its first phase ends.
                if let Some(events) = &state.events {
                    let started = report::run_started::<E>(
                        &state.package,
                        E::started(profile, &events.started),
                        events.share.clone(),
                        &events.at,
                        properties.clone(),
                    );
                    self.event(&started);
                    state.started_sent = true;
                }
                if let Some(record) = &mut state.record {
                    let started = report::run_started::<E>(
                        &state.package,
                        E::started(profile, &record.events.started),
                        record.events.share.clone(),
                        &record.events.at,
                        properties.clone(),
                    );
                    record.line(&started);
                }
                self.phase_event(state, Some("coverage"));
                self.enter(
                    state,
                    Phase::Coverage {
                        done: 0,
                        total: 0,
                        order: None,
                    },
                );
                let line = frames::built_line(&state.builder, mutants, took, rounds, withdrawn);
                self.write(state, &line);
            }
            Step::TestStarted { worker, name } => {
                if let Some(slot) = state.workers.get_mut(worker) {
                    *slot = Some(Running {
                        doing: name.to_string(),
                        id: String::new(),
                        started: Instant::now(),
                        expected: Duration::ZERO,
                        slow: SLOW_TEST,
                        limit: Duration::ZERO,
                        tests: 1,
                    });
                }
            }
            Step::Tested { done, total } => {
                state.phase = Phase::Coverage {
                    done,
                    total,
                    order: None,
                };
            }
            Step::Ordering { done, total } => {
                if let Phase::Coverage { order, .. } = &mut state.phase {
                    *order = Some((done, total));
                }
                state.workers.iter_mut().for_each(|worker| *worker = None);
            }
            Step::Covered {
                tests,
                toolchain,
                took,
                mutants,
                flaky,
                cost,
                runs,
                notes,
                ..
            } => {
                state.counts.total = mutants;
                state.work.cost = cost;
                state.work.runs = runs;
                self.phase_event(state, Some("mutants"));
                self.enter(state, Phase::Mutants);
                let line = format!(
                    "{}{} on {} {toolchain} in {}{} · {}",
                    frames::word("coverage"),
                    count(tests, "test"),
                    E::COMPILER,
                    crate::amounts::duration(took),
                    if flaky == 0 {
                        String::new()
                    } else {
                        format!(" ({flaky} flaky, left out)")
                    },
                    count(mutants, "mutant")
                );
                self.write(state, &line);
                for note in notes {
                    self.write(state, &format!("{}{note}", frames::word("note")));
                }
            }
            Step::NothingToRun => {
                self.phase_event(state, None);
                self.enter(state, Phase::Idle);
            }
            Step::FromShares { summary, mutants } => {
                state.counts.total = mutants;
                self.enter(state, Phase::Idle);
                self.write(state, summary);
            }
            Step::MutantStarted {
                worker,
                found,
                mutant,
                expected,
                slow,
                limit,
                tests,
            } => {
                let doing = report::running(found, &found.mutants[mutant], self.style);
                if let Some(slot) = state.workers.get_mut(worker) {
                    *slot = Some(Running {
                        doing,
                        id: found.mutants[mutant].id.clone(),
                        started: Instant::now(),
                        expected,
                        slow,
                        limit,
                        tests,
                    });
                }
            }
            Step::MutantFinished {
                result,
                found,
                project,
                worker,
                cost,
                runs,
            } => {
                // Live, as the mutant finishes: before the phase it ran in ends (decision 7).
                if state.events.is_some() {
                    self.event(&report::mutant_finished(found, project, result));
                }
                // Not once Ctrl-C or a kill has reached the run, nor a catch the same signal made:
                // a stopped run's record holds only what finished before it was stopped.
                if let Some(record) = &mut state.record {
                    if !E::Terminal::stopping() && !stopped_from_outside(result) {
                        record.line(&report::mutant_finished(found, project, result));
                    }
                }
                state.counts.add(result.status);
                state.work.finished(cost, runs, result.took, result.status);
                if let Some(slot) = state.workers.get_mut(worker) {
                    *slot = None;
                }
            }
            Step::FileFinished {
                found,
                results,
                took,
            } if self.files => {
                let line =
                    report::file_finished(&state.package, found, (results, took), self.style);
                self.write(state, line.trim_end_matches('\n'));
            }
            Step::FileFinished { .. } => {}
            Step::Ran { took } => {
                self.phase_event(state, None);
                self.enter(state, Phase::Idle);
                let line = frames::ran_line(&state.counts, took, self.style);
                self.write(state, &line);
            }
            Step::Checking { doing, done, total } => {
                if !matches!(state.phase, Phase::Checking { .. }) {
                    state.since = Instant::now();
                    self.phase_event(state, Some("checking"));
                }
                state.phase = Phase::Checking { doing, done, total };
            }
            Step::Checked {
                missed,
                took,
                found,
            } => {
                self.phase_event(state, None);
                self.enter(state, Phase::Idle);
                // As the Java edition says it: only when there's a miss to say it about.
                if missed > 0 {
                    self.write(state, &frames::checked_line(missed, took, found));
                }
            }
        }
    }

    /// One event on stdout, a line of its own.
    fn event(&self, event: &serde_json::Value) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{event}");
        let _ = stdout.flush();
    }

    /// The phase the events said started has finished; `next`, when given, has started.
    fn phase_event(&self, state: &mut State<E::Started>, next: Option<&'static str>) {
        if state.events.is_none() {
            return;
        }
        if let Some((phase, at)) = state.event_phase.take() {
            self.event(&tastic_output::envelope::event(
                report::SCHEMA,
                E::NAME,
                "phase-finished",
                serde_json::json!({
                    "phase": phase,
                    "durationMs": u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX),
                }),
            ));
        }
        if let Some(phase) = next {
            self.event(&tastic_output::envelope::event(
                report::SCHEMA,
                E::NAME,
                "phase-started",
                serde_json::json!({
                    "phase": phase,
                }),
            ));
            state.event_phase = Some((phase, Instant::now()));
            state.evented = Instant::now();
        }
    }

    /// How far the phase under way is, as an event: what it knows, nothing it doesn't.
    fn progress_event(state: &State<E::Started>) -> Option<serde_json::Value> {
        let (phase, at) = state.event_phase?;
        let millis = |took: Duration| u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        let mut event = tastic_output::envelope::event(
            report::SCHEMA,
            E::NAME,
            "progress",
            serde_json::json!({
                "phase": phase,
                "elapsedMs": millis(at.elapsed()),
            }),
        );
        match &state.phase {
            Phase::Building { round, units, .. } => {
                event["round"] = (*round).into();
                event["crates"] = (*units).into();
            }
            Phase::Coverage { done, total, .. } | Phase::Checking { done, total, .. }
                if *total > 0 =>
            {
                event["done"] = (*done).into();
                event["total"] = (*total).into();
            }
            Phase::Mutants => {
                let counts = &state.counts;
                let (weighted, left) = Self::estimate(state);
                event["done"] = counts.done.into();
                event["total"] = counts.total.into();
                if let Some(weighted) = weighted {
                    event["weighted"] = ((weighted * 1000.0).round() / 1000.0).into();
                }
                if let Some(left) = left {
                    event["leftMs"] = millis(left).into();
                }
                event["caught"] = counts.caught.into();
                event["missed"] = counts.missed.into();
                event["notCovered"] = counts.not_covered.into();
                event["timedOut"] = counts.timed_out.into();
                event["running"] = state.workers.iter().flatten().count().into();
            }
            _ => {}
        }
        Some(event)
    }

    /// Each worker's line for a frame.
    fn workers(state: &State<E::Started>) -> Vec<Option<Worker>> {
        state
            .workers
            .iter()
            .map(|running| {
                running.as_ref().map(|running| {
                    let elapsed = running.started.elapsed();
                    Worker {
                        doing: running.doing.clone(),
                        elapsed,
                        slow: elapsed > running.slow.max(SLOW_FLOOR),
                    }
                })
            })
            .collect()
    }

    /// How far the mutants are by cost, and what's left: once three have finished and ten seconds
    /// have passed, the time so far, scaled by the cost still to run ([`Tally`]); and never less
    /// than what a mutant running past its SLOW mark has left of its limit, as it may well run to
    /// it.
    fn estimate(state: &State<E::Started>) -> (Option<f64>, Option<Duration>) {
        if state.phase != Phase::Mutants || (state.work.cost.is_zero() && state.work.runs == 0) {
            return (None, None);
        }
        let work = &state.work;
        let elapsed = state.since.elapsed();
        let ran = state.counts.caught + state.counts.missed + state.counts.timed_out;
        let scaled = (ran >= 3 && elapsed >= Duration::from_secs(10))
            .then(|| work.left(elapsed))
            .flatten();
        (Some(work.weighted()), scaled.max(stuck(&state.workers)))
    }

    /// Clears the live block, writes `text` as permanent lines, and draws the block again, in one
    /// write, so the terminal never shows the block half gone.
    fn write(&self, state: &mut State<E::Started>, text: &str) {
        if self.shown == Shown::None {
            return;
        }
        let out = format!("{}{text}\n{}", self.clear(state), self.draw(state));
        self.send(&out);
        state.printed = Instant::now();
    }

    /// One write to stderr. On a terminal the frame is wrapped in synchronized output (mode 2026),
    /// so a terminal that knows it paints the frame at once; one that doesn't ignores it.
    fn send(&self, out: &str) {
        if out.is_empty() {
            return;
        }
        let out = if self.shown == Shown::Bar {
            format!("\x1b[?2026h{out}\x1b[?2026l")
        } else {
            out.to_string()
        };
        let mut stderr = std::io::stderr().lock();
        let _ = stderr.write_all(out.as_bytes());
        let _ = stderr.flush();
    }

    /// The tab's progress for now (OSC 9;4): busy while building, covering and checking; the
    /// mutants' weighted percent, red once the score has fallen below the threshold.
    fn tab(&self, state: &mut State<E::Started>, weighted: Option<f64>) -> String {
        if !self.tab || state.stopped {
            return String::new();
        }
        E::Terminal::tab_shown(true);
        if state.phase != Phase::Mutants {
            return "\x1b]9;4;3;0\x1b\\".to_string();
        }
        let counts = &state.counts;
        let scored = counts.done - counts.unscored;
        if let (Some(threshold), true) = (self.threshold, scored >= 20) {
            let score = 100.0 * (counts.caught + counts.timed_out) as f64 / scored as f64;
            state.red |= score < threshold;
        }
        let percent = (weighted.unwrap_or(0.0) * 100.0).floor() as u32;
        format!("\x1b]9;4;{};{percent}\x1b\\", if state.red { 2 } else { 1 })
    }

    /// What clears the live block: the line it ends on, then each line above.
    fn clear(&self, state: &mut State<E::Started>) -> String {
        if state.drawn == 0 {
            return String::new();
        }
        let up = "\x1b[1A\x1b[2K".repeat(state.drawn - 1);
        state.drawn = 0;
        format!("\r\x1b[2K{up}")
    }

    /// The live block, on a terminal, fitted to its width. Wrapping is off while it's drawn, so a
    /// line the terminal narrowed under is cut there rather than wrapped onto a line the next
    /// redraw wouldn't clear.
    fn draw(&self, state: &mut State<E::Started>) -> String {
        if self.shown != Shown::Bar || state.stopped {
            return String::new();
        }
        let workers = Self::workers(state);
        let (weighted, left) = Self::estimate(state);
        let view = View {
            phase: &state.phase,
            counts: &state.counts,
            elapsed: state.since.elapsed(),
            weighted,
            left,
            workers: &workers,
            keys: self.keys,
            builder: &state.builder,
        };
        let columns = E::Terminal::width().unwrap_or(100);
        let lines = frames::live(&view, columns, state.frame, self.style);
        state.drawn = lines.len();
        let tab = self.tab(state, weighted);
        if lines.is_empty() {
            return tab;
        }
        format!("{tab}\x1b[?7l{}\x1b[?7h", lines.join("\n"))
    }

    /// What's running, above the live block, when someone asks.
    fn dump(&self, state: &mut State<E::Started>) {
        let workers = Self::workers(state);
        let held: Vec<Option<frames::Held>> = state
            .workers
            .iter()
            .zip(&workers)
            .map(|(running, worker)| {
                let (running, worker) = (running.as_ref()?, worker.as_ref()?);
                Some(frames::Held {
                    id: &running.id,
                    doing: &running.doing,
                    elapsed: worker.elapsed,
                    expected: running.expected,
                    slow: worker.slow,
                    tests: running.tests,
                })
            })
            .collect();
        let view = View {
            phase: &state.phase,
            counts: &state.counts,
            elapsed: state.since.elapsed(),
            weighted: None,
            left: None,
            workers: &workers,
            keys: self.keys,
            builder: &state.builder,
        };
        let lines = frames::dump(&view, &held, self.style);
        drop(held);
        if !lines.is_empty() {
            self.write(state, &lines.join("\n"));
        }
    }

    /// Every 100 ms on a terminal, the block again with its clock moved; elsewhere, a heartbeat
    /// whenever the log has been quiet for [`heartbeat`]. Either way, what's running when asked.
    fn tick(&self) {
        let every = match self.shown {
            Shown::Bar => Duration::from_millis(100),
            _ => (self.heartbeat / 4).min(Duration::from_millis(250)),
        };
        let Some(mut state) = self.lock() else {
            return;
        };
        loop {
            state = match self.wake.wait_timeout(state, every) {
                Ok((state, _)) => state,
                Err(_) => return,
            };
            if state.stopped {
                return;
            }
            if state.started_sent && state.evented.elapsed() >= self.heartbeat {
                if let Some(event) = Self::progress_event(&state) {
                    self.event(&event);
                }
                state.evented = Instant::now();
            }
            if self.shown == Shown::None {
                continue;
            }
            if E::Terminal::asked() {
                self.dump(&mut state);
            }
            if self.shown == Shown::Bar {
                state.frame += 1;
                let out = format!("{}{}", self.clear(&mut state), self.draw(&mut state));
                self.send(&out);
            } else if state.printed.elapsed() >= self.heartbeat {
                let workers = Self::workers(&state);
                let (weighted, left) = Self::estimate(&state);
                let view = View {
                    phase: &state.phase,
                    counts: &state.counts,
                    elapsed: state.since.elapsed(),
                    weighted,
                    left,
                    workers: &workers,
                    keys: false,
                    builder: &state.builder,
                };
                if let Some(line) = frames::heartbeat_line(&view) {
                    stderr_line!("{line}");
                }
                state.printed = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::borrow::Cow;

    use crate::report::Plain;

    /// No terminal: nothing held, no keys, no signals.
    pub(crate) struct NoTerminal;

    impl Terminal for NoTerminal {
        type Guard = ();
        type Keys = ();
        const TAB_CLEARED: &'static str = "";

        fn guard() {}
        fn keys() {}
        fn listening((): &()) -> bool {
            false
        }
        fn tab_progress(_: impl Fn(&str) -> Option<String>) -> bool {
            false
        }
        fn tab_shown(_: bool) {}
        fn listen_for_signals() {}
        fn stopping() -> bool {
            false
        }
        fn asked() -> bool {
            false
        }
        fn width() -> Option<usize> {
            None
        }
    }

    impl Progressing for Plain {
        const BUILDER: Builder = Builder {
            project: Cow::Borrowed("the project"),
            command: Cow::Borrowed("make"),
            unit: Cow::Borrowed("unit"),
            steps: &["build"],
        };
        const COMPILER: &'static str = "cc";
        type Started = ();
        type Terminal = NoTerminal;

        fn started(_: &Value, (): &()) -> Map<String, Value> {
            Map::new()
        }
    }

    /// Once the coverage pass's tests have all run, the check for tests that depend on their order
    /// takes the coverage phase on: the binaries it's run, in the line, a heartbeat and what's
    /// running, with the pass's last workers no longer shown as at work; its progress events still
    /// count the tests.
    #[test]
    fn the_order_check_says_what_it_runs() {
        let progress = Progress::<Plain>::start(Shown::None, Style::default(), (false, 2), None);
        progress.step(Step::Built {
            mutants: 5,
            took: Duration::from_secs(1),
            rounds: &["build"],
            withdrawn: 0,
            profile: &Value::Null,
            properties: None,
        });
        {
            let mut state = progress.inner.lock().unwrap();
            assert_eq!(
                state.phase,
                Phase::Coverage {
                    done: 0,
                    total: 0,
                    order: None,
                }
            );
            // Before the tests are listed, an event has nothing to count.
            state.event_phase = Some(("coverage", Instant::now()));
            let listing = Inner::<Plain>::progress_event(&state).unwrap();
            assert!(listing.get("done").is_none(), "{listing}");
        }
        progress.step(Step::TestStarted {
            worker: 0,
            name: "a::slow_test",
        });
        progress.step(Step::Tested {
            done: 302,
            total: 302,
        });
        progress.step(Step::Ordering { done: 1, total: 3 });
        let mut state = progress.inner.lock().unwrap();
        assert_eq!(
            state.phase,
            Phase::Coverage {
                done: 302,
                total: 302,
                order: Some((1, 3)),
            }
        );
        assert!(state.workers.iter().all(Option::is_none));
        state.event_phase = Some(("coverage", Instant::now()));
        let event = Inner::<Plain>::progress_event(&state).unwrap();
        assert_eq!(
            (&event["done"], &event["total"]),
            (&302.into(), &302.into())
        );
        let counts = Counts::default();
        let workers = [Some(frames::Worker {
            doing: "a::slow_test".to_owned(),
            elapsed: Duration::from_secs(70),
            slow: true,
        })];
        let view = View {
            phase: &state.phase,
            counts: &counts,
            elapsed: Duration::from_secs(95),
            weighted: None,
            left: None,
            workers: &workers,
            keys: false,
            builder: &Plain::BUILDER,
        };
        let style = Style::default();
        assert_eq!(
            frames::live(&view, 160, 0, style),
            ["⠋ coverage  302 tests · running each test binary's tests in order, 1/3 · 1m35s"]
        );
        assert_eq!(
            frames::heartbeat_line(&view).unwrap(),
            "coverage  [302/302 tests] · running each test binary's tests in order, 1/3 · 1m35s"
        );
        assert_eq!(
            frames::dump(&view, &[], style),
            ["running   running each test binary's tests in order at 1m35s, 1/3"]
        );
        // While the pass's tests run, their workers are shown; once the check runs, they're not.
        let testing = Phase::Coverage {
            done: 301,
            total: 302,
            order: None,
        };
        let shown = frames::live(
            &View {
                phase: &testing,
                ..view
            },
            160,
            0,
            style,
        );
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert!(shown[1].ends_with("a::slow_test"), "{shown:?}");
        // With no workers, no block under the line, not even the key's hint.
        let alone = frames::live(
            &View {
                phase: &testing,
                workers: &[],
                keys: true,
                ..view
            },
            160,
            0,
            style,
        );
        assert_eq!(alone.len(), 1, "{alone:?}");
        drop(state);
        progress.finished();
    }

    /// Before the coverage pass, there's no phase for the check to join: it changes nothing.
    #[test]
    fn the_order_check_outside_the_coverage_pass_changes_nothing() {
        let progress = Progress::<Plain>::start(Shown::None, Style::default(), (false, 1), None);
        progress.step(Step::Ordering { done: 0, total: 2 });
        assert_eq!(progress.inner.lock().unwrap().phase, Phase::Reading);
        progress.finished();
    }

    /// The time left counts what a mutant running past its SLOW mark has left of its limit: one
    /// that loops until it's timed out holds its worker that long.
    #[test]
    fn the_time_left_counts_a_slow_mutants_limit() {
        let running = |ran: u64, slow: u64, limit: u64| {
            Some(Running {
                doing: String::new(),
                id: String::new(),
                started: Instant::now() - Duration::from_secs(ran),
                expected: Duration::ZERO,
                slow: Duration::from_secs(slow),
                limit: Duration::from_secs(limit),
                tests: 1,
            })
        };
        let left = |workers: &[Option<Running>]| stuck(workers).map(|left| left.as_secs());
        // 30s into a limit of 600s, past its mark of 5s: about 570s to go.
        assert!(left(&[running(30, 5, 600), None]).is_some_and(|secs| (568..=570).contains(&secs)));
        // The most of them.
        assert!(left(&[running(30, 5, 100), running(40, 5, 600)]).is_some_and(|secs| secs > 500));
        // Not yet past its mark, or past its limit: nothing to add.
        assert_eq!(left(&[running(3, 5, 600)]), None);
        assert_eq!(left(&[running(30, 5, 20)]), Some(0));
        assert_eq!(left(&[None]), None);
    }

    /// An Xcode project's mutant runs are seconds of `xcodebuild` around tests of milliseconds.
    /// As in the soak that found it: 1,285 runs on two workers, their tests 1,340 s all told but
    /// the first 41 mutants' only 5 ms each, each run 3 s. 61.5 s in, what's left is 1,244 runs of
    /// 3 s and the rest of the tests' time, on two workers, about 2,535 s; by the tests' time
    /// alone it was about 6,700 minutes. Once all are done, nothing is left.
    #[test]
    fn the_time_left_counts_each_runs_start_up() {
        let mut tally = Tally {
            cost: Duration::from_secs(1_340),
            runs: 1_285,
            ..Tally::default()
        };
        let quick = Duration::from_millis(5);
        for _ in 0..41 {
            tally.finished(quick, 1, Duration::from_secs(3), Status::Killed);
        }
        let elapsed = Duration::from_secs_f64(61.5);
        let left = tally.left(elapsed).map_or(0, |left| left.as_secs());
        assert!((2_450..=2_650).contains(&left), "{left}s left");
        let tests_alone = Tally {
            start_up: Duration::ZERO,
            start_up_runs: 0,
            ..tally
        };
        let wild = tests_alone.left(elapsed).map_or(0, |left| left.as_secs());
        assert!(wild > 6_000 * 60, "{wild}s left by the tests' time alone");
        for _ in 41..1_284 {
            tally.finished(
                Duration::from_secs(1),
                1,
                Duration::from_secs(4),
                Status::Survived,
            );
        }
        let last = tally.cost - tally.cost_done;
        tally.finished(last, 1, last + Duration::from_secs(3), Status::Killed);
        assert_eq!(tally.left(elapsed), Some(Duration::ZERO));
        assert!((tally.weighted() - 1.0).abs() < 1e-9);
    }

    /// A timed-out mutant's time is its limit, not its runs' start-up: it isn't measured. A
    /// mutant that runs no test costs nothing, and the estimate waits for work done.
    #[test]
    fn a_timeout_is_no_measure_of_start_up() {
        let mut tally = Tally {
            cost: Duration::from_secs(100),
            runs: 100,
            ..Tally::default()
        };
        assert_eq!(tally.left(Duration::from_secs(10)), None);
        tally.finished(Duration::ZERO, 0, Duration::ZERO, Status::NoCoverage);
        assert_eq!(tally.left(Duration::from_secs(10)), None);
        tally.finished(
            Duration::from_secs(1),
            1,
            Duration::from_secs(2),
            Status::Killed,
        );
        tally.finished(
            Duration::from_secs(1),
            1,
            Duration::from_secs(60),
            Status::Timeout,
        );
        assert_eq!(tally.start_up(), Duration::from_secs(1));
        // Two of 100 runs done, each 1 s of start-up and 1 s of tests: 49 times what's done.
        assert_eq!(
            tally.left(Duration::from_secs(10)),
            Some(Duration::from_secs(490))
        );
    }

    /// A test a hang-up, Ctrl-C or a kill ended stopped with the run; any other crash, and a signal
    /// whose number only starts the same, is the mutant's.
    #[test]
    fn a_test_stopped_from_outside_is_told_from_a_crash() {
        for stopped in ["crash: signal 15", "crash: signal 2", "crash: signal 1"] {
            assert!(ended_from_outside(stopped), "{stopped}");
        }
        for crash in [
            "crash: SIGSEGV",
            "crash: signal 16",
            "crash: signal 13",
            "exit: 15",
            "panic",
        ] {
            assert!(!ended_from_outside(crash), "{crash}");
        }
    }

    #[test]
    fn auto_follows_what_was_asked() {
        assert_eq!(resolve(Some(Shown::None)), Shown::None);
        assert_eq!(resolve(Some(Shown::Bar)), Shown::Bar);
        assert_eq!(Shown::parse("auto"), Some(None));
        assert_eq!(Shown::parse("sometimes"), None);
    }
}
