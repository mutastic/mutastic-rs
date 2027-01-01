//! An edition's command line, read the same way in every edition: the options a command takes, as
//! the edition declares them ([`Declaring`]), each checked as its option takes it ([`parse`]); the
//! words that aren't options ([`arguments`]); the variables that stand in for options
//! ([`environment`]); the directory the command runs in, checked before anything runs there
//! ([`locate`]); and `mutastic.yaml`, read from the project's directory ([`configure`]).
//! [`prepare`] does them all in order, so every edition's options, errors, corrections and `--help`
//! ([`help`]) are one product's. A mistake is answered in the person's own words ([`mistyped`]).
//!
//! What only an edition knows it gives through [`Parsing`]: its default operators, its own options,
//! how it finds the project a directory is in, and what it reads of `mutastic.yaml` besides.

#![expect(
    clippy::disallowed_methods,
    reason = "reads the variables that stand in for options: the format, the colour, the agent"
)]

pub mod environment;
pub mod help;
pub mod mistyped;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use tastic_output::untrusted;

use crate::at::At;
use crate::commands::{self, Command, Declaring};
use crate::config::{self, Configuration, Configuring, ExcludedTest, Rule};
use crate::failure::{Code, Failure};
use crate::progress::Shown;
use crate::report::files::Kind;
use crate::report::{Format, Labels, Reporting, Style, Vocabulary};
use crate::run::Catches;
use crate::shares::Shard;

/// What an edition gives the command line besides its declarations and configuration.
pub trait Parsing: Declaring + Configuring + Reporting {
    /// The operators a run uses unless `--operators` or `mutastic.yaml` chooses: `defaults`.
    const DEFAULTS: &'static [&'static str];
    /// What `--at` takes, for its errors, with an example in the edition's paths:
    /// `--at takes a source file and a line, as --at=src/lib.rs:17, …`.
    const AT_TAKES: &'static str;
    /// The commands the edition takes for its own work that aren't declared, each with the words
    /// it takes, as an error about them shows them: the Rust edition's `build`, which measures the
    /// build.
    const UNDECLARED: &'static [(&'static str, &'static str)];

    /// What only the edition's own options set: the Rust edition's `--unsafe`.
    type Own: Clone + Default;

    /// Sets the edition's own option `name` to `value` (empty for a flag), checked as that option
    /// takes it: `None` for a name that isn't one of its own, else whether the value is taken.
    fn own(own: &mut Self::Own, name: &str, value: &str) -> Option<Result<(), String>>;

    /// Whether `command` takes `--name` without its being declared: every command's `--help`
    /// aside, an option only the edition's own work uses.
    fn internal(command: &str, name: &str) -> bool;

    /// The directory `typed` names as `command` runs in it, with `at`, `--at`'s files, which can
    /// pick a project of several: `typed` itself, the project that holds it, or the one it names,
    /// with what to say when it isn't the one typed. A directory with no project is a [`Failure`]
    /// that offers the commands to run instead, each `before` (the command and its words before
    /// the directory), the directory and `options`.
    fn located(
        command: &str,
        typed: &str,
        at: &[At],
        before: &str,
        options: &[String],
    ) -> Result<Located, Failure>;

    /// What the edition takes from `mutastic.yaml` besides what the core reads: the Rust edition's
    /// rules files and the build's arguments.
    fn configured(config: &Configuration) -> Result<(), Failure>;

    /// The directory of the project `given` names, from which `mutastic.yaml` is looked for: `None`
    /// where there's no project, and the search starts at `given`.
    fn project_dir(given: &str) -> Option<PathBuf>;
}

/// The directory a command runs in, and what to say when it isn't the one typed.
#[derive(Debug, PartialEq, Eq)]
pub struct Located {
    /// The directory the command runs in.
    pub dir: String,
    /// What to say when it isn't the one typed: `None` when it is.
    pub note: Option<String>,
}

