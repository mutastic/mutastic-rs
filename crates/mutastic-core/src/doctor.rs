//! `mutastic doctor [DIR]` (decision 87): what's wrong with how a project uses mutastic, and what
//! its last run says of its tests, each with the command that fixes it. It reads files: it builds
//! nothing, runs no test, writes nothing and uses no network, so it's quick, and safe to run
//! anywhere.
//!
//! What a run knows comes from the last full run's record and its `mutation.json`. Where there's
//! none, the checks that need one wait, and say so, rather than guess. [`text`] says what's found.

pub mod text;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;
use tastic_output::untrusted;

use crate::amounts::{duration, hours};
use crate::config::{self, Configuration};
use crate::failure::Failure;
use crate::record::RunRecord;
use crate::report::files::from_here;
use crate::run_times::{self, RunTimes};
use crate::status::Status;
use crate::{baseline, ignores, init};

/// The threshold of a run whose `mutation.json` isn't there to say.
const THRESHOLD: f64 = 80.0;

/// The least a slow test takes.
const SLOW_TEST: Duration = Duration::from_secs(1);

/// The least a suite takes for its slow tests to matter.
const SLOW_SUITE: Duration = Duration::from_secs(10);

/// The shortest run too long for every pull request.
pub const LONG_RUN: Duration = Duration::from_secs(10 * 60);

/// The shortest run too long for every night.
const WEEKLY_RUN: Duration = Duration::from_secs(60 * 60);

/// The most functions named to start with on code no test reaches.
const FIRST_TO_TEST: usize = 3;

/// What doctor looks for, in the order it's said. An id is named in `mutastic.yaml`, scripts and
/// the docs, so it never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    /// A `mutastic.yaml` a run refuses.
    ConfigUnreadable,
    /// An ignores or proposals file a run refuses.
    RecordsUnreadable,
    /// No full run on record.
    NoRun,
    /// Mutants tests reach and don't catch.
    WeakTests,
    /// Mutants no test reaches.
    UntestedCode,
    /// A few tests that take most of the tests' time.
    SlowTests,
    /// A full run too long for every change.
    LongRun,
    /// Misses in the baseline that the last run caught.
    BaselineCaught,
    /// Proposed ignores, which wait for a person.
    ProposalsWaiting,
    /// An older mutastic's notes for a coding agent.
    AgentNotesOld,
    /// Notes in AGENTS.md beside a CLAUDE.md that doesn't read it.
    AgentNotesUnread,
}

impl Check {
    /// Every check, in order.
    pub const ALL: &'static [Check] = &[
        Check::ConfigUnreadable,
        Check::RecordsUnreadable,
        Check::NoRun,
        Check::WeakTests,
        Check::UntestedCode,
        Check::SlowTests,
        Check::LongRun,
        Check::BaselineCaught,
        Check::ProposalsWaiting,
        Check::AgentNotesOld,
        Check::AgentNotesUnread,
    ];

    /// The checks that go by the last run.
    const OF_A_RUN: &'static [Check] = &[
        Check::WeakTests,
        Check::UntestedCode,
        Check::SlowTests,
        Check::LongRun,
        Check::BaselineCaught,
    ];

    /// The checks that go by its times, which a mutastic before 1.7.0 didn't keep.
    const OF_ITS_TIMES: &'static [Check] = &[Check::SlowTests, Check::LongRun];

    /// As it's named: `weak-tests`.
    pub fn id(self) -> &'static str {
        match self {
            Check::ConfigUnreadable => "config-unreadable",
            Check::RecordsUnreadable => "records-unreadable",
            Check::NoRun => "no-run",
            Check::WeakTests => "weak-tests",
            Check::UntestedCode => "untested-code",
            Check::SlowTests => "slow-tests",
            Check::LongRun => "long-run",
            Check::BaselineCaught => "baseline-caught",
            Check::ProposalsWaiting => "proposals-waiting",
            Check::AgentNotesOld => "agent-notes-old",
            Check::AgentNotesUnread => "agent-notes-unread",
        }
    }

    /// Whether it finds what stops mutastic doing what the project asks: that alone fails the
    /// command, and can't be skipped.
    pub fn broken(self) -> bool {
        matches!(self, Check::ConfigUnreadable | Check::RecordsUnreadable)
    }

    /// The ids of the checks a project can skip.
    pub fn skippable() -> impl Iterator<Item = &'static str> {
        let improving = Check::ALL.iter().filter(|check| !check.broken());
        improving.map(|check| check.id())
    }
}

