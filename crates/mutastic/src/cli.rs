//! The `mutastic` command, also run as `cargo mutastic`.

use std::ffi::OsString;
use std::process::ExitCode;

use mutastic_core::cli::{
    self, agent_format, directory_typed, linked, streams_events, Parsing, Prepared,
};
use mutastic_core::command::{self, Commanding, TESTS_FAIL};
use mutastic_core::parts::{Build as _, ProjectReader as _};

use crate::edition::{self, Edition, Route};
use crate::engine::{self, Options};
use crate::failure::{Code, Failure};
use crate::report;
use crate::rust_edition::Rust;
use crate::sites::UnsafeMode;
use crate::{gate_count, java, sites, swift, untrusted, workspace, wrapper};

pub fn main(args: Vec<OsString>) -> ExitCode {
    if wrapper::active(&args) {
        return wrapper::run(&args);
    }
    if gate_count::active() {
        return gate_count::run(&args);
    }
    let mut args: Vec<String> = args
        .iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    // `cargo mutastic run` runs `cargo-mutastic mutastic run`.
    if args.first().is_some_and(|arg| arg == "mutastic") {
        args.remove(0);
    }
    // Nothing after `--` is mutastic's own: not its edition's choice, nor the directory it's on.
    let (own, build) = crate::build_args::split_line(&args);
    let args = cli::joined::<Rust>(own);
    if let Some(build) = &build {
        crate::build_args::typed(build.clone());
    }
    hook_panics(&args);
    let args = match edition::chosen(&args).and_then(|(chosen, args)| {
        front_door(chosen, &args, build.as_deref()).map(|forwarded| (forwarded, args))
    }) {
        Ok((Some(code), _)) => return code,
        Ok((None, args)) => args,
        Err(failure) => return failed(&args, &failure),
    };
    match dispatch(&args) {
        Ok(code) => code,
        Err(failure) => failed(&args, &failure.corrected(&args)),
    }
}

/// The status mutastic exits with when it couldn't run: 2 for every failure but the tests failing
/// without any mutant until 2.0, when it moves to the Java edition's 2 and 4 (decision 2).
const FAILED: u8 = 2;

/// A panic is a bug in mutastic: it ends as any failure does, said on stderr and, in the agent and
/// jsonl formats, as a `run-failed` event with code `internal` (decision 2), not as Rust's own
/// message and exit 101, which a tool reading the stream can't tell from a crash. A panic in a
/// worker ends the run there, rather than leave the others to finish without it.
fn hook_panics(args: &[String]) {
    let args = args.to_vec();
    std::panic::set_hook(Box::new(move |panic| {
        // failed() says the failure and gives back FAILED, the status exit() ends with here: a
        // hook returns nothing.
        let _ = failed(&args, &crate::failure::internal(panic));
        std::process::exit(i32::from(FAILED));
    }));
}

/// mutastic couldn't run: why, on stderr; and in the agent and jsonl formats, the same as the
/// stream's last event, `run-failed`, on stdout, which is all a tool reading the stream reads.
fn failed(args: &[String], failure: &Failure) -> ExitCode {
    let mut failure = failure.clone();
    failure.message = crate::build_args::with_ending(&failure.message);
    let exit = if failure.code == Code::RedBaseline {
        failure.message = way_past(&failure.message, agent_format(args));
        TESTS_FAIL
    } else {
        FAILED
    };
    // A build's or a test's output comes with it: escaped, a line at a time. Its logs are named
    // as typed from here, and linked, after the escaping, which would undo the links.
    stderr_line!(
        "mutastic: {}",
        report::files::logs(&untrusted::escape_lines(&failure.message), linked(args))
    );
    if streams_events(args) {
        stdout_line!(
            "{}",
            report::run_failed(&failure, &directory_typed(args), exit)
        );
    }
    ExitCode::from(exit)
}