/// A command's options and words, as read from its line, with what `mutastic.yaml` adds once it's
/// read. `O` is what the edition's own options set ([`Parsing::Own`]).
#[derive(Clone)]
pub struct Parsed<O> {
    /// The words that aren't options, in the order typed: ids, `gate`'s action and the directory.
    pub positional: Vec<String>,
    /// `--only`: the ids of the mutants to run, split at commas.
    pub only: Vec<String>,
    /// `--at`: the lines of source files whose mutants run, or are listed, as typed.
    pub at: Vec<At>,
    /// `--format`: how the report is printed, `None` when it isn't given.
    pub format: Option<Format>,
    /// The score a run must reach, as a percentage: `--threshold`'s, else 80.
    pub threshold: f64,
    /// `--threshold`'s value when it was given, which a `--fail-on-new` run holds too (decision
    /// 72).
    pub given_threshold: Option<u32>,
    /// The operators the run uses, by name.
    pub operators: Vec<&'static str>,
    /// `--workers`: how many mutants run side by side, [`default_workers`] unless given.
    pub workers: usize,
    /// `--progress`: how the run's progress shows, `None` for `auto`.
    pub progress: Option<Shown>,
    /// `--vocabulary`: the words for a mutant's fate, `MUTASTIC_VOCABULARY`'s unless given.
    pub vocabulary: Option<Vocabulary>,
    /// `--color` and `--hyperlinks`: `None` is `auto`, `Some(true)` `always`, `Some(false)` `never`.
    pub color: Option<bool>,
    /// `--hyperlinks`: whether file links are written, `None` for `auto`.
    pub hyperlinks: Option<bool>,
    /// The report files to write, from `--report`: `None` for the defaults.
    pub reports: Option<Vec<(Kind, Option<String>)>>,
    /// `ignore`'s: why, what sort of decision (`--as`), and what to do with it.
    pub reason: Option<String>,
    /// `--as`: what sort of decision the ignore is, empty when it isn't given.
    pub kind: String,
    /// `--propose`: the ignore is recorded as a proposal, for a person to accept.
    pub propose: bool,
    /// `--accept`: the mutant's proposed ignore is accepted.
    pub accept: bool,
    /// `--remove`: the mutant's ignore is taken back, or its proposal withdrawn.
    pub remove: bool,
    /// `--prune`: `ignore` removes the ignores that no longer hold; `baseline` drops its mutants
    /// the tests catch now.
    pub prune: bool,
    /// `--since`: the commit the change is measured from, `""` for the default branch.
    pub since: Option<String>,
    /// `--operators`, as given, which replaces `mutastic.yaml`'s `operators:`.
    pub operators_given: Option<String>,
    /// The operators the run chose, as it chose them, `stronger`: `--operators`, else
    /// `mutastic.yaml`'s, else the defaults. A baseline keeps them.
    pub operators_chosen: String,
    /// The operators a run would choose without `--operators`: `mutastic.yaml`'s, else the
    /// defaults. The gate's open tells the agent to run with `--operators` when its set isn't these.
    pub run_operators: Vec<&'static str>,
    /// `mutastic.yaml`'s `gate:` `operators:`, as written, each with where: the gate's set unless
    /// `--operators` chose.
    pub gate_configured: Vec<String>,
    /// Where each of `gate_configured` is written, `mutastic.yaml line 4`.
    pub gate_configured_from: Vec<String>,
    /// `mutastic.yaml`'s rules, once read.
    pub rules: Vec<Rule>,
    /// `gate`'s: `--help` for a subcommand, `--hook=claude`, and `--tries`.
    pub help: bool,
    /// `--hook`: `claude` when the gate runs as the agent's hook, else empty.
    pub hook: String,
    /// `--tries`: how many times a hooked gate sends the agent back before it's over to a person; 3
    /// unless given.
    pub tries: usize,
    /// `--no-suggestions`: no test is looked for, so none of the project's code runs outside its
    /// tests.
    pub no_suggestions: bool,
    /// `--force-coverage`: the build and the coverage pass run even with no mutant to run.
    pub force_coverage: bool,
    /// `--confirm-catches` and `--kill-matrix`: how a caught mutant's tests run.
    pub catches: Catches,
    /// `--exclude-tests`: the tests the run leaves out, as given.
    pub exclude_tests: Vec<String>,
    /// mutastic.yaml's `exclude-tests:`: the tests every run leaves out, each with its reason.
    pub configured_tests: Vec<ExcludedTest>,
    /// mutastic.yaml's `timeout-ceiling:`.
    pub timeout_ceiling: Option<std::time::Duration>,
    /// `--each-mutant`: a card for every missed mutant, not one for each line's.
    pub each_mutant: bool,
    /// `--shard`: the share of the mutants this run runs.
    pub shard: Option<Shard>,
    /// `--from-shards`: the directory of the shares this run is made of.
    pub from_shards: Option<String>,
    /// `--top`: how many of `next`'s queue to show.
    pub top: usize,
    /// `--fail-on-new`: the run passes on the misses the baseline doesn't hold, not its score.
    pub fail_on_new: bool,
    /// `mutants --estimate`: measure the tests first, and estimate what each set would take.
    pub estimate: bool,
    /// `init --agents`: the notes for a coding agent's instructions.
    pub agents: bool,
    /// `init --write`: `Some("")` for DIR's AGENTS.md, else the file named; `None` to print only.
    pub write: Option<String>,
    /// What the edition's own options set.
    pub own: O,
}

impl<O: Default> Parsed<O> {
    /// A command line with no options: each as it is unless given, with `defaults` the edition's.
    pub fn new(defaults: &[&'static str]) -> Parsed<O> {
        Parsed {
            positional: Vec::new(),
            only: Vec::new(),
            at: Vec::new(),
            format: None,
            vocabulary: None,
            color: None,
            hyperlinks: None,
            threshold: 80.0,
            given_threshold: None,
            operators: defaults.to_vec(),
            workers: default_workers(),
            progress: None,
            reports: None,
            reason: None,
            kind: String::new(),
            propose: false,
            accept: false,
            remove: false,
            prune: false,
            since: None,
            operators_given: None,
            operators_chosen: "defaults".to_string(),
            run_operators: defaults.to_vec(),
            gate_configured: Vec::new(),
            gate_configured_from: Vec::new(),
            rules: Vec::new(),
            help: false,
            hook: String::new(),
            tries: 3,
            no_suggestions: false,
            force_coverage: false,
            catches: Catches::default(),
            exclude_tests: Vec::new(),
            configured_tests: Vec::new(),
            timeout_ceiling: None,
            each_mutant: false,
            shard: None,
            from_shards: None,
            top: 1,
            fail_on_new: false,
            estimate: false,
            agents: false,
            write: None,
            own: O::default(),
        }
    }
}

/// How many mutants run side by side unless `--workers` says: half the cores, at most 4, as the
/// Java edition's workers.
pub fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map(|cores| (cores.get() / 2).clamp(1, 4))
        .unwrap_or(1)
}

/// What the command line asks for, once it's read and checked.
pub enum Prepared<O> {
    /// No command at all: the general help, for stderr, as mutastic exits 2.
    Usage(String),
    /// `--help`, or `help`: for stdout.
    Help(String),
    /// A hook in a directory with no project the edition reads: nothing to gate, nothing to say.
    Quiet,
    /// The command, `args[0]`, to run with these options and words.
    Ready(Box<Parsed<O>>),
}

/// `args`, the command first, as [`joined`] has them, read and checked before anything runs: the
/// help when it's asked for, the command, its options and words, the variables that stand in for
/// options, the directory it runs in, and `mutastic.yaml`. `say` puts a note on stderr, as one is
/// made: the directory run in, when it isn't the one typed.
pub fn prepare<D: Parsing>(
    args: &[String],
    say: &dyn Fn(&str),
) -> Result<Prepared<D::Own>, Failure> {
    // With nothing to do, where to start goes where errors go: stdout holds only results
    // (decision 77).
    let Some(command) = args.first() else {
        return Ok(Prepared::Usage(help::start_here::<D>(D::VERSION)));
    };
    if let Some(help) = help_asked::<D>(args)? {
        return Ok(Prepared::Help(help));
    }
    let undeclared = D::UNDECLARED.iter().any(|(name, _)| name == command);
    if !D::WORDS.contains(&command.as_str())
        && !undeclared
        && !matches!(command.as_str(), "--version" | "-V")
    {
        return Err(Code::UnknownCommand.with(mistyped::command::<D>(args)));
    }
    let mut parsed = parse::<D>(command, &args[1..])?;
    arguments::<D>(command, &parsed)?;
    if let Some(declared) = declared::<D>(command, &args[1..]) {
        let given = |option: &str| {
            let typed = format!("--{option}=");
            args.iter().any(|arg| arg.starts_with(&typed))
        };
        environment::check::<D>(declared.name, given, |name| std::env::var(name).ok())?;
    }
    match locate::<D>(command, args, &mut parsed) {
        Ok(Some(note)) => say(&note),
        Ok(None) => {}
        // A hook runs in whatever project the agent is in: where the edition reads no project,
        // there's nothing to gate, and it says nothing.
        Err(_) if command == "gate" && !parsed.hook.is_empty() => return Ok(Prepared::Quiet),
        Err(error) => return Err(error),
    }
    if reads_configuration::<D>(command) {
        configure::<D>(command, &mut parsed)?;
    }
    Ok(Prepared::Ready(Box::new(parsed)))
}