/// A check `mutastic.yaml` skips, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The check's id: `untested-code`.
    pub check: String,
    /// Why, in the project's words.
    pub reason: String,
}

/// Where a finding is: a file as typed from here, and its line where one is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The file, as typed from here.
    pub file: String,
    /// Its line, where one is known.
    pub line: Option<usize>,
}

impl std::fmt::Display for Place {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(out, "{}:{line}", self.file),
            None => out.write_str(&self.file),
        }
    }
}

/// What fixes a finding.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fix {
    /// A command to run, whole; empty for an edit, which `why` says.
    pub command: String,
    /// What it does, or the edit to make.
    pub why: String,
    /// Whether it's a person's to decide, not an agent's.
    pub person: bool,
}

impl Fix {
    fn run(command: String) -> Fix {
        Fix {
            command,
            ..Fix::default()
        }
    }
}

/// A source file's mutants in the last run, counted as the score counts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Its path, as the report has it.
    pub path: String,
    /// Those a test caught, a timeout among them.
    pub caught: usize,
    /// Those its tests ran and didn't catch.
    pub missed: usize,
    /// Those no test reaches.
    pub not_covered: usize,
}

/// The tests `slow-tests` is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slow {
    /// Each, with how long it takes with no mutant in, the slowest first.
    pub tests: Vec<(String, Duration)>,
    /// What every test takes between them.
    pub all: Duration,
}

/// One finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The check that found it.
    pub check: Check,
    /// What's found, in a line.
    pub says: String,
    /// Where it is, when it's in a file.
    pub place: Option<Place>,
    /// More, a line each.
    pub detail: Vec<String>,
    /// The source files it's about, the worst first.
    pub files: Vec<SourceFile>,
    /// The tests it's about.
    pub slow: Option<Slow>,
    /// What fixes it.
    pub fix: Option<Fix>,
    /// A file to read about it, as typed from here, or a page of the docs.
    pub open: Option<String>,
}

impl Found {
    fn of(check: Check, says: impl Into<String>) -> Found {
        Found {
            check,
            says: says.into(),
            place: None,
            detail: Vec::new(),
            files: Vec::new(),
            slow: None,
            fix: None,
            open: None,
        }
    }

    fn at(mut self, file: &Path, line: Option<usize>) -> Found {
        let file = from_here(file);
        self.place = Some(Place { file, line });
        self
    }

    fn fixed_by(mut self, fix: Fix) -> Found {
        self.fix = Some(fix);
        self
    }

    /// How many of `file`'s mutants it's about: those missed, or those no test reaches.
    fn about(&self, file: &SourceFile) -> usize {
        match self.check {
            Check::WeakTests => file.missed,
            _ => file.not_covered,
        }
    }

    /// Of how many: the mutants tests reach, or all that count.
    fn out_of(&self, file: &SourceFile) -> usize {
        let reached = file.caught + file.missed;
        match self.check {
            Check::WeakTests => reached,
            _ => reached + file.not_covered,
        }
    }

    /// What they are: `missed` or `not covered`.
    fn fate(&self) -> &'static str {
        match self.check {
            Check::WeakTests => "missed",
            _ => "not covered",
        }
    }
}

