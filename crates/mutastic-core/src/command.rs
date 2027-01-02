//! The commands' bodies, as every edition runs them: `run`, with `--from-shards`, its records,
//! watch, baseline and reports; `next`, `verify` and `explain`; `ignore`, with `--propose`,
//! `--accept`, `--remove` and `--prune`; `baseline`; and `doctor`. Each takes the command line as
//! [`cli::prepare`](crate::cli::prepare) read it, runs the mutants through the core's
//! [`engine`](crate::engine), prints what it found, and gives the status the command exits with.
//!
//! What only an edition knows of a command besides its run is [`Commanding`]: the hash of its code
//! under test and of the build's arguments, which of its lines a change touched, the files and
//! lines `--at` names, its notes, and a split run put back together.

#![expect(
    clippy::disallowed_methods,
    reason = "reads the variables that say where it runs: GitHub's and MUTASTIC_ARID"
)]

use std::collections::BTreeSet;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tastic_output::untrusted;

use crate::at::{At, Lines};
use crate::baseline;
use crate::cli::{choosing, format, id_first, partial, shell, style, verify_ids, Parsing};
use crate::config::{self, Configuration};
use crate::engine::Running;
use crate::failure::{Code, Failure};
use crate::ignores;
use crate::parts::ProjectReader;
use crate::progress::{Progressing, Step, Terminal};
use crate::project::Project;
use crate::report::files::Kind;
use crate::report::{self, Format, Reporting, Style};
use crate::run::Report;
use crate::shares::{Shares, EVENTS};
use crate::since::ChangedLines;
use crate::sites::{Crate, Mutant};
use crate::status::Status;

/// A line to stdout that can't panic: `mutastic run | head` closes stdout early. What can't be
/// shown is dropped, and the run ends as it would.
macro_rules! stdout_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

/// [`stdout_line`] without the line's end.
macro_rules! stdout_text {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let mut stdout = std::io::stdout();
        let _ = write!(stdout, $($arg)*);
        let _ = stdout.flush();
    }};
}

/// A line to stderr that can't panic.
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

pub mod gate;
pub mod mutants;

/// The status for tests that fail without any mutant, or a test that fails on its own, as the
/// Java edition has it: told apart from a usage error, as there's a way past it.
pub const TESTS_FAIL: u8 = 3;

/// The command line, as the core reads it for the edition `E`.
pub type Parsed<E> = crate::cli::Parsed<<E as Parsing>::Own>;

/// A run's options, as the core's engine takes them for the edition `E`.
pub type Options<E> = crate::engine::Options<<E as Running>::Own>;

/// The run's progress on stderr.
pub type Progress<E> = crate::progress::Progress<E>;

/// What a command needs of an edition besides its command line and its run.
pub trait Commanding:
    Running
    + Parsing
    + ProjectReader<Self>
    + crate::gate::TestCode
    + crate::gate_count::Counting
    + Default
{
    /// What the edition's own options ask of its run: the Rust edition's, `--unsafe`.
    fn run_own(parsed: &<Self as Parsing>::Own) -> <Self as Running>::Own;
    /// The same, as `next` keys its queue by it: `skip`.
    fn own_name(parsed: &<Self as Parsing>::Own) -> &'static str;
    /// The same, as `run-started` says it.
    fn run_started(parsed: &<Self as Parsing>::Own) -> <Self as Progressing>::Started;
    /// A hash of the code a run tests, by each file's path and bytes: the same in every share of
    /// one run, and in the run that puts them together.
    fn code(project: &Project<Self>) -> Result<String, Failure>;
    /// What a share ran on: the code, and what the build's arguments turned on.
    fn share_code(project: &Project<Self>) -> Result<String, Failure>;
    /// The whole run of `project`, whose code hashes to `code`, put together from `shares`.
    fn whole_run(
        shares: &Shares,
        project: &Project<Self>,
        code: &str,
        options: &Options<Self>,
        progress: &(dyn Fn(crate::engine::Progress<Self>) + Sync),
    ) -> Result<Report<Self>, Failure>;
    /// Where the runs of the project in `dir` are kept, and the project as a record of them names
    /// it ([`project_in`](crate::record::project_in)): what `doctor` goes by. An edition that
    /// reads a project by running its build gives these without, so `doctor` is quick and needs
    /// none of the tools a run does.
    fn kept_runs(dir: &str) -> Result<(PathBuf, String), Failure> {
        let project = Self::default().read(dir)?;
        let named = crate::record::project_of(&project);
        Ok((project.mutastic_dir(), named))
    }
    /// The lines of the edition's source files changed since `since`, from `dir`.
    fn changed_since(dir: &Path, since: &str) -> Result<ChangedLines, Failure> {
        crate::since::changed_since_in(dir, since, Self::SOURCES)
    }
    /// Each `--at`'s file among the project's sources, with its lines.
    fn at_files(
        asked: &[At],
        project: &Project<Self>,
        found: &Crate<Self>,
    ) -> Result<Vec<Lines>, Failure>;
    /// The ids of the mutants on `asked`'s lines that `chosen` takes; lines with none on them are
    /// refused, with the nearest that have one.
    fn at_on(
        asked: &[Lines],
        found: &Crate<Self>,
        chosen: &dyn Fn(&Mutant) -> bool,
        dir: &str,
    ) -> Result<BTreeSet<String>, Failure>;
    /// The build's arguments, as a record is keyed by them, from the project's work directory.
    fn build_key(work: &Path) -> Result<String, Failure>;
    /// What an error ends with, about the build's arguments, when they were given.
    fn ending() -> String;
    /// The hash of the mutastic that's running.
    fn tool() -> String;
    /// A note for after the run: the Rust edition's, the property tests it couldn't seed.
    fn note(project: &Project<Self>) -> Option<String>;
    /// The hash of the code under test, its test code taken out: what says whether `next` runs
    /// only what it left uncaught.
    fn code_under_test(found: &Crate<Self>) -> String;
    /// The tests that fail without any mutant, as `message`, the edition's failure for them, names
    /// them, and the rest of it.
    fn failing_tests(message: &str) -> Option<(Vec<String>, String)>;
    /// The tests a list in such a failure names.
    fn listed_tests(list: &str) -> Vec<&str>;
}

/// What a run with `--only` says of the reports `--report` named, as the Java edition says it.
pub const REPORTS_LEFT_OUT: &str = "note: --report is left out with --only: a run of some mutants \
     writes no reports, as it says nothing about the rest; run without --only to write them";

/// The run's progress on stderr, started before the package is read, so the first line comes
/// before anything slow. `files`: each source file's line as its last mutant finishes.
pub fn start<E: Commanding>(parsed: &Parsed<E>, files: bool) -> Progress<E> {
    let shown = crate::progress::resolve(parsed.progress);
    let style = style(parsed, std::io::stderr().is_terminal());
    // With --fail-on-new the new misses decide, and the score too when a threshold was given.
    let threshold =
        (!parsed.fail_on_new || parsed.given_threshold.is_some()).then_some(parsed.threshold);
    Progress::start(shown, style, (files, parsed.workers), threshold)
}