/// Whether `command` reads `mutastic.yaml`: each the edition declares but `help`; `init`,
/// which reads no project; and `doctor`, which says what's wrong with one that doesn't read.
fn reads_configuration<D: Declaring>(command: &str) -> bool {
    D::WORDS.contains(&command) && !matches!(command, "help" | "init" | "doctor")
}

/// The line with each value given after a space joined to its option, `--format agent` as
/// `--format=agent`, for an option that must take a value, as the Java edition has taken it since
/// 1.0 (decision 1). Only an optional value, `--since`, needs its `=`, as the word after it may be
/// the directory. Joined first, so every reader of the line, from the edition's choice to the
/// directory an error names, sees one form.
pub fn joined<D: Declaring>(args: Vec<String>) -> Vec<String> {
    let mut line = Vec::with_capacity(args.len());
    let mut words = args.into_iter().peekable();
    while let Some(word) = words.next() {
        let takes_value = word
            .strip_prefix("--")
            .and_then(commands::option::<D>)
            .is_some_and(|option| {
                matches!(
                    option.kind,
                    commands::Kind::Value | commands::Kind::Repeated
                )
            });
        match words.next_if(|next| takes_value && !next.starts_with('-')) {
            Some(value) => line.push(format!("{word}={value}")),
            None => line.push(word),
        }
    }
    line
}

/// The `--format` the line asks for, when it's one the edition takes, else `MUTASTIC_FORMAT`.
fn format_asked(args: &[String]) -> Option<String> {
    args.iter()
        .rev()
        .find_map(|arg| arg.strip_prefix("--format="))
        .filter(|format| Format::parse(format).is_some())
        .map(str::to_string)
        .or_else(|| std::env::var("MUTASTIC_FORMAT").ok())
}

/// Whether the output is the agent format, as [`streams_events`] reads it from the line alone.
pub fn agent_format(args: &[String]) -> bool {
    match format_asked(args).as_deref() {
        Some(format) => format == "agent",
        None => crate::harness::agent_format(&crate::harness::process),
    }
}

/// Plain text, with file links when `--hyperlinks` (the last one given) or the terminal says so, as
/// the Java edition decides it: read from the line alone, as a failure can come from parsing it.
pub fn linked(args: &[String]) -> Style {
    let dumb = std::env::var("TERM").is_ok_and(|term| term == "dumb");
    let links = match args
        .iter()
        .rev()
        .find_map(|arg| arg.strip_prefix("--hyperlinks="))
    {
        Some("always") => true,
        Some("never") => false,
        _ => std::io::stdout().is_terminal() && !dumb,
    };
    Style {
        links,
        ..Style::default()
    }
}

/// Whether the command line, or the environment, asks for the agent or jsonl format, which end in
/// an event when mutastic can't run.
pub fn streams_events(args: &[String]) -> bool {
    // A --format value mutastic doesn't take is the failure itself: the stream it ends is the one
    // the environment asks for.
    match format_asked(args).as_deref() {
        Some(format) => matches!(format, "agent" | "jsonl"),
        None => crate::harness::agent_format(&crate::harness::process),
    }
}

/// The directory the command was run on, as typed: its last word that isn't an option, a mutant's
/// id or the command's own, or `.`.
pub fn directory_typed(args: &[String]) -> String {
    args.iter()
        .skip(1)
        .rfind(|word| {
            !word.starts_with('-')
                && !ids(word).all(|id| is_mutant_id(&id))
                && !(args[0] == "gate" && GATE_ACTIONS.contains(&word.as_str()))
        })
        .cloned()
        .unwrap_or_else(|| ".".to_string())
}

/// What `gate` does: `gate open`, `gate check` and `gate close`.
pub const GATE_ACTIONS: [&str; 3] = ["open", "check", "close"];

/// The command as it's declared: `gate open` for `gate` and its action. `None` for one that isn't,
/// such as `--help`, or `gate` with an action it doesn't have, which is an error of its own.
pub fn declared<D: Declaring>(command: &str, args: &[String]) -> Option<&'static Command> {
    if command == "gate" {
        let action = args.iter().find(|arg| !arg.starts_with("--"))?;
        return commands::command::<D>(&format!("gate {action}"));
    }
    commands::command::<D>(command)
}

/// `command`'s options and words. An option is taken only as the edition declares it, on the
/// commands it names there, so what the docs say a command takes is what it takes.
pub fn parse<D: Parsing>(command: &str, args: &[String]) -> Result<Parsed<D::Own>, Failure> {
    let declared = declared::<D>(command, args);
    let mut parsed = Parsed::new(D::DEFAULTS);
    // The line as typed, the command first, for an error to give back with one word changed.
    let line: Vec<String> = std::iter::once(command.to_string())
        .chain(args.iter().cloned())
        .collect();
    for (index, arg) in args.iter().enumerate() {
        let at = index + 1;
        let Some(option) = arg.strip_prefix("--") else {
            if arg == "-h" {
                parsed.help = true;
                continue;
            }
            if arg.len() > 1 && arg.starts_with('-') {
                return Err(Code::UnknownOption.with(short_option(command, arg)));
            }
            parsed.positional.push(arg.clone());
            continue;
        };
        let (name, value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (option, None),
        };
        // `--help` is every command's, and the edition's own work may take others.
        let internal = name == "help" || D::internal(command, name);
        if !internal {
            let Some(declared_option) = commands::option::<D>(name) else {
                return Err(Code::UnknownOption
                    .with(mistyped::option::<D>(declared, &line, at, name, value)));
            };
            commands::accepts::<D>(declared, name, value)?;
            if value.is_none() {
                if let Some(error) = mistyped::value::<D>(declared_option, &line, at) {
                    return Err(Code::OptionValue.with(error));
                }
            }
            if let Some(value) = value {
                let kind = value.split_once(':').map_or(value, |(kind, _)| kind);
                let chosen = if name == "report" { kind } else { value };
                if !declared_option.choices.is_empty() && !declared_option.choices.contains(&chosen)
                {
                    return Err(Code::OptionValue.with(mistyped::choice::<D>(
                        declared_option,
                        &line,
                        at,
                        chosen,
                    )));
                }
            }
        }
        let value = value.unwrap_or("");
        match name {
            "from-shards" if value.is_empty() => {
                return Err(Code::Shards
                    .with("--from-shards needs the shares' directory: --from-shards=DIR"))
            }
            "shard" => parsed.shard = Some(Shard::parse(value)?),
            _ => {
                let known = set::<D>(&mut parsed, name, value)
                    .map_err(|error| Code::OptionValue.with(error))?;
                if !known {
                    return Err(Code::UnknownOption
                        .with(mistyped::option::<D>(declared, &line, at, name, None)));
                }
            }
        }
    }
    Ok(parsed)
}