/// What doctor found: each finding, what it left out and why, and the run it went by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checkup {
    /// What to fix, what's broken first.
    pub found: Vec<Found>,
    /// The checks `mutastic.yaml` skips.
    pub skipped: Vec<Skipped>,
    /// The checks that have nothing to go by yet, as there's no run on record, or none that kept
    /// its times.
    pub waiting: Vec<Check>,
    /// When the run the findings about tests go by started; none with no run.
    pub ran_at: Option<SystemTime>,
}

impl Checkup {
    /// How many findings are broken.
    pub fn broken(&self) -> usize {
        let broken = self.found.iter().filter(|found| found.check.broken());
        broken.count()
    }

    /// How many are to improve.
    pub fn to_improve(&self) -> usize {
        self.found.len() - self.broken()
    }

    /// How many checks found nothing.
    pub fn fine(&self) -> usize {
        Check::ALL.len() - self.found.len() - self.skipped.len() - self.waiting.len()
    }

    /// Whether nothing is broken.
    pub fn passes(&self) -> bool {
        self.broken() == 0
    }
}

/// The project doctor looks at, and how its commands are typed.
pub struct Looking<'a> {
    /// Its directory, as typed.
    pub dir: &'a str,
    /// The directory its `mutastic.yaml` is read from, `dir` with none.
    pub configured: PathBuf,
    /// What a run reads from it, or why it can't.
    pub configuration: Result<Configuration, Failure>,
    /// mutastic's folder in its build's output, where its runs are kept.
    pub work: PathBuf,
    /// Which project a record of it is of.
    pub project: String,
    /// This mutastic's version, which the agent's notes are compared with.
    pub version: &'a str,
    /// What a command that builds ends with, ` -- --offline`: empty for none.
    pub build_args: String,
    /// The edition's docs, ending in `/`.
    pub docs: &'a str,
    /// What a pull request's changes are since: the remote's default branch, as git names it.
    pub base: &'a str,
}