/// The engine's options from what was typed, to run the mutants `only` names, or every mutant
/// when it's empty. `--since`, `--shard` and suggestions are left off: the command sets those.
pub fn options<E: Commanding>(parsed: &Parsed<E>, only: Vec<String>) -> Options<E> {
    crate::engine::Options {
        only,
        among: None,
        operators: parsed.operators.clone(),
        threshold: parsed.threshold,
        workers: parsed.workers,
        own: E::run_own(&parsed.own),
        since: None,
        rules: parsed.rules.clone(),
        suggestions: false,
        shard: None,
        force_coverage: parsed.force_coverage,
        catches: parsed.catches,
        exclude_tests: crate::run::LeftOut::listed(&parsed.configured_tests, &parsed.exclude_tests),
        audit_arid: std::env::var("MUTASTIC_ARID").is_ok_and(|value| value == "audit"),
        timeout_ceiling: parsed.timeout_ceiling,
        history: crate::watch::History::default(),
    }
}

/// `run`: runs the package's mutants, or those `--only`, `--at`, `--since` or `--shard` choose,
/// then writes its reports and says whether it passed. With `--from-shards`, puts the shares'
/// results together instead.
pub fn run<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    no_baseline_to_fail_on::<E>(parsed)?;
    if let Some(shares) = &parsed.from_shards {
        return from_shards::<E>(parsed, shares);
    }
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let format = format(parsed);
    let progress = start::<E>(parsed, true);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    // A share's events and report files go in a folder of its own: its report is only its share's,
    // so `explain` and the next whole run never take it for the whole run's.
    let folder = parsed
        .shard
        .map(|shard| shard.folder(&project.mutastic_dir()));
    let share = match (parsed.shard, &folder) {
        (Some(shard), Some(folder)) => {
            crate::shares::forget(&folder.join(EVENTS))?;
            Some(crate::shares::tag::<E>(shard, E::share_code(&project)?))
        }
        _ => None,
    };
    let mut options = options::<E>(parsed, parsed.only.clone());
    options.suggestions = !parsed.no_suggestions;
    options.shard = parsed.shard;
    if let Some(since) = &parsed.since {
        options.since = Some(E::changed_since(std::path::Path::new(dir), since)?);
    }
    let at = on_the_lines::<E>(parsed, &project, &mut options)?;
    let records = folder.clone().unwrap_or_else(|| project.mutastic_dir());
    options.history = history::<E>(parsed, &project, &options, &records)?;
    if format == Format::Jsonl {
        progress.stream(crate::progress::Events {
            started: E::run_started(&parsed.own),
            share: share.as_ref().map(crate::shares::Tag::json),
            at: at.iter().map(crate::at::Lines::typed).collect(),
        });
    }
    // A share's events as the run goes, so a share stopped part way keeps what it finished.
    if let (Some(tag), Some(folder)) = (&share, &folder) {
        progress.keep_live(
            &folder.join(EVENTS),
            crate::progress::Events {
                started: E::run_started(&parsed.own),
                share: Some(tag.json()),
                at: at.iter().map(crate::at::Lines::typed).collect(),
            },
        );
    }
    let planning = hints_on() && every_mutant::<E>(parsed);
    let typed = shell_word_with::<E>(&project.given);
    let operators = parsed.operators_given.as_deref();
    let mut report = crate::engine::run(&E::default(), &project, &options, &|step| match step {
        Step::Covered {
            tests,
            toolchain,
            took,
            mutants,
            flaky,
            cost,
            runs,
            notes,
            found,
            chosen,
            workers,
        } if planning => {
            let mut notes = notes.to_vec();
            notes.extend(crate::hints::note(
                &project.workspace,
                chosen.iter().map(|&mutant| &found.mutants[mutant]),
                cost / u32::try_from(workers.max(1)).unwrap_or(u32::MAX),
                &|| scope::<E>(dir),
                (&typed, operators),
            ));
            progress.step(Step::Covered {
                tests,
                toolchain,
                took,
                mutants,
                flaky,
                cost,
                runs,
                notes: &notes,
                found,
                chosen,
                workers,
            });
        }
        step => progress.step(step),
    })?;
    report.share = share;
    report.at = at;
    progress.finished();
    // Only a whole run of every test measured every site its mutants are at, as `mutants`
    // estimates from them.
    let whole = !partial(parsed) && parsed.since.is_none() && parsed.shard.is_none();
    if whole && parsed.exclude_tests.is_empty() && report.built {
        mutants::keep_test_times::<E>(&report);
    }
    report.streamed = progress.streamed();
    finish::<E>(parsed, report, format, folder.as_deref())
}

/// What earlier runs say of the tests' catches (decision 27): the package's watch, and, for a run of
/// every mutant (or a share), the last comparable run's results in `records` when nothing it ran
/// has changed since. A run of some mutants, or of a change, is compared with no run, as its record
/// isn't kept.
pub fn history<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    options: &Options<E>,
    records: &std::path::Path,
) -> Result<crate::watch::History, Failure> {
    let watched = crate::watch::read(&project.mutastic_dir())
        .into_keys()
        .collect();
    if partial(parsed) || parsed.since.is_some() {
        return Ok(crate::watch::History {
            same_code: std::collections::BTreeMap::new(),
            watched,
        });
    }
    let code = crate::record::code_without(
        &E::code(project)?,
        &crate::run::LeftOut::names(&options.exclude_tests),
    );
    let code = crate::record::code_built_with(&code, &E::build_key(&project.mutastic_dir())?);
    let now = crate::record::before(project, &options.operators, &code, &E::tool());
    let last = crate::records::RunRecords::new(records)
        .comparable_to(&now)
        .filter(|last| now.same_code_and_tool_as(last));
    Ok(crate::watch::History {
        same_code: last.map(|last| last.results).unwrap_or_default(),
        watched,
    })
}

/// `options` confirming each catch a watched test makes [`crate::watch::CONFIRMATIONS`] more times,
/// as every command that runs mutants does (decision 27). Only `run` of every mutant compares with
/// the last run's results too ([`history`]); none but `run` writes the watch.
pub fn watching<E: Commanding>(options: &mut Options<E>, project: &Project<E>) {
    options.history.watched = crate::watch::read(&project.mutastic_dir())
        .into_keys()
        .collect();
}

/// The watch of likely flaky tests after `report` (decision 27), and what became of each test it
/// watched: a full run of the package, or the `--from-shards` merge, keeps the watch it leaves; a
/// share or a run of some mutants confirms against it and leaves it as it was.
pub fn watched<E: Commanding>(parsed: &Parsed<E>, report: &mut Report<E>) -> Result<(), Failure> {
    let folder = report.project.mutastic_dir();
    let before = crate::watch::read(&folder);
    let keeps =
        report.share.is_none() && !partial(parsed) && report.scope.is_none() && report.built;
    if !keeps {
        report.watched = crate::watch::unchanged::<E>(&before, report);
        return Ok(());
    }
    let (after, watched) = crate::watch::after::<E>(&before, report);
    if after != before {
        crate::watch::write(&folder, &after).map_err(|error| {
            crate::failure::disk(format!(
                "couldn't keep the watch of likely flaky tests in {}: {error}",
                folder.display()
            ))
        })?;
    }
    report.watched = watched;
    Ok(())
}