/// Sets option `name` to `value` (empty for a flag), checked as that option takes it; false for
/// a name no option has. Every error is a value the option doesn't take.
fn set<D: Parsing>(parsed: &mut Parsed<D::Own>, name: &str, value: &str) -> Result<bool, String> {
    match name {
        "only" => {
            if value.trim().is_empty() {
                return Err("--only needs a mutant's id: --only=ID, as a card shows it".into());
            }
            if value.split(',').any(|id| id.trim().is_empty()) {
                return Err(format!(
                    "--only={value} has an empty id between its commas: --only=ID,ID"
                ));
            }
            parsed.only.extend(ids(value))
        }
        "at" => parsed.at.extend(crate::at::parse(value, D::AT_TAKES)?),
        "format" => {
            parsed.format = Some(Format::parse(value).ok_or_else(|| {
                mistyped::not_one_of(
                    "--format",
                    value,
                    &["full", "brief", "concise", "grouped", "agent", "jsonl"],
                )
            })?)
        }
        "threshold" => {
            let given = whole("--threshold", value, 0, 100)?;
            parsed.threshold = f64::from(given);
            parsed.given_threshold = Some(given);
        }
        "workers" => {
            parsed.workers = match value.parse::<usize>() {
                Ok(0) => return Err("--workers is at least 1, not 0".into()),
                Ok(workers) => workers,
                Err(_) => return Err(format!("--workers needs a whole number, not {value}")),
            }
        }
        "operators" => {
            // Given again, it adds, as `--report` does: `--operators=stronger --operators=-stream`.
            let given = match parsed.operators_given.take() {
                Some(earlier) => format!("{earlier},{value}"),
                None => value.to_string(),
            };
            // A name only a rules file has is checked once the rules files are read.
            if let Ok(chosen) = operators::<D>(&given) {
                parsed.operators = chosen;
            }
            parsed.operators_given = Some(given);
        }
        "reason" => parsed.reason = Some(value.to_string()),
        "as" => {
            if !crate::ignores::KINDS.contains(&value) {
                return Err(mistyped::not_one_of("--as", value, crate::ignores::KINDS));
            }
            parsed.kind = value.to_string()
        }
        "propose" => parsed.propose = true,
        "accept" => parsed.accept = true,
        "remove" => parsed.remove = true,
        "prune" => parsed.prune = true,
        "fail-on-new" => parsed.fail_on_new = true,
        "estimate" => parsed.estimate = true,
        "agents" => parsed.agents = true,
        "write" => parsed.write = Some(value.to_string()),
        "since" => parsed.since = Some(value.to_string()),
        "help" => parsed.help = true,
        "no-suggestions" => parsed.no_suggestions = true,
        "force-coverage" => parsed.force_coverage = true,
        "confirm-catches" => parsed.catches.confirm = true,
        "kill-matrix" => parsed.catches.every = true,
        "each-mutant" => parsed.each_mutant = true,
        // `--exclude-tests=tests::races,ports`: split at commas, as the Java edition takes them.
        "exclude-tests" => parsed.exclude_tests.extend(
            value
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string),
        ),
        "from-shards" => parsed.from_shards = Some(value.to_string()),
        "hook" => {
            if value != "claude" {
                return Err(mistyped::not_one_of("--hook", value, &["claude"]));
            }
            parsed.hook = value.to_string();
        }
        "top" => {
            let most = u32::try_from(crate::report::next::MOST).unwrap_or(u32::MAX);
            parsed.top = whole("--top", value, 1, most)? as usize
        }
        "tries" => parsed.tries = whole("--tries", value, 1, 100)? as usize,
        "report" => {
            let reports = parsed.reports.get_or_insert_with(Vec::new);
            let (kind, path) = match value.split_once(':') {
                Some((kind, path)) => (kind, Some(path.to_string())),
                None => (value, None),
            };
            if kind != "none" {
                let kind = Kind::parse(kind).ok_or_else(|| {
                    format!("--report: unknown report {kind} (one of json, html, sarif, none)")
                })?;
                reports.push((kind, path));
            }
        }
        "vocabulary" => {
            parsed.vocabulary = Some(Vocabulary::parse(value).ok_or_else(|| {
                mistyped::not_one_of("--vocabulary", value, &["plain", "classic"])
            })?)
        }
        "color" => parsed.color = choice("--color", value)?,
        "hyperlinks" => parsed.hyperlinks = choice("--hyperlinks", value)?,
        "progress" => {
            parsed.progress = Shown::parse(value).ok_or_else(|| {
                mistyped::not_one_of("--progress", value, &["auto", "bar", "counter", "none"])
            })?
        }
        // Which edition runs is decided before this one reads its options, and the value is one
        // of the option's declared choices, checked above.
        "edition" => {}
        _ => match D::own(&mut parsed.own, name, value) {
            Some(taken) => taken?,
            None => return Ok(false),
        },
    }
    Ok(true)
}

/// `value` as a whole number from `min` to `max`, in the Java edition's words: a score is a whole
/// percentage, as the schema and mutation.json's thresholds have it.
fn whole(option: &str, value: &str, min: u32, max: u32) -> Result<u32, String> {
    match (value.parse::<u32>(), value.parse::<i64>()) {
        (Ok(number), _) if (min..=max).contains(&number) => Ok(number),
        (_, Ok(number)) => Err(format!("{option} is from {min} to {max}, not {number}")),
        _ => Err(format!("{option} needs a whole number, not {value}")),
    }
}