impl Looking<'_> {
    /// Every check, each once.
    pub fn checkup(&self) -> Checkup {
        let mut found = Vec::new();
        let skipped = match &self.configuration {
            Ok(configuration) => configuration.skipped_checks.clone(),
            Err(error) => {
                let says = format!("{} doesn't read, so every run stops", config::FILE);
                let finding = Found::of(Check::ConfigUnreadable, says);
                let file = Path::new(config::FILE);
                found.push(unreadable(finding, &error.message, &self.configured, file));
                Vec::new()
            }
        };
        found.extend(self.records());
        found.extend(self.agent_notes());
        let run = RunRecord::read(&self.work.join("last-run.tsv"))
            .filter(|record| record.project == self.project);
        let times = run
            .as_ref()
            .and_then(|record| RunTimes::read(&self.work.join(run_times::FILE), record));
        if let Some(times) = &times {
            let slow = self.slow_tests(times);
            found.extend(self.long_run(times, slow.is_some()));
            found.extend(slow);
        }
        let ran_at = match &run {
            Some(record) => {
                let report = Reported::read(&self.work.join("mutation.json"))
                    .filter(|report| report.mutants == record.results.len());
                found.extend(self.of_the_run(record, report.as_ref()));
                report
                    .and_then(|report| report.started_at)
                    .or_else(|| modified(&self.work.join("last-run.tsv")))
            }
            None => {
                found.push(self.no_run());
                None
            }
        };
        let skips = |check: Check| skipped.iter().any(|skip| skip.check == check.id());
        found.retain(|finding| !skips(finding.check));
        found.sort_by_key(|finding| finding.check);
        let waiting = Check::OF_A_RUN.iter().copied();
        let waiting = waiting.filter(|check| {
            let untimed = times.is_none() && Check::OF_ITS_TIMES.contains(check);
            (run.is_none() || untimed) && !skips(*check)
        });
        Checkup {
            waiting: waiting.collect(),
            found,
            skipped,
            ran_at,
        }
    }

    fn dir(&self) -> &Path {
        Path::new(self.dir)
    }

    /// `mutastic <command>` on the project, as typed from here.
    pub fn on(&self, command: &str) -> String {
        in_directory(command, self.dir())
    }

    /// [`Looking::on`] for a command that builds, with the build's arguments.
    fn building(&self, command: &str) -> String {
        format!("{}{}", self.on(command), self.build_args)
    }

    /// The ignores and proposals, read as a run reads them; and how many proposals wait.
    fn records(&self) -> Vec<Found> {
        let mut found = Vec::new();
        let doesnt_read = |file: &str, message: &str| {
            let says = format!("{file} doesn't read, so every run stops");
            let finding = Found::of(Check::RecordsUnreadable, says);
            unreadable(finding, message, self.dir(), Path::new(file))
        };
        if let Err(error) = ignores::read(self.dir()) {
            found.push(doesnt_read(ignores::FILE, &error.message));
        }
        match ignores::proposed(self.dir()) {
            Ok(proposed) => found.extend(self.waiting_proposals(&proposed)),
            // One finding to a check: the ignores are said first.
            Err(error) if found.is_empty() => {
                found.push(doesnt_read(ignores::PROPOSALS, &error.message));
            }
            Err(_) => {}
        }
        found
    }

    fn waiting_proposals(&self, proposed: &[ignores::Entry]) -> Option<Found> {
        let first = proposed.first()?;
        let wait = if proposed.len() == 1 {
            "ignore waits"
        } else {
            "ignores wait"
        };
        let says = format!(
            "{} proposed {wait} for a person to accept or withdraw",
            proposed.len()
        );
        // The file is the project's: what isn't an id isn't put in a command.
        let id = if tastic_output::untrusted::is_id(&first.id) {
            &first.id
        } else {
            "<id>"
        };
        let finding = Found::of(Check::ProposalsWaiting, says);
        Some(
            finding
                .at(&self.dir().join(ignores::PROPOSALS), None)
                .fixed_by(Fix {
                    command: self.on(&format!("ignore --accept {id}")),
                    why: "or --remove, for each".to_string(),
                    person: true,
                }),
        )
    }

    /// Notes an older mutastic wrote, in the project's directory or its repository's top; and
    /// notes in an AGENTS.md whose CLAUDE.md doesn't read it.
    fn agent_notes(&self) -> Vec<Found> {
        let mut old: Vec<OldNotes> = Vec::new();
        let mut unread = None;
        let mut seen = BTreeSet::new();
        for dir in self.note_directories() {
            let notes = Notes::read(&dir.join(init::AGENTS));
            for name in [init::AGENTS, init::CLAUDE] {
                let file = dir.join(name);
                let Some(written) = Notes::read(&file) else {
                    continue;
                };
                // CLAUDE.md is often a link to AGENTS.md.
                if seen.insert(real(&file)) && older_than(&written.version, self.version) {
                    old.push(OldNotes {
                        dir: dir.clone(),
                        name,
                        written,
                    });
                }
            }
            let claude = dir.join(init::CLAUDE);
            if unread.is_none() && notes.is_some() {
                let text = std::fs::read_to_string(&claude).ok();
                unread = text
                    .filter(|text| init::claude_reads_its_own(text).is_some())
                    .map(|_| notes_unread(&claude));
            }
        }
        self.old_notes(&old).into_iter().chain(unread).collect()
    }

    /// Where an agent's notes are looked for: the project's directory, and its repository's top.
    fn note_directories(&self) -> Vec<PathBuf> {
        let here = real(self.dir());
        let mut directories = vec![self.dir().to_path_buf()];
        let top = here.ancestors().find(|at| at.join(".git").exists());
        directories.extend(top.map(Path::to_path_buf));
        directories
    }

    fn old_notes(&self, old: &[OldNotes]) -> Option<Found> {
        let first = old.first()?;
        let says = format!(
            "{} has mutastic {}'s agent notes, and this is {}",
            first.name, first.written.version, self.version
        );
        let more = old.iter().skip(1).map(|more| {
            let file = from_here(&more.dir.join(more.name));
            format!("{file} has {}'s", more.written.version)
        });
        let command = if first.name == init::AGENTS {
            "init --agents --write".to_string()
        } else {
            format!("init --agents --write={}", first.name)
        };
        let mut finding = Found::of(Check::AgentNotesOld, says)
            .at(&first.dir.join(first.name), Some(first.written.line))
            .fixed_by(Fix::run(in_directory(&command, &first.dir)));
        finding.detail = more.collect();
        Some(finding)
    }

    /// What the last run says of the tests.
    fn of_the_run(&self, record: &RunRecord, report: Option<&Reported>) -> Vec<Found> {
        let counts = Counts::of(record);
        let files = report.map_or(&[][..], |report| &report.files);
        let mut found = Vec::new();
        if counts.below(report.map_or(THRESHOLD, |report| report.threshold)) {
            if counts.matters(counts.missed) {
                found.push(self.weak_tests(&counts, files));
            }
            if counts.matters(counts.not_covered) {
                found.push(self.untested_code(&counts, report));
            }
        }
        found.extend(self.baseline_caught(record));
        found
    }

    fn weak_tests(&self, counts: &Counts, files: &[SourceFile]) -> Found {
        let says = format!(
            "Your tests run this code but miss {} of the {} changes made to it",
            counts.missed,
            counts.caught + counts.missed
        );
        let mut finding = Found::of(Check::WeakTests, says).fixed_by(Fix {
            command: self.building("next"),
            why: "the one most worth a test, and the test to write".to_string(),
            person: false,
        });
        finding.files = worst(files, |file| file.missed);
        finding
    }

    fn untested_code(&self, counts: &Counts, report: Option<&Reported>) -> Found {
        let files = report.map_or(&[][..], |report| &report.files);
        let says = format!(
            "No test reaches {} of the {} changes made",
            counts.not_covered,
            counts.all()
        );
        let mut finding = Found::of(Check::UntestedCode, says);
        finding.fix = report.and_then(|report| first_to_test(counts, report));
        finding.files = worst(files, |file| file.not_covered);
        let html = self.work.join("mutation.html");
        finding.open = (!files.is_empty() && html.is_file()).then(|| from_here(&html));
        finding
    }

    /// The few tests that take most of the tests' time: each takes a second and ten times what
    /// half the tests do, and between them they take half the time. Under ten seconds in all,
    /// making them faster saves too little to say, unless the run was long: every mutant they
    /// reach runs them again.
    fn slow_tests(&self, times: &RunTimes) -> Option<Found> {
        let tests = &times.tests;
        let mut slowest = tests.clone();
        slowest.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        // Of an even number, the faster of the two in the middle.
        let half = slowest.get(slowest.len() / 2)?.1;
        let all: Duration = tests.iter().map(|test| test.1).sum();
        slowest.retain(|test| test.1 >= SLOW_TEST.max(half * 10));
        let slow: Duration = slowest.iter().map(|test| test.1).sum();
        let small = all < SLOW_SUITE && times.took < LONG_RUN;
        if slowest.is_empty() || small || slow * 2 < all {
            return None;
        }
        let says = format!(
            "{} of {} tests take{} {}% of the test time, {} of {}",
            slowest.len(),
            tests.len(),
            if slowest.len() == 1 { "s" } else { "" },
            slow.as_millis() * 100 / all.as_millis(),
            duration(slow),
            duration(all)
        );
        let mut finding = Found::of(Check::SlowTests, says).fixed_by(Fix {
            why: "make them faster: every mutant they reach runs them again".to_string(),
            ..Fix::default()
        });
        finding.slow = Some(Slow {
            tests: slowest,
            all,
        });
        finding.open = Some(format!("{}troubleshooting/#a-few-slow-tests", self.docs));
        Some(finding)
    }

    /// A full run nobody waits for on each change, and where it goes instead.
    /// What made it long is its `slow` tests, said of their own, or else no test more than another,
    /// which is said here, so nobody looks for one.
    fn long_run(&self, times: &RunTimes, slow: bool) -> Option<Found> {
        let took = times.took;
        if took < LONG_RUN {
            return None;
        }
        let says = format!(
            "The last full run took {}, too long for every pull request",
            hours(took)
        );
        let full = if took < WEEKLY_RUN {
            "every night"
        } else {
            "once a week or before a release"
        };
        let mut finding = Found::of(Check::LongRun, says).fixed_by(Fix {
            command: self.building(&format!("run --since={}", untrusted::shell_word(self.base))),
            why: format!("on pull requests; the full run {full}"),
            person: false,
        });
        let longest = times.tests.iter().map(|test| test.1).max();
        finding
            .detail
            .extend(longest.filter(|_| !slow).map(|longest| {
                let (tests, longest) = (times.tests.len(), duration(longest));
                let all = duration(times.tests.iter().map(|test| test.1).sum());
                if tests == 1 {
                    format!("no test is slow: its only one takes {longest}")
                } else {
                    format!("no few tests are slow: all {tests} take {all}, the longest {longest}")
                }
            }));
        Some(finding)
    }

    /// The baseline's misses that the last run caught: each is a hole a later change can fall into
    /// unseen, as the gate and `--fail-on-new` take it for an old one.
    fn baseline_caught(&self, record: &RunRecord) -> Option<Found> {
        let caught = baseline::ids(self.dir())
            .iter()
            .filter_map(|id| record.results.get(id))
            .filter(|entry| detected(entry.status))
            .count();
        (caught > 0).then(|| {
            Found::of(Check::BaselineCaught, crate::command::caught_now(caught))
                .at(&self.dir().join(baseline::FILE), None)
                .fixed_by(Fix::run(self.building("baseline --prune")))
        })
    }

    fn no_run(&self) -> Found {
        let says = "There's no full run on record here, so nothing is known of the tests";
        Found::of(Check::NoRun, says).fixed_by(Fix {
            command: self.building("run"),
            why: format!(
                "to see how long it would take first: {}",
                self.building("mutants --estimate")
            ),
            person: false,
        })
    }
}