/// The tests failing without any mutant, `message`, with the way past them before where their
/// output is, as the Java edition says it, so the commands that run them alone stay last, to copy:
/// for a person, leaving them out with a reason, or for this run; for an agent, never that, which
/// is the person's call, but finding out what's wrong and telling them.
fn way_past(message: &str, agent: bool) -> String {
    let Some((names, _)) = crate::flaky::failing_tests(message) else {
        return message.to_string();
    };
    let line = if agent {
        AGENT_WAY_PAST.to_string()
    } else if names.len() == 1 {
        format!(
            "To run without it until it's fixed, list it under exclude-tests: in mutastic.yaml \
             with a reason, or for this run add --exclude-tests={}",
            names[0]
        )
    } else {
        format!(
            "To run without them until they're fixed, list them under exclude-tests: in \
             mutastic.yaml with a reason, or for this run add --exclude-tests={}",
            names.join(",")
        )
    };
    let output = ["\nIts output is in ", "\nTheir output is in "]
        .iter()
        .filter_map(|said| message.rfind(said))
        .max();
    match output {
        Some(at) => format!("{}\n{line}{}", &message[..at], &message[at..]),
        None => format!("{message}\n{line}"),
    }
}

/// What an agent is told of tests failing without any mutant, in place of the way past them.
const AGENT_WAY_PAST: &str = "Find out whether the change or the test is wrong. Don't leave the \
     test out yourself: tell the person, or propose leaving it out under exclude-tests: in \
     mutastic.yaml with its reason, for them to decide.";

/// Hands the command to the Java edition when the project it points at is a Maven or Gradle
/// project, or `--edition=java` says, and returns its exit status; to the Swift edition likewise,
/// for a Swift package or an Xcode project, which is refused until it's released. `None` when this
/// edition runs it.
fn front_door(
    chosen: Option<Edition>,
    args: &[String],
    build: Option<&[String]>,
) -> Result<Option<ExitCode>, Failure> {
    let Some(command) = args.first() else {
        return Ok(None);
    };
    // `init` reads no build: every edition's notes are the same, so this one answers.
    if matches!(
        command.as_str(),
        "--help" | "-h" | "help" | "--version" | "-V" | "init"
    ) {
        return Ok(None);
    }
    let given = edition::pointed_at(args);
    let route = match chosen {
        Some(edition) => Route {
            edition,
            project: None,
            build: None,
        },
        None => edition::route(std::path::Path::new(&given))?,
    };
    if command == "run" {
        if let Some(note) = edition::nested_note(&given, &route) {
            stderr_line!("{note}");
        }
    }
    // A coding agent's gate in a Swift project is the Swift edition's, as every other command
    // there is. With no Swift edition to run, it's the gate in a project mutastic can't read: this
    // edition's, which lets the agent go, rather than block every Swift project's agent.
    let unread = route.edition == Edition::Swift && command == "gate" && !swift::present();
    if route.edition == Edition::Rust || unread {
        return Ok(None);
    }
    let mut line = args.to_vec();
    if let Some(build) = build {
        line.push("--".to_string());
        line.extend_from_slice(build);
    }
    if route.edition == Edition::Swift {
        return Ok(Some(swift::forward(&swift::engine(&route)?, &line)));
    }
    Ok(Some(java::forward(&java::engine()?, &line)))
}

/// This command's version, and each edition's: the Rust edition is this one, the Java edition is
/// there once it's been fetched, and the Swift edition once it's installed.
fn versions() -> String {
    let own = env!("CARGO_PKG_VERSION");
    let java = match java::present() {
        Some((version, command)) => format!("Java edition {version}, at {}", command.display()),
        None => "Java edition: not fetched yet, which happens the first time mutastic runs in a \
                 Maven or Gradle project"
            .to_string(),
    };
    let swift = match swift::version() {
        Some((version, command)) => format!("Swift edition {version}, at {}", command.display()),
        None => "Swift edition: not installed".to_string(),
    };
    format!("mutastic {own}\nRust edition {own}, built in\n{java}\n{swift}")
}

/// Whether `args` (without the program's name) is a command mutastic takes, with options it knows,
/// without running it: for checking the commands the docs show.
pub fn check(args: &[String]) -> Result<(), String> {
    let (args, _) = crate::build_args::split_line(args);
    let args = args.as_slice();
    checked(args).map_err(|failure| failure.message)
}