/// A word such as `-v`, where a directory goes: mutastic's options are all long ones, so it's an
/// option mutastic doesn't have, not a directory.
fn short_option(command: &str, word: &str) -> String {
    format!(
        "{command} has no option {word}.\n\
         mutastic's options are long ones, such as --format=full. To see them all:\n  mutastic {command} --help"
    )
}

/// Whether `args` (without the program's name) is a command the edition takes, with options it
/// knows, without running it: for checking the commands the docs show.
pub fn checked<D: Parsing>(args: &[String]) -> Result<(), Failure> {
    let args = joined::<D>(args.to_vec());
    let Some(command) = args.first() else {
        return Err(Code::UnknownCommand.with("no command"));
    };
    let taken = D::WORDS.contains(&command.as_str())
        || matches!(command.as_str(), "--help" | "-h" | "--version" | "-V");
    if !taken {
        return Err(Code::UnknownCommand.with(mistyped::command::<D>(&args)));
    }
    let parsed = parse::<D>(command, &args[1..])?;
    arguments::<D>(command, &parsed)?;
    match &parsed.operators_given {
        Some(given) => operators::<D>(given).map(|_| ()),
        None => Ok(()),
    }
}

/// Whether the words that aren't options are ones `command` takes: a mutant's id where it needs
/// one, then a directory, and nothing after. A word it doesn't take would otherwise be dropped
/// without a word, and the run would be one nobody asked for.
pub fn arguments<D: Parsing>(command: &str, parsed: &Parsed<D::Own>) -> Result<(), Failure> {
    let synopsis = |name: &str| commands::command::<D>(name).map_or("", |command| command.synopsis);
    let undeclared = D::UNDECLARED.iter().find(|(name, _)| *name == command);
    let (usage, takes_id, most) = match command {
        "run" | "mutants" | "next" | "baseline" => (synopsis(command), false, 1),
        _ if undeclared.is_some() => (undeclared.map_or("", |(_, usage)| *usage), false, 1),
        "verify" => (
            synopsis(command),
            true,
            1 + verify_ids(&parsed.positional).1,
        ),
        "explain" => (synopsis(command), true, 2),
        "ignore" if parsed.prune => ("mutastic ignore --prune [DIR]", false, 1),
        "ignore" => (synopsis(command), true, 2),
        "gate" => ("mutastic gate open|check|close [DIR]", false, 2),
        "init" | "doctor" => (synopsis(command), false, 1),
        _ => return Ok(()),
    };
    if command == "gate" && !parsed.help {
        gate_action(parsed)?;
    }
    if command == "ignore" && parsed.propose && (parsed.accept || parsed.remove || parsed.prune) {
        return Err(Code::OptionValue
            .with("--propose records a proposal: not with --accept, --remove or --prune"));
    }
    if command == "run" {
        if !parsed.only.is_empty() && !parsed.at.is_empty() {
            return Err(Code::OptionNotTaken.with(
                "--only and --at both choose the mutants that run: give one, the ids or the lines",
            ));
        }
        sharing(parsed)?;
        if let Some(choosing) = choosing(parsed).filter(|_| parsed.fail_on_new) {
            return Err(Code::OptionNotTaken.with(format!(
                "--fail-on-new judges a run of the package on its new misses: not with \
                 {choosing}, whose mutants each pass when they're caught"
            )));
        }
    }
    if takes_id {
        if let Some(given) = parsed.positional.first() {
            let mut named = ids(given).peekable();
            if named.peek().is_none() || !named.all(|id| is_mutant_id(&id)) {
                return Err(Code::NeedsId.with(needs_id(command, given)));
            }
        }
    }
    match parsed.positional.get(most..) {
        Some(extra) if !extra.is_empty() => Err(Code::ExtraWords.with(format!(
            "{command} doesn't take {}: {usage}",
            extra.join(" ")
        ))),
        _ => Ok(()),
    }
}

/// The option that chose some of the mutants, `--only` or `--at`; none when neither did.
pub fn choosing<O>(parsed: &Parsed<O>) -> Option<&'static str> {
    if !parsed.only.is_empty() {
        Some("--only")
    } else if !parsed.at.is_empty() {
        Some("--at")
    } else {
        None
    }
}

/// Whether the run is of some mutants, asked for by id (`--only`) or by their lines (`--at`): each
/// one's fate is its result, not a score, and it keeps no record and writes no report.
pub fn partial<O>(parsed: &Parsed<O>) -> bool {
    choosing(parsed).is_some()
}

/// A run is a share or made of them, not both; made of them, it runs no mutants itself, so the
/// options for what runs are the shares'.
fn sharing<O>(parsed: &Parsed<O>) -> Result<(), Failure> {
    if parsed.from_shards.is_none() {
        return Ok(());
    }
    let given = [
        ("--shard", parsed.shard.is_some()),
        ("--only", !parsed.only.is_empty()),
        ("--at", !parsed.at.is_empty()),
        ("--since", parsed.since.is_some()),
        ("--force-coverage", parsed.force_coverage),
    ];
    match given.iter().find(|(_, given)| *given) {
        Some((option, _)) => Err(Code::Shards.with(format!(
            "--from-shards puts the shares' results together as the whole run, and runs no mutant \
             itself: not with {option}, which the shares run with"
        ))),
        None => Ok(()),
    }
}

/// `verify`'s ids, as the Java edition takes them: the first word, split at its commas as a card's
/// `done when` writes them, then each word after it that's an id; and how many words they took.
/// The directory, if any, comes after them.
pub fn verify_ids(positional: &[String]) -> (Vec<String>, usize) {
    let Some(first) = positional.first() else {
        return (Vec::new(), 0);
    };
    let mut named: Vec<String> = ids(first).collect();
    let more = positional[1..]
        .iter()
        .take_while(|word| is_mutant_id(word))
        .count();
    named.extend(positional[1..=more].iter().cloned());
    (named, 1 + more)
}