/// `mutastic <command>` in `dir`, as typed from here.
fn in_directory(command: &str, dir: &Path) -> String {
    if crate::report::files::is_here(dir) {
        format!("mutastic {command}")
    } else {
        let typed = from_here(dir);
        let word = tastic_output::untrusted::shell_word(&typed);
        format!("mutastic {command} {word}")
    }
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).map_or_else(|_| path.to_path_buf(), |real| typed(&real))
}

/// A real path as a person would type it: Windows begins each with `\\?\`, which few shells take
/// unquoted. A network share's stays, as it isn't a path without it.
fn typed(real: &Path) -> PathBuf {
    let whole = real.to_str().and_then(|real| real.strip_prefix(r"\\?\"));
    match whole {
        Some(path) if !path.starts_with(r"UNC\") => PathBuf::from(path),
        _ => real.to_path_buf(),
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

/// `finding` with where the file stopped reading, and why, from `message`: `mutastic.yaml line 4:
/// …`. `file`, in `dir`, when the message names no line.
fn unreadable(finding: Found, message: &str, dir: &Path, file: &Path) -> Found {
    let (place, line, said) = match placed(message) {
        Some((named, line, said)) => (dir.join(named), Some(line), said),
        None => (dir.join(file), None, message),
    };
    let mut finding = finding.at(&config::normalized(&place), line);
    finding.detail = vec![said.to_string()];
    finding
}

/// A message's file, its line and what it says of it: `("mutastic.yaml", 4, "…")`.
fn placed(message: &str) -> Option<(&str, usize, &str)> {
    message.match_indices(" line ").find_map(|(at, before)| {
        let (number, said) = message[at + before.len()..].split_once(": ")?;
        let line = number.parse().ok()?;
        Some((&message[..at], line, said))
    })
}

/// A file's notes for a coding agent: the version that wrote them, and the line they start on.
struct Notes {
    version: String,
    line: usize,
}

impl Notes {
    fn read(file: &Path) -> Option<Notes> {
        let text = std::fs::read_to_string(file).ok()?;
        let block = init::block(&text)?;
        Some(Notes {
            version: block.version.to_string(),
            line: 1 + text[..block.at.start].matches('\n').count(),
        })
    }
}

/// An older mutastic's notes, in `dir`'s file `name`.
struct OldNotes {
    dir: PathBuf,
    name: &'static str,
    written: Notes,
}

fn notes_unread(claude: &Path) -> Found {
    let says = "Claude Code reads CLAUDE.md, which doesn't read the notes in AGENTS.md";
    Found::of(Check::AgentNotesUnread, says)
        .at(claude, None)
        .fixed_by(Fix {
            why: "add a line to it: @AGENTS.md".to_string(),
            ..Fix::default()
        })
}

/// Whether release `one` came before release `other`: not when either isn't a release, as a build
/// from source isn't.
fn older_than(one: &str, other: &str) -> bool {
    matches!((release(one), release(other)), (Some(one), Some(other)) if one < other)
}

/// `[1, 6, 0]` for `1.6.0`.
fn release(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version
        .split('.')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect();
    parts?.try_into().ok()
}

fn detected(status: Status) -> bool {
    matches!(status, Status::Killed | Status::Timeout)
}

/// How a run's mutants fared, as its score counts them.
#[derive(Default)]
struct Counts {
    caught: usize,
    missed: usize,
    not_covered: usize,
}

impl Counts {
    fn of(record: &RunRecord) -> Counts {
        let mut counts = Counts::default();
        for entry in record.results.values() {
            counts.add(entry.status);
        }
        counts
    }

    fn add(&mut self, status: Status) {
        match status {
            Status::Killed | Status::Timeout => self.caught += 1,
            Status::Survived => self.missed += 1,
            Status::NoCoverage => self.not_covered += 1,
            // Out of the score.
            Status::Ignored | Status::RuntimeError | Status::NotReached => {}
        }
    }

    fn all(&self) -> usize {
        self.caught + self.missed + self.not_covered
    }

    fn below(&self, threshold: f64) -> bool {
        100.0 * (self.caught as f64) < threshold * (self.all() as f64)
    }

    /// Whether `part` is at least a tenth of what wasn't caught: less isn't why a run is below its
    /// threshold.
    fn matters(&self, part: usize) -> bool {
        part * 10 >= self.missed + self.not_covered
    }
}

/// The files with any, the most first, then by name.
fn worst(files: &[SourceFile], count: impl Fn(&SourceFile) -> usize) -> Vec<SourceFile> {
    let mut with_any: Vec<SourceFile> = files
        .iter()
        .filter(|file| count(file) > 0)
        .cloned()
        .collect();
    with_any.sort_by(|a, b| count(b).cmp(&count(a)).then_with(|| a.path.cmp(&b.path)));
    with_any
}

/// Where to start on code no test reaches: the functions with the most of it, until catching theirs
/// would reach the run's threshold, and three at most. A run lists every line, and not which of
/// them matter. None when the report doesn't say which function a mutant is in.
fn first_to_test(counts: &Counts, report: &Reported) -> Option<Fix> {
    let needed = report.threshold * counts.all() as f64;
    let (mut caught, mut untested) = (counts.caught, 0);
    let mut first = Vec::new();
    for function in report.untested.iter().take(FIRST_TO_TEST) {
        caught += function.mutants;
        untested += function.mutants;
        first.push(format!("{} at {}", function.name, function.place));
        if 100.0 * caught as f64 >= needed {
            break;
        }
    }
    let (start, then) = first.split_first()?;
    let then = match then {
        [] => String::new(),
        [one] => format!(", then {one}"),
        [one, other, ..] => format!(", then {one} and {other}"),
    };
    let so = if 100.0 * caught as f64 >= needed {
        format!(
            "catching {} reaches the threshold of {}",
            if first.len() == 1 {
                "its changes"
            } else {
                "their changes"
            },
            report.threshold
        )
    } else {
        format!("{untested} of the {} are there", counts.not_covered)
    };
    Some(Fix {
        why: format!("start with {start}{then}: {so}"),
        ..Fix::default()
    })
}

/// A function with code no test reaches.
struct Untested {
    /// As a card names it, `import.item()`, safe to show.
    name: String,
    /// Its first line no test reaches, `src/import.rs:14`, safe to show.
    place: String,
    /// How many of its mutants no test reaches.
    mutants: usize,
}

impl Untested {
    /// Each function of `files` with any, the most first, then by file and line.
    fn of(files: &BTreeMap<&String, &Value>) -> Vec<Untested> {
        let mut functions: BTreeMap<(&str, &str), (u64, usize)> = BTreeMap::new();
        for (path, file) in files {
            for mutant in file["mutants"].as_array().into_iter().flatten() {
                let status = mutant["status"]
                    .as_str()
                    .and_then(crate::record::status_named);
                let named = mutant["mutastic"]["method"].as_str();
                let line = mutant["location"]["start"]["line"].as_u64();
                let (Some(Status::NoCoverage), Some(name), Some(line)) = (status, named, line)
                else {
                    continue;
                };
                let (first, mutants) = functions.entry((path, name)).or_insert((line, 0));
                *first = line.min(*first);
                *mutants += 1;
            }
        }
        let mut functions: Vec<_> = functions.into_iter().collect();
        functions.sort_by_key(|((path, _), (line, mutants))| (Reverse(*mutants), *path, *line));
        functions
            .into_iter()
            .map(|((path, name), (line, mutants))| Untested {
                name: untrusted::value(name),
                place: untrusted::value(&format!("{path}:{line}")),
                mutants,
            })
            .collect()
    }
}

/// What `mutation.json` says of the run that wrote it, read back: which file a mutant is in, which
/// a run record doesn't say.
struct Reported {
    started_at: Option<SystemTime>,
    threshold: f64,
    /// Every mutant in it, skipped ones too.
    mutants: usize,
    files: Vec<SourceFile>,
    untested: Vec<Untested>,
}

impl Reported {
    /// None when there's no such file, or it isn't a report: cut short, say.
    fn read(file: &Path) -> Option<Reported> {
        let text = std::fs::read_to_string(file).ok()?;
        let document: Value = serde_json::from_str(&text).ok()?;
        let by_path: BTreeMap<&String, &Value> = document["files"].as_object()?.iter().collect();
        let statuses = |file: &Value| -> Vec<Option<Status>> {
            let mutants = file["mutants"].as_array().into_iter().flatten();
            mutants
                .map(|mutant| crate::record::status_named(mutant["status"].as_str()?))
                .collect()
        };
        let untested = Untested::of(&by_path);
        let mut mutants = 0;
        let mut files = Vec::new();
        for (path, file) in by_path {
            let mut counts = Counts::default();
            let statuses = statuses(file);
            mutants += statuses.len();
            statuses
                .into_iter()
                .flatten()
                .for_each(|status| counts.add(status));
            files.push(SourceFile {
                path: path.clone(),
                caught: counts.caught,
                missed: counts.missed,
                not_covered: counts.not_covered,
            });
        }
        let run = &document["mutastic"];
        Some(Reported {
            started_at: run["startedAt"].as_str().and_then(text::instant),
            // One that doesn't say was held to none.
            threshold: run["threshold"].as_f64().unwrap_or(0.0),
            mutants,
            files,
            untested,
        })
    }
}

#[cfg(test)]
mod tests;