/// With `--at`, the lines asked for, and `options` choosing only the mutants on them, of those the
/// run would have: under its operators, and with `--since` on the change. Lines with none on them
/// are refused.
pub fn on_the_lines<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    options: &mut Options<E>,
) -> Result<Vec<crate::at::Lines>, Failure> {
    if parsed.at.is_empty() {
        return Ok(Vec::new());
    }
    let (found, _) = crate::engine::find_for_run(&E::default(), project, options)?;
    let lines = E::at_files(&parsed.at, project, &found)?;
    let on_the_change = |mutant: &crate::sites::Mutant| {
        options.since.as_ref().is_none_or(|changed| {
            changed.touches(&project.workspace.join(&mutant.file), mutant.line)
        })
    };
    let ids = E::at_on(&lines, &found, &on_the_change, &project.given)?;
    options.among = Some(ids);
    Ok(lines)
}

/// `--fail-on-new` with no baseline to tell new misses from: every miss would be new, or none, and
/// either would be a guess. Said before the package is read.
pub fn no_baseline_to_fail_on<E: Commanding>(parsed: &Parsed<E>) -> Result<(), Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    if !parsed.fail_on_new || baseline::exists(std::path::Path::new(dir)) {
        return Ok(());
    }
    let shown = std::fs::canonicalize(dir)
        .map_or_else(|_| dir.to_string(), |path| path.display().to_string());
    Err(Code::NoBaseline.with(format!(
        "--fail-on-new needs a baseline to tell new misses from, and {shown} has no {}: \
         `mutastic baseline` writes one, to commit",
        baseline::FILE
    )))
}

/// With `--fail-on-new`, how the run is judged: on the misses the package's baseline doesn't hold.
/// A share's are judged against it as the whole run's are, and a run made of shares judges the
/// whole.
pub fn judged_on_new<E: Commanding>(parsed: &Parsed<E>) -> Option<baseline::FailOnNew> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    parsed.fail_on_new.then(|| baseline::FailOnNew {
        baseline: baseline::ids(std::path::Path::new(dir)),
        timeouts: baseline::timeouts(std::path::Path::new(dir)),
        floor: parsed.given_threshold,
    })
}

/// `run --from-shards`: no mutant runs; the shares' results, put together, are the whole run's,
/// with its summary, cards, reports and threshold. Shares that can't be put together are refused
/// before the package is read.
pub fn from_shards<E: Commanding>(parsed: &Parsed<E>, shares: &str) -> Result<ExitCode, Failure> {
    let shares =
        crate::shares::Shares::read(std::path::Path::new(shares), <E as Reporting>::VERSION)?;
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let format = format(parsed);
    let progress = start::<E>(parsed, true);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    let code = E::share_code(&project)?;
    let report = E::whole_run(
        &shares,
        &project,
        &code,
        &options::<E>(parsed, Vec::new()),
        &|step| progress.step(step),
    )?;
    progress.finished();
    finish::<E>(parsed, report, format, None)
}