/// A mutant's id, as cards and `mutastic mutants` show it: `m` and eight hex digits.
pub fn is_mutant_id(word: &str) -> bool {
    word.strip_prefix('m')
        .is_some_and(|hex| hex.len() == 8 && hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
}

/// What's wrong with the word where `command` needs a mutant's id, in the Java edition's words,
/// and the command with one to fill in: one that keeps the directory, when that's what was given.
pub fn needs_id(command: &str, given: &str) -> String {
    if Path::new(given).is_dir() {
        format!(
            "{given} is a directory, not a mutant id. {}",
            id_first(command, Some(given))
        )
    } else {
        format!("{given} isn't a mutant id. {}", id_first(command, None))
    }
}

/// What `command` needs first, as a run names a mutant, and the command with it to fill in, with
/// `dir` after it, and for `ignore` its reason.
pub fn id_first(command: &str, dir: Option<&str>) -> String {
    let dir = dir.map_or(String::new(), |dir| format!(" {}", shell(dir)));
    let reason = if command == "ignore" {
        " --reason=\"<why>\""
    } else {
        ""
    };
    format!(
        "{command} needs a mutant id first, an m and eight hex digits as a run prints them:\n  \
         mutastic {command} <id>{dir}{reason}"
    )
}

/// The ids in `value`, split at its commas: `--only=m1,m2`.
pub fn ids(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// The operators `--operators=value` chooses.
pub fn operators<D: Configuring>(value: &str) -> Result<Vec<&'static str>, Failure> {
    let entries: Vec<String> = value.split(',').map(|e| e.trim().to_string()).collect();
    config::resolve::<D>(&entries, "--operators")
}

/// A word of a command mutastic offers, as a shell takes it: as it is when it's plain, else in
/// single quotes, where nothing in it is run, and with what can't be seen escaped. As the Java
/// edition's `Invocation.quoted`.
pub fn shell(word: &str) -> String {
    untrusted::shell_word(word)
}

/// Reads the project's nearest `mutastic.yaml`, if there is one: its rules, what the edition takes
/// from it besides, and the operators it chooses, unless `--operators` chose.
pub fn configure<D: Parsing>(command: &str, parsed: &mut Parsed<D::Own>) -> Result<(), Failure> {
    let at = dir_slot(command, parsed).unwrap_or(1);
    let given = parsed.positional.get(at).map_or(".", String::as_str);
    let config = match configured_dir::<D>(given) {
        Some(dir) => Configuration::read::<D>(&dir)?,
        None => Configuration::default(),
    };
    D::configured(&config)?;
    parsed.rules = config.rules;
    if !config.operators.is_empty() {
        parsed.run_operators =
            config::resolve_from::<D>(&config.operators, &config.operators_from)?;
    }
    parsed.gate_configured = config.gate_operators;
    parsed.gate_configured_from = config.gate_operators_from;
    parsed.configured_tests = config.exclude_tests;
    parsed.timeout_ceiling = config.timeout_ceiling;
    match &parsed.operators_given {
        Some(given) => {
            parsed.operators = operators::<D>(given)?;
            parsed.operators_chosen = chosen(given.split(','));
        }
        None if !config.operators.is_empty() => {
            parsed.operators =
                config::resolve_from::<D>(&config.operators, &config.operators_from)?;
            parsed.operators_chosen = chosen(config.operators.iter().map(String::as_str));
        }
        None => {}
    }
    Ok(())
}

/// Operators as chosen, `stronger,-stream`: each word trimmed, split by commas.
pub fn chosen<'w>(words: impl Iterator<Item = &'w str>) -> String {
    words
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(",")
}

/// Where `command`'s directory goes among the words that aren't options: after `verify`'s ids,
/// `explain`'s or `ignore`'s id and `gate`'s action, first for the rest. `None` where it names no
/// directory, or lacks the words before one, which it says itself.
pub fn dir_slot<O>(command: &str, parsed: &Parsed<O>) -> Option<usize> {
    let words = parsed.positional.len();
    match command {
        "run" | "mutants" | "next" | "baseline" | "doctor" => Some(0),
        "ignore" if parsed.prune => Some(0),
        "verify" if words > 0 => Some(verify_ids(&parsed.positional).1),
        "gate" if parsed.help => None,
        "explain" | "ignore" | "gate" if words > 0 => Some(1),
        _ => None,
    }
}

/// Checks the directory `command` runs in before anything runs there, and puts the project's in
/// its place where that's another: below a project, it's the project's; a project's name typed
/// where there's no such directory is that project's, with a note to say. The ignores, the
/// baseline, `mutastic.yaml` and `--since` are then all read from the project's directory. The
/// note, when there's one, is what it gives back.
pub fn locate<D: Parsing>(
    command: &str,
    args: &[String],
    parsed: &mut Parsed<D::Own>,
) -> Result<Option<String>, Failure> {
    let Some(slot) = dir_slot(command, parsed) else {
        return Ok(None);
    };
    let typed = parsed
        .positional
        .get(slot)
        .map_or(".", String::as_str)
        .to_string();
    let before: Vec<&str> = std::iter::once(command)
        .chain(parsed.positional.iter().take(slot).map(String::as_str))
        .collect();
    let options: Vec<String> = args
        .iter()
        .skip(1)
        .filter(|arg| arg.starts_with("--"))
        .map(|arg| shell(arg))
        .collect();
    let located = D::located(command, &typed, &parsed.at, &before.join(" "), &options)?;
    if located.dir != typed {
        match parsed.positional.get_mut(slot) {
            Some(word) => *word = located.dir,
            None => parsed.positional.push(located.dir),
        }
    }
    Ok(located.note)
}

/// The directory of the project's nearest `mutastic.yaml`, as a path from `given`, the directory
/// the run is on, so what it names reads as it did there. The project is the one `given` names,
/// which may be a workspace's top with one project below it; where `given` isn't a project, the
/// command says so itself, and the search starts at `given`.
pub(crate) fn configured_dir<D: Parsing>(given: &str) -> Option<PathBuf> {
    let run = std::fs::canonicalize(given).ok()?;
    let project = D::project_dir(given).unwrap_or_else(|| run.clone());
    let found = config::nearest(&project, &run)?;
    let from_run = config::relative(&run, &found);
    Some(Path::new(given).join(from_run))
}

/// What `--help` asks for, when it's asked: the edition's usage, or one command's, for `help run`,
/// `run --help` or `run -h`, before anything runs. `gate --help` without its action is each
/// action's.
pub fn help_asked<D: Parsing>(args: &[String]) -> Result<Option<String>, Failure> {
    let asks = |word: &String| word == "--help" || word == "-h";
    let (command, rest) = match args.first().map(String::as_str) {
        Some("help" | "--help" | "-h") => match args.get(1) {
            Some(command) => (command, &args[2..]),
            None => return Ok(Some(help::general::<D>(D::VERSION))),
        },
        Some(_) if args[1..].iter().any(asks) => (&args[0], &args[1..]),
        _ => return Ok(None),
    };
    if command == "gate" {
        let action = rest.iter().find(|word| !word.starts_with('-'));
        let text = match action {
            Some(action) => gate_help::<D>(action)?,
            None => GATE_ACTIONS
                .iter()
                .filter_map(|action| commands::command::<D>(&format!("gate {action}")))
                .map(help::of::<D>)
                .collect::<Vec<_>>()
                .join("\n\n"),
        };
        return Ok(Some(text));
    }
    match commands::command::<D>(command) {
        Some(declared) => Ok(Some(help::of::<D>(declared))),
        None if args[0] == *command => Ok(None),
        None => Err(Code::UnknownCommand.with(mistyped::command_at::<D>(args, 1))),
    }
}