fn checked(args: &[String]) -> Result<(), Failure> {
    cli::checked::<Rust>(args)
}

/// What only the Rust edition's options set.
#[derive(Clone, Debug)]
pub struct Own {
    /// `--unsafe`: how much of the code near unsafe code is mutated.
    pub unsafe_mode: UnsafeMode,
    /// `build --fraction`: the share of the mutants the measuring build writes in.
    pub fraction: f64,
}

impl Default for Own {
    fn default() -> Own {
        Own {
            unsafe_mode: UnsafeMode::Skip,
            fraction: 1.0,
        }
    }
}

/// The Rust edition's command line, as the core reads it.
type Parsed = cli::Parsed<Own>;

impl Parsing for Rust {
    const DEFAULTS: &'static [&'static str] = sites::DEFAULTS;
    const AT_TAKES: &'static str = crate::at::TAKES;
    const UNDECLARED: &'static [(&'static str, &'static str)] =
        &[("build", "mutastic build [DIR] --fraction=SHARE")];

    type Own = Own;

    fn own(own: &mut Own, name: &str, value: &str) -> Option<Result<(), String>> {
        match name {
            "unsafe" => Some(
                UnsafeMode::parse(value)
                    .map(|mode| own.unsafe_mode = mode)
                    .ok_or_else(|| {
                        crate::mistyped::not_one_of(
                            "--unsafe",
                            value,
                            &["skip", "enclosing", "all"],
                        )
                    }),
            ),
            "fraction" => Some(
                value
                    .parse()
                    .map(|fraction| own.fraction = fraction)
                    .map_err(|_| format!("--fraction: {value} isn't a number")),
            ),
            _ => None,
        }
    }

    /// `--fraction` is the measuring `build`'s, not a user's.
    fn internal(command: &str, name: &str) -> bool {
        name == "fraction" && command == "build"
    }

    fn located(
        command: &str,
        typed: &str,
        at: &[crate::at::At],
        before: &str,
        options: &[String],
    ) -> Result<cli::Located, Failure> {
        // At a workspace's root, `--at`'s file picks the member, as a directory inside one does.
        let picked = matches!(command, "run" | "mutants")
            .then(|| crate::at::member(typed, at))
            .flatten()
            .map(|member| crate::locate::shown(typed, &crate::locate::here(), &member));
        let given = picked.as_deref().unwrap_or(typed);
        crate::locate::resolve(given, &crate::locate::Line::new(before, options))
    }

    fn configured(config: &crate::config::Configuration) -> Result<(), Failure> {
        let mut rules = Vec::new();
        for (plugin, from) in config.plugins.iter().zip(&config.plugins_from) {
            rules.extend(crate::callrules::read(plugin, from)?);
        }
        crate::callrules::load(rules);
        crate::build_args::settle(config.build_args.as_deref())
    }

    fn project_dir(given: &str) -> Option<std::path::PathBuf> {
        Rust.read(given)
            .map(|project| project.workspace.join(&project.package_dir))
            .ok()
    }
}

impl Commanding for Rust {
    fn run_own(own: &Own) -> UnsafeMode {
        own.unsafe_mode
    }