/// A run's end: its report files, a share's events in its folder, then the result, and whether it
/// passed.
pub fn finish<E: Commanding>(
    parsed: &Parsed<E>,
    mut report: Report<E>,
    format: Format,
    folder: Option<&std::path::Path>,
) -> Result<ExitCode, Failure> {
    let folder = folder.map_or_else(
        || report.project.mutastic_dir(),
        std::path::Path::to_path_buf,
    );
    // A run with no mutant to run measured nothing: the last run that did stays the one `explain`,
    // `next` and the next run read, unless a report was asked for by name.
    let kept = report.built || report.share.is_some();
    // Only a run of every mutant compares with the last one and is kept for the next: a run of one
    // says nothing about the others, and a change's score says nothing about the whole package's.
    if !partial(parsed) && report.scope.is_none() && kept {
        report.comparison = recorded::<E>(&report, &folder)?;
    }
    watched::<E>(parsed, &mut report)?;
    // Before the reports, whose `passed` says what the exit code will.
    report.fail_on_new = judged_on_new::<E>(parsed);
    // Only a full run writes reports: a run of some mutants would leave out the rest.
    if !partial(parsed) && (kept || parsed.reports.is_some()) {
        let writing = std::time::Instant::now();
        let reports = parsed.reports.clone().unwrap_or_else(|| {
            report::files::DEFAULT
                .iter()
                .map(|(kind, path)| (*kind, path.map(str::to_string)))
                .collect()
        });
        report.written =
            report::files::write(&report, &reports, &folder).map_err(crate::failure::disk)?;
        report.reports = listed::<E>(&report);
        // The ids the output shows open the HTML report on their mutant, but not from a share's own
        // folder: its report is only part of the run.
        let html = reports
            .iter()
            .zip(&report.written)
            .filter(|((kind, _), _)| *kind == Kind::Html)
            .map(|(_, file)| file.clone())
            .next_back();
        if let (Some(html), None) = (html, &report.share) {
            report.pages =
                Some(report::files::write_pages(&report, &html).map_err(crate::failure::disk)?);
        }
        // The run isn't over until its reports are written: with thousands of tests that took
        // longer than the mutants did, and the Duration row said only the rest.
        let reporting = writing.elapsed();
        report.reporting = Some(reporting);
        report.took += reporting;
    }
    // A share's events, kept for `--from-shards`: as `--format=jsonl` writes them, whatever the
    // format shown.
    if report.share.is_some() {
        let events = folder.join(EVENTS);
        let given = std::path::Path::new(&report.project.given);
        // Written empty first, so its path is shown as the reports' are.
        crate::shares::keep(&events, "")?;
        report.reports.push(crate::project::shown(given, &events));
        report.written.push(report::files::whole(&events));
        // Whole, `run-started` included, even when it went out live.
        // A share is judged with the whole run, not on its own.
        let streamed = std::mem::replace(&mut report.streamed, false);
        let judged = report.fail_on_new.take();
        crate::shares::keep(
            &events,
            &report::render(&report, Format::Jsonl, Style::default()),
        )?;
        report.streamed = streamed;
        report.fail_on_new = judged;
    }
    report.hints = hints::<E>(parsed, &report);
    stdout_text!(
        "{}",
        report::render(
            &report,
            format,
            style(parsed, std::io::stdout().is_terminal())
        )
    );
    to_github::<E>(&report)?;
    if format != Format::Jsonl && !partial(parsed) && report.scope.is_none() {
        baseline_note::<E>(&report, &parsed.operators_chosen);
    }
    if let Some(choosing) = choosing(parsed).filter(|_| reports_named::<E>(parsed)) {
        stderr_line!("{}", reports_left_out_with(choosing));
    }
    // Property tests mutastic couldn't seed: their results can change from run to run.
    if let Some(note) = E::note(&report.project).filter(|_| report.built) {
        stderr_line!("{note}");
    }
    if !report.failing_alone().is_empty() {
        // A test fails on the code with no mutant in, as one that fails before any mutant does.
        return Ok(ExitCode::from(TESTS_FAIL));
    }
    Ok(if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The widest a line of doctor's is, as help's.
const WIDEST: usize = 100;

/// `mutastic doctor [DIR]` (decision 87): what's wrong with a project's setup, and what its last
/// run says of its tests, each with what fixes it. 1 when something is broken, else 0.
pub fn doctor<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let format = doctor_format(parsed)?;
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let (work, project) = E::kept_runs(dir)?;
    let configured =
        crate::cli::configured_dir::<E>(dir).unwrap_or_else(|| Path::new(dir).to_path_buf());
    let configuration = match configuration::<E>(&configured) {
        // A build argument typed wrong is the line's, not the project's.
        Err(error) if error.code != Code::Config => return Err(error),
        read => read,
    };
    let base = crate::hints::remote_default(&|args| crate::since::git(Path::new(dir), args));
    let looking = crate::doctor::Looking {
        dir,
        configured,
        configuration,
        work,
        project,
        version: <E as Reporting>::VERSION,
        build_args: E::build_args(),
        docs: <E as Reporting>::DOCS,
        base: base.as_deref().unwrap_or("origin/main"),
    };
    let checkup = looking.checkup();
    let text = crate::doctor::text::Text {
        checkup: &checkup,
        again: looking.on("doctor"),
        clock: crate::doctor::text::Clock {
            now: std::time::SystemTime::now(),
            ahead: crate::engine::zone().unwrap_or(0),
        },
    };
    let terminal = std::io::stdout().is_terminal();
    stdout_text!(
        "{}",
        match format {
            Format::Agent => text.agent(),
            Format::Jsonl => text.events(E::NAME),
            _ => {
                let columns = E::Terminal::width().filter(|_| terminal);
                let width = columns.map_or(WIDEST, |columns| columns.clamp(40, WIDEST));
                text.human(style(parsed, terminal), width)
            }
        }
    );
    Ok(ExitCode::from(u8::from(!checkup.passes())))
}

/// `mutastic.yaml` in `dir`, read and checked as a run does before it starts.
fn configuration<E: Commanding>(dir: &Path) -> Result<Configuration, Failure> {
    let read = Configuration::read::<E>(dir)?;
    E::configured(&read)?;
    config::resolve_from::<E>(&read.operators, &read.operators_from)?;
    config::resolve_from::<E>(&read.gate_operators, &read.gate_operators_from)?;
    Ok(read)
}

/// The format doctor prints in: whole for a person, on a terminal or not, as it's short; an
/// agent's; or a program's. One it doesn't have is refused when typed, and is `full` when a
/// variable set for every command names it.
fn doctor_format<O>(parsed: &crate::cli::Parsed<O>) -> Result<Format, Failure> {
    let taken = |format: &Format| matches!(format, Format::Full | Format::Agent | Format::Jsonl);
    match parsed.format {
        Some(other) if !taken(&other) => Err(Code::OptionValue.with(format!(
            "doctor takes --format=full, --format=agent or --format=jsonl, not --format={}",
            other.name()
        ))),
        _ => Ok(Some(format(parsed)).filter(taken).unwrap_or(Format::Full)),
    }
}

/// `mutastic init --agents [DIR]` (decision 76): the notes on stdout and nothing else, or with
/// `--write`, written into DIR's AGENTS.md or the file named, in place of an older version's.
pub fn init<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    if !parsed.agents {
        return Err(Code::OptionValue.with(
            "init needs --agents, the notes for a coding agent's instructions:\n  mutastic init \
             --agents",
        ));
    }
    let asked = crate::init::Asked {
        dir: parsed
            .positional
            .first()
            .map_or(".", String::as_str)
            .to_string(),
        write: parsed.write.clone(),
    };
    if !Path::new(&asked.dir).is_dir() {
        return Err(Code::NoDirectory.with(format!(
            "there's no directory {} for the notes",
            untrusted::value(&asked.dir)
        )));
    }
    let version = <E as Reporting>::VERSION;
    let notes = crate::init::notes(version);
    let file = asked.file();
    let text = read_or_empty(&file)?;
    if asked.write.is_none() {
        stdout_text!("{notes}");
        stderr_text(&crate::init::how_to_write(&asked, &text, &notes));
        return Ok(ExitCode::SUCCESS);
    }
    let (changed, said) = crate::init::written(&file, &text, &notes, version);
    if let Some(changed) = changed {
        std::fs::write(&file, changed).map_err(|error| {
            crate::failure::disk(format!("couldn't write {}: {error}", file.display()))
        })?;
    }
    stdout_line!("{said}");
    let claude = file.with_file_name(crate::init::CLAUDE);
    if file
        .file_name()
        .is_some_and(|name| name == crate::init::AGENTS)
        && claude.is_file()
    {
        if let Some(said) = crate::init::claude_reads_its_own(&read_or_empty(&claude)?) {
            stderr_line!("{said}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// A file's text, or nothing when it isn't there.
fn read_or_empty(file: &Path) -> Result<String, Failure> {
    if !file.is_file() {
        return Ok(String::new());
    }
    std::fs::read_to_string(file)
        .map_err(|error| crate::failure::disk(format!("couldn't read {}: {error}", file.display())))
}

/// `text`, which ends its own last line, on stderr.
fn stderr_text(text: &str) {
    stderr_line!("{}", text.strip_suffix('\n').unwrap_or(text));
}

/// Whether a run says what to run next (decision 74): unless `MUTASTIC_HINTS=0`.
fn hints_on() -> bool {
    crate::hints::on(&crate::harness::process)
}

/// A run of every mutant: no `--since`, `--only`, `--at`, `--shard` or `--from-shards`, the run
/// a cheaper scope is offered after.
pub fn every_mutant<E: Commanding>(parsed: &Parsed<E>) -> bool {
    parsed.since.is_none()
        && !partial(parsed)
        && parsed.shard.is_none()
        && parsed.from_shards.is_none()
}

/// `fixtures/pricing`, quoted for a shell, with the build tool's arguments: the directory as a
/// command offered names it.
fn shell_word_with<E: Commanding>(given: &str) -> String {
    format!("{}{}", untrusted::shell_word(given), E::build_args())
}

/// The cheaper scope for a run in `dir`, as `--since` would read it there: none when git can't say.
fn scope<E: Commanding>(dir: &str) -> Option<crate::hints::Scope> {
    crate::hints::Scope::of(Path::new(dir), &|dir, since| E::changed_since(dir, since))
}

/// What to run next after `report` (decision 74): none with `MUTASTIC_HINTS=0`.
pub fn hints<E: Commanding>(parsed: &Parsed<E>, report: &Report<E>) -> Vec<crate::hints::Hint> {
    if !hints_on() {
        return Vec::new();
    }
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let configured = crate::cli::configured_dir::<E>(dir);
    let skipped = Configuration::read::<E>(&configured.unwrap_or_else(|| dir.into()))
        .map(|configuration| configuration.skipped_checks)
        .unwrap_or_default();
    let asked = crate::hints::Asked {
        since: parsed.since.as_deref(),
        operators: parsed.operators_given.as_deref(),
        every_mutant: every_mutant::<E>(parsed),
        words: style(parsed, false).words,
        skipped: &skipped,
    };
    crate::hints::after(asked, report, &|| scope::<E>(dir))
}

/// On GitHub Actions, an annotation on each of the first misses, on stderr so a format's own output
/// stays as it is, and the job's summary, added to the file other steps write to as well: see
/// [`report::github`].
pub fn to_github<E: Commanding>(report: &Report<E>) -> Result<(), Failure> {
    use std::io::Write as _;
    let variable = |name: &str| std::env::var(name).ok();
    if !report::github::on(variable) {
        return Ok(());
    }
    for annotation in report::github::annotations(report) {
        stderr_line!("{annotation}");
    }
    let Some(file) = report::github::summary_file(variable) else {
        return Ok(());
    };
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut summary| writeln!(summary, "{}", report::github::summary(report)))
        .map_err(|error| {
            Code::Other.with(format!(
                "couldn't write the job summary to {}: {error}",
                file.display()
            ))
        })
}

/// A baseline is pruned only under the operators it was taken under: a mutant only those make
/// would look gone under others, and be dropped.
pub fn under_the_baselines_operators<E: Commanding>(
    here: &std::path::Path,
    operators: &str,
) -> Result<(), Failure> {
    match baseline::operators(here) {
        Some(taken) if taken != operators => Err(Code::Config.with(format!(
            "the baseline was taken under operators: {taken}, and this run chooses {operators}, so \
             a mutant only the baseline's operators make would look gone: prune it under {taken}, \
             or take it again"
        ))),
        _ => Ok(()),
    }
}

/// `1 of the baseline's mutants is caught now`, `2 of the baseline's mutants are caught now`.
pub fn caught_now(count: usize) -> String {
    format!(
        "{count} of the baseline's mutants {} caught now",
        if count == 1 { "is" } else { "are" }
    )
}

/// How many of the mutants the tests catch, as people say it: `catch the only mutant`, `catch all
/// 6 mutants`, `catch 4 of the 6 mutants`.
pub fn catches(caught: usize, scored: usize) -> String {
    if scored == 1 {
        return if caught == 1 {
            "catch the only mutant".to_string()
        } else {
            "don't catch the only mutant".to_string()
        };
    }
    if caught == scored {
        format!("catch all {scored} mutants")
    } else {
        format!("catch {caught} of the {scored} mutants")
    }
}

/// What a run of some mutants, chosen by `option` (`--only` or `--at`), says of the reports
/// `--report` named, as the Java edition says it.
pub fn reports_left_out_with(option: &str) -> String {
    REPORTS_LEFT_OUT.replace("--only", option)
}

/// Whether `--report` named a report. With `--only` or `--at` none is written, and a note on
/// stderr says why, so one asked for isn't missed in silence. A note, not a failure: the run's exit
/// code is its own.
pub fn reports_named<E: Commanding>(parsed: &Parsed<E>) -> bool {
    parsed
        .reports
        .as_ref()
        .is_some_and(|named| !named.is_empty())
}

/// After a full run, how many of the baseline's mutants it found caught: they can be pruned. Not
/// under other operators than the baseline's, where a mutant only those make would look caught.
pub fn baseline_note<E: Commanding>(report: &Report<E>, operators: &str) {
    let here = std::path::Path::new(&report.project.given);
    if baseline::operators(here).is_some_and(|taken| taken != operators) {
        return;
    }
    let older = baseline::ids(here);
    let caught = baseline::caught_now(report, &older).len();
    if !older.is_empty() && caught > 0 {
        stdout_line!(
            "note: {}: `mutastic baseline --prune` drops {}",
            caught_now(caught),
            if caught == 1 { "it" } else { "them" }
        );
    }
}

/// `baseline`: every mutant no test catches, written for the package to commit; or with `--prune`,
/// the baseline's mutants the tests catch now dropped. Never rewritten whole once there, as taking
/// in new misses would hide them.
pub fn baseline_command<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let here = std::path::Path::new(dir);
    if parsed.prune != baseline::exists(here) {
        if parsed.prune {
            stderr_line!("mutastic: there's no baseline to prune: `mutastic baseline` writes one");
        } else {
            stderr_line!(
                "mutastic: there's a baseline already, in {}. `mutastic baseline --prune` drops its \
                 mutants the tests catch now; it's never rewritten to take in new misses, which \
                 would hide them",
                baseline::FILE
            );
        }
        return Ok(ExitCode::FAILURE);
    }
    if parsed.prune {
        under_the_baselines_operators::<E>(here, &parsed.operators_chosen)?;
    }
    let progress = start::<E>(parsed, false);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    let mut options = options::<E>(parsed, Vec::new());
    watching::<E>(&mut options, &project);
    // From a run split into shares, the whole run they make, running no mutant (decision 73).
    let report = match &parsed.from_shards {
        Some(shares) => {
            let shares = crate::shares::Shares::read(
                std::path::Path::new(shares),
                <E as Reporting>::VERSION,
            )?;
            let code = E::share_code(&project)?;
            E::whole_run(&shares, &project, &code, &options, &|step| {
                progress.step(step)
            })?
        }
        None => crate::engine::run(&E::default(), &project, &options, &|step| {
            progress.step(step)
        })?,
    };
    progress.finished();
    if parsed.prune {
        let caught = baseline::caught_now(&report, &baseline::ids(here));
        let dropped = baseline::prune(here, &caught).map_err(crate::failure::disk)?;
        stdout_line!(
            "mutastic: {}, and {} dropped from {}",
            caught_now(dropped),
            if dropped == 1 { "is" } else { "are" },
            baseline::FILE
        );
    } else {
        let entries = crate::baseline::entries::<E>(&report);
        // The mutants that timed out too, which a faster machine may finish uncaught (decision 85).
        let timeouts = crate::baseline::timeout_entries::<E>(&report);
        baseline::write(here, &parsed.operators_chosen, &entries, &timeouts)
            .map_err(crate::failure::disk)?;
        stdout_line!(
            "mutastic: {} no test catches {} in {}: commit it. A miss that isn't in it is new: the \
             gate holds only new misses, and next offers them first",
            crate::amounts::count(entries.len(), "mutant"),
            if entries.len() == 1 { "is" } else { "are" },
            baseline::FILE
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// `next`: the head of the queue of missed mutants, or with `--top` the first few, as the format
/// has them. While the code under test, the operators, the unsafe code mutated, the scope and
/// mutastic are as they were at the last `next`, it runs only the mutants that one left uncaught,
/// since a test written since can only catch some of them; and none when it left none. Otherwise
/// it runs every mutant, and keeps that run as `run` does, for `explain` and the next run to read.
/// A mutant proposed for ignoring waits on a person, not a test: it's counted, not queued. Exits 1
/// while something is queued, so a loop can run it until it's done.
pub fn next<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let format = format(parsed);
    let progress = start::<E>(parsed, false);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    let folder = project.mutastic_dir();
    let found = E::default().find(&project, &parsed.operators, &E::run_own(&parsed.own))?;
    let key = crate::nextrun::key(
        &E::code_under_test(&found),
        &parsed.operators,
        E::own_name(&parsed.own),
        &format!(
            "{}{}",
            parsed.since.as_deref().unwrap_or("-"),
            E::build_key(&folder)?
        ),
        &E::tool(),
    );
    let last = crate::nextrun::NextRun::read(&folder, &key);
    let report = match &last {
        Some(left) if left.uncaught.is_empty() => None,
        _ => {
            let only = last
                .as_ref()
                .map(|left| left.uncaught.iter().cloned().collect())
                .unwrap_or_default();
            Some(next_pass::<E>(parsed, &project, only, &progress)?)
        }
    };
    if let Some(report) = &report {
        let results: Vec<(&str, Status)> = report
            .results
            .iter()
            .map(|r| (report.found.mutants[r.mutant].id.as_str(), r.status))
            .collect();
        let asked = last.map_or_else(
            || results.iter().map(|(id, _)| id.to_string()).collect(),
            |left| left.uncaught,
        );
        let uncaught = crate::nextrun::left_uncaught(&asked, results);
        crate::nextrun::NextRun { key, uncaught }
            .write(&folder)
            .map_err(crate::failure::disk)?;
    }
    let proposed: std::collections::BTreeSet<String> =
        ignores::proposed(std::path::Path::new(dir))?
            .into_iter()
            .map(|entry| entry.id)
            .collect();
    let older = baseline::ids(std::path::Path::new(dir));
    // The package by its directory's name, as the Java edition names a project by its own.
    let named = project
        .workspace
        .join(&project.package_dir)
        .file_name()
        .map_or_else(
            || project.package.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
    let asked = report::next::Asked {
        proposed: &proposed,
        baseline: &older,
        project: &named,
        dir: &project.given,
        format,
        style: style(parsed, std::io::stdout().is_terminal()),
        top: parsed.top,
    };
    let (text, queued) = report::next::next(report.as_ref(), &asked);
    progress.finished();
    stdout_text!("{text}");
    Ok(if queued {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// The run `next` ranks: of `only`, or of every mutant when it's empty. A run of every mutant,
/// with no `--since`, is kept as `run` keeps one: its record, and the report files `explain` reads.
pub fn next_pass<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    only: Vec<String>,
    progress: &Progress<E>,
) -> Result<Report<E>, Failure> {
    let whole = only.is_empty();
    let mut options = options::<E>(parsed, only);
    options.suggestions = !parsed.no_suggestions;
    if let Some(since) = &parsed.since {
        options.since = Some(E::changed_since(
            std::path::Path::new(&project.given),
            since,
        )?);
    }
    // A watched test's catches are confirmed here as in `run`; `next` keeps no watch of its own.
    watching::<E>(&mut options, project);
    let mut report = crate::engine::run(&E::default(), project, &options, &|step| {
        progress.step(step)
    })?;
    progress.finished();
    if whole && report.scope.is_none() && report.built {
        let folder = project.mutastic_dir();
        report.comparison = recorded::<E>(&report, &folder)?;
        let reports: Vec<(Kind, Option<String>)> = report::files::DEFAULT
            .iter()
            .map(|(kind, path)| (*kind, path.map(str::to_string)))
            .collect();
        report.written =
            report::files::write(&report, &reports, &folder).map_err(crate::failure::disk)?;
        report.reports = listed::<E>(&report);
    }
    Ok(report)
}

/// The files `report` wrote, as `run-finished` lists them: from the directory mutastic was pointed
/// at when they're inside it, whole otherwise.
pub fn listed<E: Commanding>(report: &Report<E>) -> Vec<String> {
    let given = std::path::Path::new(&report.project.given);
    report
        .written
        .iter()
        .map(|file| crate::project::shown(given, file))
        .collect()
}

/// Keeps `report` as the last run in `folder`, with its comparison with the one before: only an
/// earlier run of the same package, in the same place, under the same operators, says anything
/// about it. A share's folder is its own, so a whole run is never compared with part of one.
pub fn recorded<E: Commanding>(
    report: &Report<E>,
    folder: &std::path::Path,
) -> Result<Option<crate::record::Comparison>, Failure> {
    let code = crate::record::code_without(
        &E::code(&report.project)?,
        &crate::run::LeftOut::names(&report.left_out),
    );
    let code =
        crate::record::code_built_with(&code, &E::build_key(&report.project.mutastic_dir())?);
    let record = crate::record::of(report, &code, &E::tool());
    let records = crate::records::RunRecords::new(folder);
    // When the last run used other operators, it's said so instead.
    let comparison = records
        .comparable_to(&record)
        .map(|previous| record.against(&previous))
        .or_else(|| under_other_operators::<E>(&records, &record));
    records.keep(&record).map_err(|error| {
        crate::failure::disk(format!(
            "couldn't keep the run's record in {}: {error}",
            folder.display()
        ))
    })?;
    keep_run_times(report, &record, folder);
    Ok(comparison)
}

/// Keeps how long `report`'s run and its tests took, for `doctor`, beside its `record`. Nothing
/// else needs them, so one that can't be kept leaves doctor waiting for a run, and the run goes on;
/// and where no test ran here, as for shares put together, there's nothing to keep.
fn keep_run_times<E: Commanding>(
    report: &Report<E>,
    record: &crate::record::RunRecord,
    folder: &Path,
) {
    let file = folder.join(crate::run_times::FILE);
    if report.test_times.is_empty() {
        let _ = std::fs::remove_file(file);
        return;
    }
    let times = crate::run_times::RunTimes {
        operators: record.operators.clone(),
        code: record.code.clone(),
        took: report.took,
        tests: report.test_times.clone(),
    };
    let _ = times.write(&file);
}

/// The last run of this package, when it used other operators than `record`'s: by the set's name,
/// `defaults`, when it was one.
pub fn under_other_operators<E: Commanding>(
    records: &crate::records::RunRecords,
    record: &crate::record::RunRecord,
) -> Option<crate::record::Comparison> {
    let last = records.latest()?;
    (record.same_project_as(&last)
        && !last.operators.is_empty()
        && last.operators != record.operators)
        .then(|| crate::record::Comparison::under_other_operators(&set_named::<E>(&last.operators)))
}

/// The named set whose operators are `ids`, `defaults`, or how many there are.
pub fn set_named<E: Commanding>(ids: &str) -> String {
    for set in ["defaults", "stronger", "extended", "all"] {
        if let Ok(mut operators) = crate::cli::operators::<E>(set) {
            operators.sort_unstable();
            if operators.join(",") == ids {
                return set.to_string();
            }
        }
    }
    format!("{} operators", ids.split(',').count())
}

/// `verify <id>...`: runs the mutants named and says what became of each. Exits 0 when every one
/// is settled, 1 when one isn't, and [`TESTS_FAIL`] when a test that caught one fails on its own.
pub fn verify<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let (only, taken) = verify_ids(&parsed.positional);
    if only.is_empty() {
        return Err(Code::NeedsId.with(id_first("verify", None)));
    }
    let dir = parsed.positional.get(taken).map_or(".", String::as_str);
    let progress = start::<E>(parsed, false);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    let mut options = options::<E>(parsed, only.clone());
    // A watched test's catches are confirmed here too, so `verify` never passes on a lucky one.
    watching::<E>(&mut options, &project);
    let report = crate::engine::run(&E::default(), &project, &options, &|step| {
        progress.step(step)
    })?;
    progress.finished();
    let (said, settled) = crate::verify::verified(&report, &only);
    stdout_text!("{said}");
    stdout_text!("{}", report::unmatched_lines(&report));
    if !report.failing_alone().is_empty() {
        stdout_text!("{}", report::failing_alone(&report));
        return Ok(ExitCode::from(TESTS_FAIL));
    }
    Ok(if settled {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// `explain <id>`: runs the mutant, then shows its card, or what became of it, and what's known of
/// it, with how the last full run went. It explains; it doesn't judge, so it exits 0.
pub fn explain<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let Some(id) = parsed.positional.first() else {
        return Err(Code::NeedsId.with(id_first("explain", None)));
    };
    if let Some(other) = parsed
        .format
        .filter(|format| !matches!(format, Format::Full | Format::Jsonl))
    {
        return Err(Code::OptionValue.with(format!(
            "explain takes --format=full or --format=jsonl, not --format={}",
            other.name()
        )));
    }
    let dir = parsed.positional.get(1).map_or(".", String::as_str);
    let progress = start::<E>(parsed, false);
    let project = E::default().read(dir)?;
    progress.package(&project.package);
    let mut options = options::<E>(parsed, vec![id.clone()]);
    options.suggestions = !parsed.no_suggestions;
    watching::<E>(&mut options, &project);
    let report = crate::engine::run(&E::default(), &project, &options, &|step| {
        progress.step(step)
    })?;
    progress.finished();
    // A twin didn't run: the mutant it's the same as ran for it, and is what there is to explain.
    let runs = report
        .found
        .mutants
        .iter()
        .find(|mutant| &mutant.id == id)
        .and_then(crate::sites::partner_of)
        .map(str::to_string);
    let explained = runs.as_deref().unwrap_or(id);
    let last = report::last_run(&project.mutastic_dir().join("mutation.json"), explained);
    if let (Some(runs), false) = (&runs, parsed.format == Some(Format::Jsonl)) {
        stdout_line!(
            "mutastic: {id} is the same as {runs}, which runs for it: what follows is that one's"
        );
    }
    let shown = if parsed.format == Some(Format::Jsonl) {
        report::explained_jsonl(&report, last)
    } else {
        report::explained(
            &report,
            last,
            style(parsed, std::io::stdout().is_terminal()),
        )
    };
    stdout_text!("{shown}");
    Ok(ExitCode::SUCCESS)
}

/// The rest of an ignore's command line after `ignore`: its id, its directory as given, a reason to
/// fill in, and its other options, as the Java edition writes it.
pub fn with_reason<E: Commanding>(id: &str, parsed: &Parsed<E>) -> String {
    let mut words = vec![shell(id)];
    words.extend(parsed.positional.iter().skip(1).map(|word| shell(word)));
    words.push("--reason=\"<why>\"".to_string());
    if !parsed.kind.is_empty() {
        words.push(format!("--as={}", parsed.kind));
    }
    if parsed.propose {
        words.push("--propose".to_string());
    }
    words.join(" ")
}

/// `ignore`: records a decision not to test a mutant in `.mutastic/ignores.yaml`, with the line it's
/// on and the reason; proposes one, in `.mutastic/proposals.yaml`, for a person to accept; accepts
/// a proposal; removes one; or removes those that no longer hold. Runs no tests, and says how to
/// undo what it did, in the Java edition's words.
pub fn ignore<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let Some(id) = parsed.positional.first().filter(|_| !parsed.prune).cloned() else {
        if parsed.prune {
            let dir = parsed.positional.first().map_or(".", String::as_str);
            return prune::<E>(dir);
        }
        return Err(Code::NeedsId.with(id_first("ignore", None)));
    };
    let dir = parsed
        .positional
        .get(1)
        .map_or(".", String::as_str)
        .to_string();
    let here = std::path::Path::new(&dir);
    // The directory goes after the words only when it isn't where mutastic runs, as in the Java
    // edition.
    let after = if crate::report::files::is_here(here) {
        String::new()
    } else {
        format!(" {}", tastic_output::untrusted::shell_word(&dir))
    };
    let command = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|word| shell(word)).collect();
        format!("mutastic ignore {}{after}{}", words.join(" "), E::ending())
    };
    if parsed.accept {
        return accept::<E>(&id, here, &command);
    }
    if parsed.remove {
        return remove::<E>(&id, here, &command);
    }
    let Some(reason) = parsed
        .reason
        .clone()
        .filter(|reason| !reason.trim().is_empty())
    else {
        return Err(Code::NeedsId.with(format!(
            "ignore needs a reason, for whoever reviews it:\n  mutastic ignore {}",
            with_reason::<E>(&id, parsed)
        )));
    };
    if parsed.propose {
        argued(&reason, &parsed.kind)?;
    }
    let project = E::default().read(&dir)?;
    let found = E::default().find_all(&project)?;
    let Some(index) = found.mutants.iter().position(|m| m.id == id) else {
        return Err(crate::engine::not_a_mutant(
            &id,
            &project.package,
            &dir,
            &found,
        ));
    };
    // A decision on a twin is the mutant's that runs for it, so it holds where that one runs.
    let (id, index) = match crate::sites::partner_of(&found.mutants[index])
        .and_then(|partner| found.mutants.iter().position(|m| m.id == partner))
    {
        Some(runs) => {
            stdout_line!(
                "mutastic: {id} is the same as {}, which runs for it: the decision is recorded for that one",
                found.mutants[runs].id
            );
            (found.mutants[runs].id.clone(), runs)
        }
        None => (id, index),
    };
    let mutant = &found.mutants[index];
    if let Some(skipped) = &mutant.skipped {
        stdout_line!(
            "mutastic: {id} doesn't run anyway ({}): nothing to ignore",
            untrusted::value(skipped)
        );
        return Ok(ExitCode::SUCCESS);
    }
    let function = &found.functions[mutant.function];
    let entry = ignores::Entry {
        id: id.clone(),
        at: format!("{}, line {}", function.path, mutant.line),
        change: crate::words::advise::<E::Idioms>(mutant, &function.name, &Default::default(), &[])
            .change,
        code: crate::engine::source_line(&found, index).trim().to_string(),
        reason: reason.clone(),
        kind: parsed.kind.clone(),
    };
    let proposals: Vec<ignores::Entry> = ignores::proposed(here)?
        .into_iter()
        .filter(|existing| existing.id != id)
        .collect();
    if parsed.propose {
        let mut proposals = proposals;
        proposals.push(entry);
        ignores::propose(here, &proposals)?;
        stdout_line!(
            "mutastic: {id} is proposed for ignoring: {}\n  recorded in {}: it counts as missed until a person accepts it\n  to accept: {}\n  to withdraw: {}",
            untrusted::value(&reason),
            from_here(here, ignores::PROPOSALS),
            command(&["--accept", &id]),
            command(&["--remove", &id])
        );
        return Ok(ExitCode::SUCCESS);
    }
    let mut entries: Vec<ignores::Entry> = ignores::read(here)?
        .into_iter()
        .filter(|existing| existing.id != id)
        .collect();
    entries.push(entry);
    ignores::write(here, &entries)?;
    // Decided now: a proposal for it is settled.
    ignores::propose(here, &proposals)?;
    stdout_line!(
        "mutastic: {id} is ignored: {}\n  recorded in {}: commit it, as a decision to review\n  to undo: {}",
        untrusted::value(&reason),
        from_here(here, ignores::FILE),
        command(&["--remove", &id])
    );
    Ok(ExitCode::SUCCESS)
}

/// A proposal's reason, which a person checks in place of a test: filled in, and for a mutant said
/// to be equivalent or unreachable, saying why its case can't happen, as the Java edition asks.
pub fn argued(reason: &str, kind: &str) -> Result<(), Failure> {
    if reason.contains("<case>") || reason.contains("<why>") {
        return Err(Code::OptionValue.with(
            "the reason still has the template's <case> or <why>: fill them in, as \
             --reason=\"Differs only when count is negative. That can't happen because count is a \
             length.\"",
        ));
    }
    let because = reason
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("because"));
    if ["equivalent", "unreachable"].contains(&kind) && !because {
        return Err(Code::OptionValue.with(format!(
            "a proposal that a mutant is {kind} needs a reason a person can check: the one case \
             where it differs, and why that can't happen, with a because: --reason=\"{}\"",
            crate::report::REASON
        )));
    }
    Ok(())
}

/// A proposal accepted: it moves into the ignores, with its reason and sort as proposed.
pub fn accept<E: Commanding>(
    id: &str,
    here: &std::path::Path,
    command: &dyn Fn(&[&str]) -> String,
) -> Result<ExitCode, Failure> {
    let proposals = ignores::proposed(here)?;
    let Some(proposal) = proposals.iter().find(|entry| entry.id == id).cloned() else {
        stderr_line!(
            "mutastic: {id} isn't proposed in {}: nothing to accept{}",
            from_here(here, ignores::PROPOSALS),
            close_id::<E>(id, &proposals, "--accept", command)
        );
        return Ok(ExitCode::FAILURE);
    };
    let mut entries: Vec<ignores::Entry> = ignores::read(here)?
        .into_iter()
        .filter(|existing| existing.id != id)
        .collect();
    entries.push(proposal.clone());
    ignores::write(here, &entries)?;
    let left: Vec<ignores::Entry> = proposals.into_iter().filter(|e| e.id != id).collect();
    ignores::propose(here, &left)?;
    stdout_line!(
        "mutastic: {id} is ignored, as proposed: {}\n  recorded in {}: commit it, as a decision to review\n  to undo: {}",
        untrusted::value(&proposal.reason),
        from_here(here, ignores::FILE),
        command(&["--remove", id])
    );
    Ok(ExitCode::SUCCESS)
}

/// An ignore taken back, or a proposal withdrawn.
pub fn remove<E: Commanding>(
    id: &str,
    here: &std::path::Path,
    command: &dyn Fn(&[&str]) -> String,
) -> Result<ExitCode, Failure> {
    let entries = ignores::read(here)?;
    let again = |entry: &ignores::Entry, propose: bool| {
        let reason = format!("--reason={}", entry.reason);
        let kind = format!("--as={}", entry.kind);
        let mut words = vec![entry.id.as_str()];
        if propose {
            words.push("--propose");
        }
        words.push(&reason);
        if !entry.kind.is_empty() {
            words.push(&kind);
        }
        command(&words)
    };
    if let Some(removed) = entries.iter().find(|entry| entry.id == id) {
        let kept: Vec<ignores::Entry> = entries.iter().filter(|e| e.id != id).cloned().collect();
        ignores::write(here, &kept)?;
        stdout_line!(
            "mutastic: {id} is no longer ignored: it runs again\n  removed from {}\n  to undo: {}",
            from_here(here, ignores::FILE),
            again(removed, false)
        );
        return Ok(ExitCode::SUCCESS);
    }
    let proposals = ignores::proposed(here)?;
    if let Some(proposal) = proposals.iter().find(|entry| entry.id == id) {
        let left: Vec<ignores::Entry> = proposals.iter().filter(|e| e.id != id).cloned().collect();
        ignores::propose(here, &left)?;
        stdout_line!(
            "mutastic: {id} is no longer proposed\n  removed from {}\n  to undo: {}",
            from_here(here, ignores::PROPOSALS),
            again(proposal, true)
        );
        return Ok(ExitCode::SUCCESS);
    }
    stderr_line!(
        "mutastic: {id} isn't ignored in {}: nothing to remove{}",
        from_here(here, ignores::FILE),
        close_id::<E>(id, &entries, "--remove", command)
    );
    Ok(ExitCode::FAILURE)
}

/// The one id among `entries` a slip away from `id`, said with the command for it, as the Java
/// edition says it: never acted on.
pub fn close_id<E: Commanding>(
    id: &str,
    entries: &[ignores::Entry],
    action: &str,
    command: &dyn Fn(&[&str]) -> String,
) -> String {
    crate::similar::closest_within(id, entries.iter().map(|entry| entry.id.as_str()), 1).map_or(
        String::new(),
        |close| {
            format!(
                ". There's one called {close}:\n  {}",
                command(&[action, close])
            )
        },
    )
}

/// A file of `dir`'s, as the person would type it from where mutastic runs: `.mutastic/ignores.yaml`
/// there, `fixtures/pricing/.mutastic/ignores.yaml` from above it.
pub fn from_here(dir: &std::path::Path, file: &str) -> String {
    crate::report::files::from_here(&dir.join(file))
}

/// `ignore --prune`: takes away every ignore whose line has changed since it was made.
pub fn prune<E: Commanding>(dir: &str) -> Result<ExitCode, Failure> {
    let here = std::path::Path::new(dir);
    let project = E::default().read(dir)?;
    let found = E::default().find_all(&project)?;
    let entries = ignores::read(here)?;
    let holds = |entry: &ignores::Entry| {
        found
            .mutants
            .iter()
            .position(|m| m.id == entry.id)
            .is_some_and(|index| entry.holds_for(&crate::engine::source_line(&found, index)))
    };
    let (kept, stale): (Vec<ignores::Entry>, Vec<ignores::Entry>) =
        entries.into_iter().partition(holds);
    if stale.is_empty() {
        stdout_line!("mutastic: every ignore still holds: nothing to remove");
        return Ok(ExitCode::SUCCESS);
    }
    ignores::write(here, &kept)?;
    let mut ids: Vec<String> = stale
        .iter()
        .map(|entry| untrusted::value(&entry.id))
        .collect();
    ids.sort();
    stdout_line!(
        "mutastic: removed {} ignore{} that no longer {}: {}\n  from {}\n  to undo: git checkout -- {}",
        stale.len(),
        if stale.len() == 1 { "" } else { "s" },
        if stale.len() == 1 { "holds" } else { "hold" },
        ids.join(", "),
        from_here(here, ignores::FILE),
        tastic_output::untrusted::shell_word(&from_here(here, ignores::FILE))
    );
    Ok(ExitCode::SUCCESS)
}