/// `gate open --help`: one action's help, or that it's no action `gate` has.
pub fn gate_help<D: Declaring>(action: &str) -> Result<String, Failure> {
    commands::command::<D>(&format!("gate {action}"))
        .map(help::of::<D>)
        .ok_or_else(|| no_gate_action(action))
}

/// `gate`'s action: open, check or close. Checked before the project is looked for, so a mistyped
/// one is said as that wherever it's run.
pub fn gate_action<O>(parsed: &Parsed<O>) -> Result<&str, Failure> {
    match parsed.positional.first().map(String::as_str) {
        None => Err(Code::UnknownCommand.with(
            "gate needs what to do: open, check or close. To see what each does:\n  mutastic --help",
        )),
        Some(action @ ("open" | "check" | "close")) => Ok(action),
        Some(other) => Err(no_gate_action(other)),
    }
}

/// `gate`'s action isn't one it has: the close one, in the line, or where the commands are listed.
fn no_gate_action(action: &str) -> Failure {
    match crate::similar::closest(action, GATE_ACTIONS) {
        Some(close) => Code::UnknownCommand
            .with(format!(
                "gate has no command {action}. There's one called {close}."
            ))
            .correcting(action, close),
        None => Code::UnknownCommand.with(format!(
            "gate has no command {action}. {}",
            mistyped::commands_usage()
        )),
    }
}

/// The format a command prints in: `--format`, else `MUTASTIC_FORMAT`, else the agent's when an
/// agent runs mutastic, as `MUTASTIC_AGENT=1` or its harness's own variable says (decision 75),
/// else `full` on a terminal and `concise` elsewhere.
pub fn format<O>(parsed: &Parsed<O>) -> Format {
    parsed
        .format
        .or_else(|| {
            std::env::var("MUTASTIC_FORMAT")
                .ok()
                .and_then(|name| Format::parse(&name))
        })
        .unwrap_or_else(|| {
            if crate::harness::agent_format(&crate::harness::process) {
                Format::Agent
            } else if std::io::stdout().is_terminal() {
                Format::Full
            } else {
                Format::Concise
            }
        })
}

/// `auto` as `None`, `always` as `Some(true)`, `never` as `Some(false)`.
fn choice(option: &str, value: &str) -> Result<Option<bool>, String> {
    match value {
        "auto" => Ok(None),
        "always" => Ok(Some(true)),
        "never" => Ok(Some(false)),
        _ => Err(mistyped::not_one_of(
            option,
            value,
            &["auto", "always", "never"],
        )),
    }
}