    fn own_name(own: &Own) -> &'static str {
        own.unsafe_mode.name()
    }

    fn run_started(own: &Own) -> UnsafeMode {
        own.unsafe_mode
    }

    fn code(project: &workspace::Project) -> Result<String, Failure> {
        crate::shares::code(project)
    }

    fn share_code(project: &workspace::Project) -> Result<String, Failure> {
        crate::shares::share_code(project)
    }

    fn whole_run(
        shares: &crate::shares::Shares,
        project: &workspace::Project,
        code: &str,
        options: &Options,
        progress: &(dyn Fn(engine::Progress) + Sync),
    ) -> Result<engine::Report, Failure> {
        crate::shares::whole_run(shares, project, code, options, progress)
    }

    fn at_files(
        asked: &[crate::at::At],
        project: &workspace::Project,
        found: &sites::Crate,
    ) -> Result<Vec<crate::at::Lines>, Failure> {
        crate::at::files(asked, project, found)
    }

    fn at_on(
        asked: &[crate::at::Lines],
        found: &sites::Crate,
        chosen: &dyn Fn(&sites::Mutant) -> bool,
        dir: &str,
    ) -> Result<std::collections::BTreeSet<String>, Failure> {
        crate::at::on(asked, found, chosen, dir)
    }

    fn build_key(work: &std::path::Path) -> Result<String, Failure> {
        crate::build_args::key(work)
    }

    fn ending() -> String {
        crate::build_args::ending()
    }

    fn tool() -> String {
        crate::record::tool()
    }

    fn note(project: &workspace::Project) -> Option<String> {
        let notes: Vec<String> = [
            crate::incremental::of(project).note(),
            crate::properties::note(project),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!notes.is_empty()).then(|| notes.join("\n"))
    }

    fn code_under_test(found: &sites::Crate) -> String {
        crate::nextrun::code_under_test(found)
    }

    fn failing_tests(message: &str) -> Option<(Vec<String>, String)> {
        crate::flaky::failing_tests(message)
    }

    fn listed_tests(list: &str) -> Vec<&str> {
        crate::flaky::listed(list)
    }
}

/// What a run with `--only` says of the reports `--report` named, as the Java edition says it.
pub use mutastic_core::command::{reports_left_out_with, REPORTS_LEFT_OUT};