/// The style for a stream, `terminal` when it's one, as the Java edition chooses it. Colour:
/// `--color`, or on a terminal unless `NO_COLOR` is set or `TERM=dumb`, and anywhere `FORCE_COLOR`
/// asks. Links: `--hyperlinks`, or on a terminal that isn't `TERM=dumb`. Words: `--vocabulary`,
/// `MUTASTIC_VOCABULARY`, or plain.
pub fn style<O>(parsed: &Parsed<O>, terminal: bool) -> Style {
    let dumb = std::env::var("TERM").is_ok_and(|term| term == "dumb");
    let color = parsed.color.unwrap_or_else(|| {
        std::env::var_os("FORCE_COLOR").is_some()
            || (terminal && std::env::var_os("NO_COLOR").is_none() && !dumb)
    });
    let links = parsed.hyperlinks.unwrap_or(terminal && !dumb);
    let words = parsed
        .vocabulary
        .or_else(|| {
            std::env::var("MUTASTIC_VOCABULARY")
                .ok()
                .and_then(|name| Vocabulary::parse(&name))
        })
        .unwrap_or_default();
    // Checked before anything runs: one it doesn't take is refused there.
    let labels = std::env::var("MUTASTIC_PILLS")
        .ok()
        .and_then(|name| Labels::parse(&name))
        .unwrap_or_default();
    Style {
        color,
        links,
        words,
        labels,
        each_mutant: parsed.each_mutant,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::{CliOption, Entry, Kind as Takes};
    use crate::report::Plain;

    const RUN: Command = Command {
        name: "run",
        page: "run",
        synopsis: "mutastic run [DIR]",
        summary: "Runs the mutants",
        detail: "Every one.",
        exits: "0 when the score is met.",
        takes_id: false,
        examples: &["mutastic run"],
    };

    const INIT: Command = Command {
        name: "init",
        page: "init",
        synopsis: "mutastic init --agents [DIR]",
        summary: "Prints the agents' notes",
        detail: "For AGENTS.md.",
        exits: "0 once they're printed.",
        takes_id: false,
        examples: &["mutastic init --agents"],
    };

    const AGENTS: CliOption = CliOption {
        name: "agents",
        value: "",
        kind: Takes::Flag,
        group: "Init",
        choices: &[],
        help: "The agents' notes",
        commands: &["init"],
        environment: "",
        example: "mutastic init --agents",
    };

    const THRESHOLD: CliOption = CliOption {
        name: "threshold",
        value: "N",
        kind: Takes::Value,
        group: "Scoring",
        choices: &[],
        help: "The score a run passes at",
        commands: &["run"],
        environment: "",
        example: "--threshold=70",
    };

    const LOUD: CliOption = CliOption {
        name: "loud",
        value: "",
        kind: Takes::Flag,
        group: "Output",
        choices: &[],
        help: "Says more",
        commands: &["run"],
        environment: "",
        example: "--loud",
    };

    thread_local! {
        /// How many times this test's thread read `mutastic.yaml` for a command.
        static CONFIGURED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    impl Declaring for Plain {
        const TOOL: &'static str = "mutastic";
        const TAGLINE: &'static str = crate::commands::TAGLINE;
        const SCHEMA: &'static str = crate::commands::SCHEMA;
        const DOCS: &'static str = "https://example.com/docs/";
        const EXAMPLE_ID: &'static str = "m00000001";
        const COMMANDS: &'static [Command] = &[RUN, INIT];
        const OPTIONS: &'static [CliOption] = &[THRESHOLD, LOUD, AGENTS];
        const ENVIRONMENT: &'static [Entry] = &[];
        const EXIT_CODES: &'static [Entry] = &[];
        const RUNNERS: &'static [(&'static str, &'static str)] = &[];
        const PAGE_HEAD: &'static str = "";
        const WORDS: &'static [&'static str] = &["run", "init", "help"];
        const EXAMPLES: &'static [&'static str] = &["mutastic run"];
    }

    impl Configuring for Plain {
        const SEPARATOR: &'static str = ".";
        const ROOT: &'static str = "";
        const NO_FILTERS: &'static str = "no filters here";

        fn arid_rule(_: &str) -> Option<&'static str> {
            None
        }

        fn arid_ids() -> Vec<&'static str> {
            Vec::new()
        }

        fn set(_: &str) -> Vec<&'static str> {
            vec!["mutastic/boundary"]
        }

        fn operators() -> Vec<&'static str> {
            vec!["mutastic/boundary"]
        }
    }

    impl Parsing for Plain {
        const DEFAULTS: &'static [&'static str] = &["mutastic/boundary"];
        const AT_TAKES: &'static str = "--at takes a file and a line";
        const UNDECLARED: &'static [(&'static str, &'static str)] = &[];
        /// `--loud`, the edition's own.
        type Own = bool;

        fn own(own: &mut bool, name: &str, _: &str) -> Option<Result<(), String>> {
            (name == "loud").then(|| {
                *own = true;
                Ok(())
            })
        }

        fn internal(_: &str, _: &str) -> bool {
            false
        }

        /// Every directory is the project `toy`'s, said in a note.
        fn located(
            _: &str,
            typed: &str,
            _: &[At],
            before: &str,
            _: &[String],
        ) -> Result<Located, Failure> {
            Ok(Located {
                dir: "toy".to_string(),
                note: Some(format!("{before} {typed}: in toy")),
            })
        }

        /// Counted, so a test sees which commands read `mutastic.yaml`.
        fn configured(_: &Configuration) -> Result<(), Failure> {
            CONFIGURED.with(|count| count.set(count.get() + 1));
            Ok(())
        }

        fn project_dir(_: &str) -> Option<PathBuf> {
            None
        }
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    fn prepared(line: &str) -> (Result<Prepared<bool>, Failure>, Vec<String>) {
        let notes = std::cell::RefCell::new(Vec::new());
        let prepared = prepare::<Plain>(&joined::<Plain>(words(line)), &|note| {
            notes.borrow_mut().push(note.to_string())
        });
        (prepared, notes.into_inner())
    }

    /// `mutastic.yaml` is read for each command the edition declares but `help` and `init`, which
    /// reads no project, so a file that doesn't parse stops neither.
    #[test]
    fn init_and_help_read_no_configuration() {
        assert!(reads_configuration::<Plain>("run"));
        assert!(!reads_configuration::<Plain>("init"));
        assert!(!reads_configuration::<Plain>("help"));
        assert!(
            !reads_configuration::<Plain>("build"),
            "not the edition's word"
        );
        let read = |line: &str| {
            let before = CONFIGURED.with(std::cell::Cell::get);
            let (prepared, _) = prepared(line);
            assert!(matches!(prepared, Ok(Prepared::Ready(_))), "{line}");
            CONFIGURED.with(std::cell::Cell::get) - before
        };
        assert_eq!(read("run ."), 1);
        assert_eq!(read("init --agents ."), 0);
    }

    #[test]
    fn an_edition_s_options_are_read_as_it_declares_them() {
        let (prepared, notes) = prepared("run --threshold 70 --loud .");
        let Ok(Prepared::Ready(parsed)) = prepared else {
            panic!("run is ready");
        };
        assert_eq!(parsed.threshold, 70.0);
        assert!(parsed.own, "the edition's own option is its own");
        assert_eq!(parsed.operators, ["mutastic/boundary"]);
        assert_eq!(parsed.positional, ["toy"]);
        assert_eq!(notes, ["run .: in toy"]);
    }

    #[test]
    fn a_mistake_is_answered_in_the_line_typed() {
        let refused = |line: &str| match prepared(line).0 {
            Err(failure) => failure.message,
            Ok(_) => String::new(),
        };
        assert_eq!(
            refused("run --treshold=70"),
            "run has no option --treshold. There's one called --threshold.\n  \
             mutastic run --threshold=70"
        );
        assert_eq!(
            refused("rnu ."),
            "mutastic has no command rnu. There's one called run.\n  mutastic run ."
        );
        assert_eq!(refused("run -v"), short_option("run", "-v"));
        assert_eq!(
            refused("run --threshold=101"),
            "--threshold is from 0 to 100, not 101"
        );
        assert_eq!(
            refused("run . more"),
            "run doesn't take more: mutastic run [DIR]"
        );
        assert_eq!(refused("run --loud=yes"), "--loud takes no value");
    }

    #[test]
    fn help_is_written_from_the_declarations() {
        let Ok(Prepared::Help(help)) = prepared("run --help").0 else {
            panic!("run --help is help");
        };
        assert!(help.starts_with("Usage: mutastic run [DIR]\n\nRuns the mutants. Every one."));
        assert!(help.ends_with("Docs: https://example.com/docs/reference/run/"));
        let Ok(Prepared::Usage(usage)) = prepare::<Plain>(&[], &|_| {}) else {
            panic!("no command is the usage");
        };
        assert!(usage.starts_with("mutastic 0.0.0: finds the changes your tests don't notice."));
        assert!(usage.contains("\nScoring:\n  --threshold=N"), "{usage}");
    }

    #[test]
    fn a_line_alone_says_where_it_runs() {
        assert_eq!(directory_typed(&words("verify m0123abcd shop")), "shop");
        assert_eq!(directory_typed(&words("gate open")), ".");
        assert!(is_mutant_id("m0123abcd"));
        assert!(!is_mutant_id("m0123abcz"));
        assert_eq!(
            verify_ids(&words("m00000001,m00000002 m00000003 shop")),
            (
                vec![
                    "m00000001".to_string(),
                    "m00000002".to_string(),
                    "m00000003".to_string()
                ],
                2
            )
        );
        assert_eq!(
            chosen(" stronger, -stream ,".split(',')),
            "stronger,-stream"
        );
    }
}