fn dispatch(args: &[String]) -> Result<ExitCode, Failure> {
    let parsed = match cli::prepare::<Rust>(args, &|note| stderr_line!("{note}"))? {
        Prepared::Usage(help) => {
            stderr_line!("{help}");
            return Ok(ExitCode::from(2));
        }
        Prepared::Help(help) => {
            stdout_line!("{help}");
            return Ok(ExitCode::SUCCESS);
        }
        Prepared::Quiet => return Ok(ExitCode::SUCCESS),
        Prepared::Ready(parsed) => *parsed,
    };
    match args[0].as_str() {
        "run" => command::run::<Rust>(&parsed),
        "verify" => command::verify::<Rust>(&parsed),
        "explain" => command::explain::<Rust>(&parsed),
        "ignore" => command::ignore::<Rust>(&parsed),
        "gate" => command::gate::gate_command::<Rust>(&parsed),
        "mutants" => command::mutants::mutants::<Rust>(&parsed),
        "next" => command::next::<Rust>(&parsed),
        "baseline" => command::baseline_command::<Rust>(&parsed),
        "init" => command::init::<Rust>(&parsed),
        // For measuring the schema itself: build with a share of the mutants, and say how it went.
        "build" => build(&parsed),
        "--version" | "-V" => {
            stdout_line!("{}", versions());
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(Code::UnknownCommand.with(crate::mistyped::command(args))),
    }
}

/// `mutastic build [dir] --fraction=0.25`: writes the schema with that share of the mutants (every
/// site's mutants together, spread evenly), builds it with rollback, and prints a JSON summary.
fn build(parsed: &Parsed) -> Result<ExitCode, Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let project = Rust.read(dir)?;
    let found = engine::find_with(&project, &parsed.operators, parsed.own.unsafe_mode);
    let mut sites: Vec<(std::path::PathBuf, usize, usize)> = found
        .mutants
        .iter()
        .map(|m| (m.file.clone(), m.site.start, m.site.end))
        .collect();
    sites.sort();
    sites.dedup();
    let keep = (sites.len() as f64 * parsed.own.fraction).round() as usize;
    let chosen: std::collections::BTreeSet<_> = (0..keep)
        .map(|i| sites[i * sites.len() / keep.max(1)].clone())
        .collect();
    let live: std::collections::BTreeSet<usize> = found
        .mutants
        .iter()
        .enumerate()
        .filter(|(_, m)| chosen.contains(&(m.file.clone(), m.site.start, m.site.end)))
        .map(|(index, _)| index)
        .collect();
    let started = std::time::Instant::now();
    let built = crate::compile::Build {
        recorders: &Default::default(),
    }
    .build(&project, &found, &live, &|_| {})?;
    let rounds: Vec<serde_json::Value> = built
        .rounds
        .iter()
        .map(|round| {
            serde_json::json!({
                "phase": round.phase,
                "ms": round.took.as_millis() as u64,
                "withdrawn": round.withdrawn,
                "byFunction": round.by_function,
            })
        })
        .collect();
    let binaries: Vec<serde_json::Value> = built
        .artifacts
        .iter()
        .map(|binary| {
            serde_json::json!({
                "target": binary.target,
                "path": binary.path,
                "bytes": std::fs::metadata(&binary.path).map(|m| m.len()).unwrap_or(0),
            })
        })
        .collect();
    stdout_line!(
        "{}",
        serde_json::json!({
            "sites": sites.len(),
            "guardedSites": chosen.len(),
            "mutants": live.len(),
            "unviable": built.unviable.len(),
            "unviableErrors": built.unviable.values().collect::<Vec<_>>(),
            "rounds": rounds,
            "ms": started.elapsed().as_millis() as u64,
            "binaries": binaries,
        })
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    fn parse(command: &str, args: &[String]) -> Result<Parsed, Failure> {
        cli::parse::<Rust>(command, args)
    }

    fn help(args: &[String]) -> Result<Option<String>, Failure> {
        cli::help_asked::<Rust>(args)
    }

    fn joined(args: Vec<String>) -> Vec<String> {
        cli::joined::<Rust>(args)
    }

    /// A count of one reads as one, as people say it: the gate's pass and the baseline's catches.
    #[test]
    fn a_count_of_one_reads_as_one() {
        assert_eq!(command::catches(1, 1), "catch the only mutant");
        assert_eq!(command::catches(0, 1), "don't catch the only mutant");
        assert_eq!(command::catches(6, 6), "catch all 6 mutants");
        assert_eq!(command::catches(4, 6), "catch 4 of the 6 mutants");
        assert_eq!(command::catches(0, 2), "catch 0 of the 2 mutants");
        assert_eq!(
            command::caught_now(1),
            "1 of the baseline's mutants is caught now"
        );
        assert_eq!(
            command::caught_now(2),
            "2 of the baseline's mutants are caught now"
        );
        assert_eq!(
            command::caught_now(0),
            "0 of the baseline's mutants are caught now"
        );
    }

    /// A command line's words, `mutastic` left off, as a shell gives them: split at spaces, except
    /// inside double quotes, which are taken away.
    fn words(line: &str) -> Vec<String> {
        let mut words = vec![String::new()];
        let mut quoted = false;
        for character in line.trim_start_matches("mutastic ").chars() {
            match character {
                '"' => quoted = !quoted,
                ' ' if !quoted => words.push(String::new()),
                _ => words.last_mut().unwrap().push(character),
            }
        }
        words
    }

    #[test]
    fn every_example_declared_parses() {
        for command in commands::COMMANDS {
            for example in command.examples {
                assert_eq!(check(&words(example)), Ok(()), "{example}");
            }
            for option in commands::options_for(command.name) {
                let example = option.example_for::<crate::rust_edition::Rust>(command);
                assert!(example.starts_with(&format!("mutastic {}", command.name)));
                assert!(example.contains(&format!("--{}", option.name)), "{example}");
                assert_eq!(check(&words(&example)), Ok(()), "{example}");
            }
        }
    }

    /// An empty id is said to be one, not taken as no `--only` at all, which would run them all.
    #[test]
    fn an_empty_only_id_is_refused() {
        assert_eq!(
            check(&words("run --only=")).unwrap_err(),
            "--only needs a mutant's id: --only=ID, as a card shows it"
        );
        assert_eq!(
            check(&words("run --only=mb2f8ae57,,m1a2b3c4d")).unwrap_err(),
            "--only=mb2f8ae57,,m1a2b3c4d has an empty id between its commas: --only=ID,ID"
        );
    }

    /// `--at` is given again, or split by commas, on `run` and `mutants` and no other command.
    #[test]
    fn run_and_mutants_take_lines_and_no_other_command_does() {
        let given = parse("run", &words("--at=a.rs:1 --at=b.rs:2-3")[..]).unwrap();
        let split = parse("run", &words("--at=a.rs:1,b.rs:2-3")[..]).unwrap();
        assert_eq!(given.at, split.at);
        assert_eq!(given.at.len(), 2);
        assert!(cli::partial(&given));
        assert_eq!(check(&words("mutants --at=src/lib.rs:26")), Ok(()));
        assert_eq!(
            check(&words("verify mb2f8ae57 --at=src/lib.rs:26")).unwrap_err(),
            "verify doesn't take --at: mutastic verify ID... [DIR]"
        );
        assert_eq!(
            check(&words("run --at=src/lib.rs:0")).unwrap_err(),
            "--at=src/lib.rs:0: a file's lines are numbered from 1, as an editor shows them"
        );
    }

    /// `--at` chooses the mutants, as `--only` does: not both, and not with what judges or puts
    /// together a whole run.
    #[test]
    fn lines_arent_given_with_ids_new_misses_or_shares() {
        assert_eq!(
            check(&words("run --at=src/lib.rs:26 --only=mb2f8ae57")).unwrap_err(),
            "--only and --at both choose the mutants that run: give one, the ids or the lines"
        );
        assert_eq!(
            check(&words("run --at=src/lib.rs:26 --fail-on-new")).unwrap_err(),
            "--fail-on-new judges a run of the package on its new misses: not with --at, whose \
             mutants each pass when they're caught"
        );
        let shares = checked(&words("run --at=src/lib.rs:26 --from-shards=shares")).unwrap_err();
        assert_eq!(shares.code, Code::Shards);
        assert!(
            shares
                .message
                .ends_with("not with --at, which the shares run with"),
            "{}",
            shares.message
        );
    }

    #[test]
    fn the_note_on_reports_names_the_option_that_chose() {
        assert_eq!(reports_left_out_with("--only"), REPORTS_LEFT_OUT);
        assert_eq!(
            reports_left_out_with("--at"),
            "note: --report is left out with --at: a run of some mutants writes no reports, as \
             it says nothing about the rest; run without --at to write them"
        );
    }

    /// A proposal says why in a form a person can check: an equivalent or unreachable mutant's
    /// reason has a because, and no proposal keeps the template's parts unfilled.
    #[test]
    fn a_proposal_that_a_mutant_cant_matter_says_why() {
        let argued_reason =
            "Differs only when total is 100. That can't happen because prices end in 9.";
        assert_eq!(command::argued(argued_reason, "equivalent"), Ok(()));
        assert_eq!(command::argued("logs only", "telemetry"), Ok(()));
        assert_eq!(command::argued("logs only", ""), Ok(()));
        let refused = command::argued("never", "unreachable").unwrap_err().message;
        assert!(
            refused.starts_with("a proposal that a mutant is unreachable needs a reason"),
            "{refused}"
        );
        assert!(refused.ends_with(&format!("--reason=\"{}\"", report::REASON)));
        assert!(command::argued(report::REASON, "telemetry")
            .unwrap_err()
            .message
            .starts_with("the reason still has the template's <case> or <why>"));
    }

    #[test]
    fn a_command_refuses_an_option_it_does_not_declare() {
        let refused = check(&words("verify mb2f8ae57 --threshold=70")).unwrap_err();
        assert!(
            refused.starts_with("verify doesn't take --threshold"),
            "{refused}"
        );
        let refused = check(&words("gate open --tries=5")).unwrap_err();
        assert!(
            refused.starts_with("gate open doesn't take --tries"),
            "{refused}"
        );
        assert_eq!(
            check(&words("run --thresold=70")).unwrap_err(),
            "run has no option --thresold. There's one called --threshold.\n  \
             mutastic run --threshold=70"
        );
        assert!(check(&words("ignore --prune=yes")).is_err());
    }

    #[test]
    fn each_choice_declared_is_taken_and_no_other() {
        for option in commands::OPTIONS.iter().filter(|o| !o.choices.is_empty()) {
            let command = commands::command(option.commands[0]).unwrap();
            let line = |value: &str| {
                let mut line = option.example_for::<crate::rust_edition::Rust>(command);
                let given = line
                    .split(' ')
                    .find(|word| word.starts_with(&format!("--{}=", option.name)))
                    .unwrap()
                    .to_string();
                line = line.replace(&given, &format!("--{}={value}", option.name));
                words(&line)
            };
            for choice in option.choices {
                assert_eq!(check(&line(choice)), Ok(()), "--{}={choice}", option.name);
            }
            assert!(check(&line("nonsense")).is_err(), "--{}", option.name);
        }
    }

    /// `--operators` given again adds to what it chose, as in the Java edition, and a list that
    /// only leaves operators out leaves them out of the defaults.
    #[test]
    fn operators_given_again_add() {
        let parsed = parse(
            "run",
            &words("--operators=stronger --operators=-mutastic/boundary"),
        )
        .unwrap();
        assert_eq!(
            parsed.operators_given.as_deref(),
            Some("stronger,-mutastic/boundary")
        );
        assert!(!parsed.operators.contains(&crate::sites::BOUNDARY));
        assert!(parsed.operators.len() > crate::sites::DEFAULTS.len() - 1);
        let without = parse("run", &words("--operators=-mutastic/boundary")).unwrap();
        let mut expected = crate::sites::DEFAULTS.to_vec();
        expected.retain(|id| *id != crate::sites::BOUNDARY);
        assert_eq!(without.operators, expected);
    }

    #[test]
    fn the_defaults_are_the_ones_declared() {
        let parsed = parse("run", &[]).unwrap();
        let help = |name: &str| commands::option(name).unwrap().help;
        assert_eq!(parsed.threshold, 80.0);
        assert!(help("threshold").ends_with("; 80 unless set"));
        assert_eq!(parsed.tries, 3);
        assert!(help("tries").ends_with("; 3 unless set"));
        assert_eq!(parsed.own.unsafe_mode, UnsafeMode::Skip);
        assert!(help("unsafe").ends_with("; skip unless set"));
        let parsed = parse("next", &[]).unwrap();
        assert_eq!(parsed.top, 1);
        assert!(help("top").ends_with(&format!("; 1 unless set, at most {}", report::next::MOST)));
        assert_eq!(check(&words("next --top=25")), Ok(()));
        for wrong in ["0", "26", "five"] {
            assert!(
                check(&words(&format!("next --top={wrong}"))).is_err(),
                "{wrong}"
            );
        }
    }

    /// Every command the output offers for a mutant, and `next`'s for the next item, parses: the
    /// placeholders filled in as a person or an agent fills them, and the ids as a card names
    /// them, one or several.
    #[test]
    fn every_command_offered_for_a_mutant_parses() {
        let filled = |command: String| {
            command
                .replace("<equivalent|unreachable|…>", "unreachable")
                .replace("<id>", "mb2f8ae57")
                .split(" for each of ")
                .next()
                .unwrap()
                .to_string()
        };
        for ids in ["mb2f8ae57", "mb2f8ae57,m95f96847"] {
            for verb in report::MUTANT_COMMANDS {
                let command = filled(report::mutant_command(verb, ids, "fixtures/pricing"));
                // `explain` takes one mutant.
                if *verb == "explain" && ids.contains(',') {
                    continue;
                }
                assert_eq!(check(&words(&command)), Ok(()), "{command}");
            }
        }
        for dir in [".", "fixtures/pricing"] {
            let command = report::next_command(dir);
            assert_eq!(check(&words(&command)), Ok(()), "{command}");
        }
    }

    /// The help lists every option declared, and only those, and its examples parse.
    #[test]
    fn the_usage_lists_the_options_declared() {
        let general = crate::help::general();
        let listed: std::collections::BTreeSet<&str> = general
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter_map(|word| word.strip_prefix("--"))
            .filter(|name| *name != "help")
            .collect();
        let declared: std::collections::BTreeSet<&str> =
            commands::OPTIONS.iter().map(|option| option.name).collect();
        assert_eq!(listed, declared);
        for example in crate::help::EXAMPLES {
            assert_eq!(check(&words(example)), Ok(()), "{example}");
        }
    }

    /// Every line a mistyped command is answered with parses, as typed: what it offers works.
    #[test]
    fn every_line_offered_for_a_mistyped_one_parses() {
        for typed in [
            "rnu fixtures/pricing",
            "verfy mb2f8ae57",
            "run --formt=agent",
            "run --formt agent",
            "run --format=agnet",
            "run --thresold=70 --format=brief",
            "run --since main",
            "verify mb2f8ae57 --workrs=2",
            "--format=agent run",
            "run --report=jsno",
            "run --operators=strong",
        ] {
            let args = words(typed);
            let refused = match check(&args) {
                Err(refused) => refused,
                Ok(()) => panic!("{typed} parses"),
            };
            let offered = refused.lines().last().unwrap();
            let line = offered
                .strip_prefix("  mutastic ")
                .unwrap_or_else(|| panic!("{typed}: {refused}"));
            assert_eq!(check(&words(line)), Ok(()), "{typed}: {refused}");
            assert!(refused.lines().count() <= 3, "{typed}: {refused}");
        }
    }

    /// A proposal is a decision of its own: not with --accept, --remove or --prune, as in the Java
    /// edition.
    #[test]
    fn a_proposal_is_refused_with_another_decision() {
        for typed in [
            "ignore mb2f8ae57 --propose --accept",
            "ignore mb2f8ae57 --propose --remove",
            "ignore --propose --prune",
        ] {
            assert_eq!(
                check(&words(typed)),
                Err(
                    "--propose records a proposal: not with --accept, --remove or --prune"
                        .to_string()
                ),
                "{typed}"
            );
        }
    }

    /// Decision 1: an option that must take a value takes it after a space too; an optional one,
    /// `--since`, needs its `=`, and an option with nothing after it, or another option, has none.
    #[test]
    fn a_value_after_a_space_is_taken() {
        for typed in [
            "run --format agent fixtures/pricing",
            "next --top 3",
            "run --report json --report sarif:out.sarif",
            "ignore mb2f8ae57 --reason why",
            "run --edition rust",
        ] {
            assert_eq!(check(&words(typed)), Ok(()), "{typed}");
        }
        assert_eq!(
            joined(words("run --format agent --propose x --since main")),
            words("run --format=agent --propose x --since main")
        );
        for typed in [
            "run --since main",
            "run --format",
            "run --format --threshold=70",
        ] {
            assert!(check(&words(typed)).is_err(), "{typed}");
        }
    }

    /// A word no command takes ends in the help that lists what there is: no usage line, never
    /// the whole help.
    #[test]
    fn a_word_it_cant_place_ends_in_the_help_to_read() {
        for typed in ["run --verbose", "build-it", "--verbose"] {
            let refused = check(&words(typed)).unwrap_err();
            assert!(
                !refused.lines().any(|l| l.starts_with("Usage: ")),
                "{typed}: {refused}"
            );
            assert_eq!(refused.lines().count(), 2, "{typed}: {refused}");
            assert!(refused.ends_with(" --help"), "{typed}: {refused}");
        }
    }

    /// `run --help`, `run -h` and `help run` print run's help; nothing runs.
    #[test]
    fn help_after_a_command_is_that_commands() {
        let run = crate::help::of(commands::command("run").unwrap());
        for typed in [
            "run --help",
            "run -h",
            "help run",
            "run . --format=agent --help",
        ] {
            assert_eq!(help(&words(typed)), Ok(Some(run.clone())), "{typed}");
        }
        assert_eq!(help(&words("--help")), Ok(Some(crate::help::general())));
        let open = crate::help::of(commands::command("gate open").unwrap());
        assert_eq!(help(&words("gate open --help")), Ok(Some(open.clone())));
        assert!(help(&words("gate --help"))
            .unwrap()
            .unwrap()
            .starts_with(&open));
        assert_eq!(help(&words("run .")), Ok(None));
        assert_eq!(
            help(&words("help rnu")).unwrap_err().message,
            "mutastic has no command rnu. There's one called run.\n  mutastic help run"
        );
    }
}
