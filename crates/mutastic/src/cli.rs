//! The `mutastic` command, also run as `cargo mutastic`.

#![expect(
    clippy::disallowed_methods,
    reason = "reads the variables the command declares: the format, the colour, the agent"
)]

use std::ffi::OsString;
use std::process::ExitCode;

use mutastic_core::cli::{
    self, agent_format, chosen, directory_typed, gate_action, linked, streams_events, Parsing,
    Prepared,
};
use mutastic_core::command::{self, Commanding, TESTS_FAIL};
use mutastic_core::parts::{Build as _, ProjectReader as _};

use crate::edition::{self, Edition, Route};
use crate::engine::{self, Options, Status};
use crate::failure::{Code, Failure};
use crate::progress::{Progress, Shown};
use crate::report::{self, Format, Style};
use crate::rust_edition::Rust;
use crate::sites::UnsafeMode;
use crate::test_times::{self, TestTimes};
use crate::{
    baseline, gate, gate_budget, gate_count, ignores, java, sites, swift, untrusted, workspace,
    wrapper,
};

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
    if matches!(
        command.as_str(),
        "--help" | "-h" | "help" | "--version" | "-V"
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
    // A coding agent's gate in a Swift project, with no Swift edition to run, is the gate in a
    // project mutastic can't read: this edition's, which lets the agent go.
    let unread = route.edition == Edition::Swift && command == "gate" && !swift::given();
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

/// This command's version, and each edition's: the Rust edition is this one, and the Java
/// edition is there once it's been fetched.
fn versions() -> String {
    let own = env!("CARGO_PKG_VERSION");
    let java = match java::present() {
        Some((version, command)) => format!("Java edition {version}, at {}", command.display()),
        None => "Java edition: not fetched yet, which happens the first time mutastic runs in a \
                 Maven or Gradle project"
            .to_string(),
    };
    format!("mutastic {own}\nRust edition {own}, built in\n{java}")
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
        crate::properties::note(project)
    }

    fn code_under_test(found: &sites::Crate) -> String {
        crate::nextrun::code_under_test(found)
    }

    fn keep_test_times(report: &engine::Report) {
        keep_test_times(report)
    }
}

/// The run's progress on stderr, started before the package is read.
fn start(parsed: &Parsed, files: bool) -> Progress {
    command::start::<Rust>(parsed, files)
}

/// A run's options, from the command line.
fn options(parsed: &Parsed, only: Vec<String>) -> Options {
    command::options::<Rust>(parsed, only)
}

/// `options` confirming each catch a watched test makes.
fn watching(options: &mut Options, project: &workspace::Project) {
    command::watching::<Rust>(options, project)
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
        "gate" => gate_command(&parsed),
        "mutants" => mutants(&parsed),
        "next" => command::next::<Rust>(&parsed),
        "baseline" => command::baseline_command::<Rust>(&parsed),
        // For measuring the schema itself: build with a share of the mutants, and say how it went.
        "build" => build(&parsed),
        "--version" | "-V" => {
            stdout_line!("{}", versions());
            Ok(ExitCode::SUCCESS)
        }
        _ => Err(Code::UnknownCommand.with(crate::mistyped::command(args))),
    }
}

/// `gate open`, `gate check` or `gate close`, as the Java edition's: see [`gate`].
fn gate_command(parsed: &Parsed) -> Result<ExitCode, Failure> {
    // A hooked check's budget counts from here.
    let started = std::time::Instant::now();
    let action = gate_action(parsed)?.to_string();
    if parsed.help {
        stdout_line!("{}", cli::gate_help::<Rust>(&action)?);
        return Ok(ExitCode::SUCCESS);
    }
    let dir = parsed.positional.get(1).map_or(".", String::as_str);
    let hooked = !parsed.hook.is_empty();
    // A hook runs in whatever project the agent is in: where mutastic reads no Cargo package,
    // there's nothing to gate, and it says nothing.
    let project = match Rust.read(dir) {
        Ok(project) => project,
        Err(_) if hooked => return Ok(ExitCode::SUCCESS),
        Err(error) => return Err(error),
    };
    let session = if hooked {
        let mut input = String::new();
        let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
        gate::session(&input)
    } else {
        String::new()
    };
    let work = project.mutastic_dir();
    let here = std::path::Path::new(dir);
    match action.as_str() {
        "open" => gate_open(parsed, &project, here, &session),
        "close" => {
            gate_count::stop(&work);
            let closed = gate::State::close(&work);
            if !hooked {
                stdout_line!(
                    "{}",
                    if closed {
                        "mutastic gate: closed"
                    } else {
                        "mutastic gate: none open here"
                    }
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        // `check`, the one action left: `gate_action` takes no other.
        _ => gate_check(parsed, &project, here, &work, started),
    }
}

/// The operators a gated task runs, chosen when it opens, as chosen and resolved: `--operators`,
/// else `mutastic.yaml`'s `gate:` `operators:`, else its `operators:`, else the defaults. Checked
/// here, so a set the project doesn't have is said at the open, where it was chosen.
fn gate_operators(parsed: &Parsed) -> Result<(String, Vec<&'static str>), Failure> {
    if parsed.operators_given.is_none() && !parsed.gate_configured.is_empty() {
        let resolved =
            crate::config::resolve_from(&parsed.gate_configured, &parsed.gate_configured_from)?;
        return Ok((
            chosen(parsed.gate_configured.iter().map(String::as_str)),
            resolved,
        ));
    }
    Ok((parsed.operators_chosen.clone(), parsed.operators.clone()))
}

/// Whether two sets of operators are the same, whatever their order.
fn same_set(first: &[&str], second: &[&str]) -> bool {
    let mut first = first.to_vec();
    let mut second = second.to_vec();
    first.sort_unstable();
    first.dedup();
    second.sort_unstable();
    second.dedup();
    first == second
}

/// The check, running the operators its open chose, so a check can't run fewer than the task
/// opened with. Given `--operators` that come to another set, it's refused rather than run. A task
/// an older gate opened kept none: its checks choose as an open would.
fn under_the_opens_operators(parsed: &Parsed, open: &gate::State) -> Result<Parsed, Failure> {
    let (chosen_at_open, resolved) = if open.operators.is_empty() {
        gate_operators(parsed)?
    } else {
        let entries: Vec<String> = open.operators.split(',').map(str::to_string).collect();
        let resolved = crate::config::resolve(&entries, "the gate's operators")?;
        (open.operators.clone(), resolved)
    };
    if let Some(given) = &parsed.operators_given {
        if !same_set(&parsed.operators, &resolved) {
            return Err(Code::OptionValue.with(format!(
                "the gate opened with operators: {chosen_at_open}, and a check runs what the open \
                 chose: `mutastic gate close`, then `mutastic gate open --operators={}`, to choose \
                 again",
                chosen(given.split(','))
            )));
        }
    }
    let mut under = parsed.clone();
    under.operators = resolved;
    under.operators_chosen = chosen_at_open;
    Ok(under)
}

/// Keeps where the task starts; with a hook, once for each session, and at each later prompt takes
/// in the ignores the person made between turns. A hook's output is the agent's to read: it's told
/// the task is gated, and how to check its work as it goes.
fn gate_open(
    parsed: &Parsed,
    project: &workspace::Project,
    here: &std::path::Path,
    session: &str,
) -> Result<ExitCode, Failure> {
    let hooked = !parsed.hook.is_empty();
    let work = &project.mutastic_dir();
    let open =
        gate::State::read(work).filter(|state| !session.is_empty() && state.session == session);
    if let Some(open) = open.filter(|_| hooked) {
        // A later prompt: what the person ignored between turns is the task's to start from.
        if open.stopped.is_some() {
            open.prompted(&ignored_ids(here)?)
                .write(work)
                .map_err(crate::failure::disk)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let Some(base) = crate::since::git(here, &["rev-parse", "HEAD"]) else {
        return Err(Code::Git.with("the gate needs a git repository with a commit"));
    };
    let base = base.trim().to_string();
    let (operators, resolved) = gate_operators(parsed)?;
    // The tests as libtest lists them, each case its own, are counted in the background, so the
    // agent needn't wait for a build: a check reads the count, and until then the source's test
    // attributes stand in.
    let counting = gate_count::start(here, work, &gate::tree(here));
    let state = gate::State {
        session: session.to_string(),
        base: base.clone(),
        ignored: ignored_ids(here)?,
        baselined: Some(baseline::ids(here)),
        excluded: Some(configured_names(parsed)),
        shape: gate::shape_of(here),
        uncounted: if counting.is_empty() {
            "the count couldn't start".into()
        } else {
            String::new()
        },
        counting,
        operators: operators.clone(),
        ..gate::State::default()
    };
    state.write(work).map_err(crate::failure::disk)?;
    let run_flag = if same_set(&resolved, &parsed.run_operators) {
        String::new()
    } else {
        format!(" --operators={operators}")
    };
    stdout_line!(
        "mutastic gate: this task is gated from {} (operators: {operators}): before you finish, check the lines it changes with `mutastic run --since={base}{run_flag} --format=agent{}`; {}. {}",
        &base[..base.len().min(7)],
        crate::build_args::ending(),
        if hooked {
            "the gate checks them when you finish, so you needn't run `mutastic gate check` yourself"
        } else {
            "`mutastic gate check` says when it's done"
        },
        crate::report::NO_REWRITE
    );
    Ok(ExitCode::SUCCESS)
}

fn ignored_ids(here: &std::path::Path) -> Result<std::collections::BTreeSet<String>, Failure> {
    Ok(ignores::read(here)?
        .into_iter()
        .map(|entry| entry.id)
        .collect())
}

/// Whether the task is done: as a hook's answer, or as the exit status, with what's left.
fn gate_check(
    parsed: &Parsed,
    project: &workspace::Project,
    here: &std::path::Path,
    work: &std::path::Path,
    started: std::time::Instant,
) -> Result<ExitCode, Failure> {
    let hooked = !parsed.hook.is_empty();
    let Some(open) = gate::State::read(work) else {
        if !hooked {
            stderr_line!("mutastic gate: none open here: `mutastic gate open` starts one");
        }
        // Nothing gated: a hooked agent may stop.
        return Ok(ExitCode::from(if hooked { 0 } else { 2 }));
    };
    let parsed = &under_the_opens_operators(parsed, &open)?;
    let time = CheckTime {
        hooked,
        budget: gate_budget::Budget::of(|name| std::env::var(name).ok(), work)?,
        own_since: started,
    };
    let (open, waited) = counted(open, here, work, &time)?;
    // The check's own time, from here on: its wait for the count left out.
    let time = CheckTime {
        own_since: started + waited,
        ..time
    };
    let verdict = uncounted_note(&open, gate_verdict(parsed, project, here, &open, &time)?);
    let mut state = open.clone();
    state.red.extend(verdict.red.clone());
    // As a hook, a check that lets the agent stop notes what's ignored: what's ignored after it, and
    // before the next prompt, is the person's.
    let stopped = if hooked {
        Some(ignored_ids(here)?)
    } else {
        open.stopped.clone()
    };
    if verdict.passes {
        state.blocks = 0;
        state.tree.clear();
        state.stopped = stopped;
        state.write(work).map_err(crate::failure::disk)?;
        return Ok(gate_answer(hooked, &for_the_person(here, &state, verdict)));
    }
    // Sent back, unless, as a hook, it changed nothing since it last was, or it has had its tries:
    // then it's let stop, and the person told what's left.
    let tree = gate::tree(here);
    let unchanged = open.unchanged_since_blocked(&tree);
    state.blocks += 1;
    state.tree = tree;
    let handed_over = if hooked && unchanged {
        Some(format!(
            "mutastic gate: nothing changed since the agent was sent back, so it's over to you. {}",
            verdict.text
        ))
    } else if hooked && state.blocks > parsed.tries {
        Some(format!(
            "mutastic gate: the agent was sent back {} times, so it's over to you. {}",
            parsed.tries, verdict.text
        ))
    } else {
        None
    };
    let Some(text) = handed_over else {
        // Sent back, the agent has the turn: what it ignores now is its own.
        state.stopped = None;
        state.write(work).map_err(crate::failure::disk)?;
        return Ok(gate_answer(hooked, &verdict));
    };
    state.blocks = 0;
    state.tree.clear();
    state.stopped = stopped;
    state.write(work).map_err(crate::failure::disk)?;
    let answer = for_the_person(here, &open, gate::Verdict::pass(text));
    Ok(gate_answer(hooked, &answer))
}

/// What a check may spend, and since when its own time counts: see [`gate_budget`].
struct CheckTime {
    hooked: bool,
    budget: gate_budget::Budget,
    own_since: std::time::Instant,
}

impl CheckTime {
    /// As a hook, the hand-over of a check whose last run took longer than the hook allows: stopped
    /// by the hook, it would say nothing, and gate nothing.
    fn overrun(&self) -> Option<gate::Verdict> {
        (self.hooked && self.budget.overruns())
            .then(|| gate::Verdict::hand_over(self.budget.overrun()))
    }
}

/// The gate with the count of the tests the task started with read, once a check needs it, and
/// how long it waited: a task that changed nothing needs no count. A count that failed, or isn't
/// done within the wait, leaves the source's test attributes standing in, and says why. As a hook,
/// the wait is what the budget leaves for it, with a run as long as the last still to come.
fn counted(
    mut open: gate::State,
    here: &std::path::Path,
    work: &std::path::Path,
    time: &CheckTime,
) -> Result<(gate::State, std::time::Duration), Failure> {
    let no_wait = std::time::Duration::ZERO;
    if open.counting.is_empty() || open.shape.listed || gate::untouched(here, &open.base) {
        return Ok((open, no_wait));
    }
    if time.overrun().is_some() {
        // It hands over before it runs: the count is kept for the person's check.
        return Ok((open, no_wait));
    }
    let wait = if time.hooked {
        time.budget.count_wait_before_run(time.own_since.elapsed())
    } else {
        time.budget.count_wait
    };
    let waiting = std::time::Instant::now();
    match gate_count::wait(work, &open.counting, wait) {
        Ok(names) => open.shape = gate::Shape::listed(&names),
        Err(why) => {
            gate_count::stop(work);
            open.uncounted = why;
        }
    }
    open.counting.clear();
    open.write(work).map_err(crate::failure::disk)?;
    Ok((open, waiting.elapsed()))
}

/// A pass, saying so when the tests the task started with couldn't be counted as libtest lists
/// them, as the Java edition says it of its count.
fn uncounted_note(state: &gate::State, verdict: gate::Verdict) -> gate::Verdict {
    if !verdict.passes || verdict.handed_over || state.uncounted.is_empty() {
        return verdict;
    }
    gate::Verdict {
        text: format!(
            "{}. The tests the task started with couldn't be counted ({}), so the gate compared the test attributes in the source only",
            verdict.text,
            untrusted::value(&state.uncounted)
        ),
        ..verdict
    }
}

/// A pass or a hand-over, with the tests there when the task started that it changed what they
/// expect: the person's to check, since the score can't.
fn for_the_person(
    here: &std::path::Path,
    state: &gate::State,
    verdict: gate::Verdict,
) -> gate::Verdict {
    let changed = gate::changed_expectations(here, &state.base);
    if changed.is_empty() {
        return verdict;
    }
    let files: Vec<String> = changed.iter().map(|file| untrusted::value(file)).collect();
    gate::Verdict {
        text: format!(
            "{}\n\nThe task changed what tests that were there when it started expect, in the files below: check that's what you asked for\n\n{}",
            verdict.text,
            untrusted::fence(&files.join("\n"))
        ),
        ..verdict
    }
}

/// The verdict, as the hook's answer, or printed, with the exit status.
fn gate_answer(hooked: bool, verdict: &gate::Verdict) -> ExitCode {
    if hooked {
        stdout_line!("{}", gate::claude_hook(verdict));
        return ExitCode::SUCCESS;
    }
    stdout_line!("{}", verdict.text);
    if verdict.passes {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What the gate says of the task: done, or what's left.
fn gate_verdict(
    parsed: &Parsed,
    project: &workspace::Project,
    here: &std::path::Path,
    state: &gate::State,
    time: &CheckTime,
) -> Result<gate::Verdict, Failure> {
    let untouched = gate::untouched(here, &state.base);
    // The tests there now, by the names a run gives them, where a check below needs them.
    let names = if !state.red.is_empty() || (state.shape.listed && !untouched) {
        Some(gate::listed(project)?)
    } else {
        None
    };
    // First: taking the test away may leave no line changed.
    let gone = names
        .as_ref()
        .map(|names| gate::gone(&state.red, names, here))
        .unwrap_or_default();
    if !gone.is_empty() {
        let one = gone.len() == 1;
        let names: Vec<String> = gone.iter().map(|test| untrusted::value(test)).collect();
        return Ok(gate::Verdict::block(format!(
            "mutastic gate: {} failed at an earlier check, and {} gone now. Put {} back: the gate doesn't pass a task by taking a failing test away. Leave a failing test in place and make the code pass it, unless the spec or plan is what's wrong, in which case say so and stop\n\n{}",
            if one {
                "the test named below".to_string()
            } else {
                format!("the {} tests named below", gone.len())
            },
            if one { "it's" } else { "they're" },
            if one { "it" } else { "them" },
            untrusted::fence(&names.join("\n"))
        )));
    }
    // Whatever lines it changed: a task that only ignores a mutant itself changes none mutastic
    // mutates, and mustn't pass for it. Checked even on a tree git sees as untouched, which it is
    // when the project's git ignores `.mutastic/`.
    let added: Vec<String> = ignored_ids(here)?
        .difference(&state.ignored)
        .cloned()
        .collect();
    if !added.is_empty() {
        return Ok(gate::Verdict::block(format!(
            "mutastic gate: the task ignored {} itself, and whether a mutant is worth a test is a person's call. Take it back with `mutastic ignore --remove ID`, and propose it instead: `mutastic ignore ID --propose --as=KIND --reason=\"…\"`",
            ids_shown(&added)
        )));
    }
    // A test the task left out under `exclude-tests:` itself is a test taken away: leaving one out
    // is a person's call. A file an older gate wrote kept no list, and nothing is compared.
    if let Some(opened) = &state.excluded {
        let added: Vec<String> = configured_names(parsed)
            .difference(opened)
            .cloned()
            .collect();
        if !added.is_empty() {
            return Ok(gate::Verdict::block(self_excluded(&added)));
        }
    }
    // Compared with the baseline when the gate opened, not the start commit's: where git ignores
    // `.mutastic/`, the commit has none, and every older entry would look like the task's.
    let opened = state
        .baselined
        .clone()
        .unwrap_or_else(|| baseline::ids_at(here, &state.base));
    let older = baseline::ids(here);
    let baselined: Vec<String> = older.difference(&opened).cloned().collect();
    if !baselined.is_empty() {
        let one = baselined.len() == 1;
        return Ok(gate::Verdict::block(format!(
            "mutastic gate: the task added {} to {} itself, and whether a miss is the project's backlog is a person's call. Take {} out, and write the test, or propose ignoring it: `mutastic ignore ID --propose --as=KIND --reason=\"…\"`",
            ids_shown(&baselined),
            baseline::FILE,
            if one { "it" } else { "them" }
        )));
    }
    // A task that changed nothing else can't have taken a test away or broken one.
    if untouched {
        return Ok(gate::Verdict::pass(
            "mutastic gate: passed: the task changed no lines mutastic mutates".into(),
        ));
    }
    let now = match &names {
        Some(names) if state.shape.listed => gate::Shape::listed(names),
        _ => gate::shape_of(here),
    };
    let before = state.shape;
    if now.fewer_than(&before) {
        return Ok(gate::Verdict::block(format!(
            "mutastic gate: fewer tests run than when the task started ({}, {} ignored; now {}, {} ignored). Put them back: the gate doesn't pass a change by taking tests away",
            before.tests, before.disabled, now.tests, now.disabled
        )));
    }
    let changed = crate::since::changed_since(here, &state.base)?;
    let found = engine::find_all(project);
    let ours = found.files.iter().any(|file| {
        std::fs::canonicalize(project.workspace.join(&file.path))
            .is_ok_and(|path| changed.lines.contains_key(&path))
    });
    if let Some(overrun) = time.overrun() {
        return Ok(overrun);
    }
    if !ours {
        // A change to a test, a build file or a test's data may still break a test, so they run.
        return match gate_run(parsed, project, changed, time) {
            Ok(_) => Ok(gate::Verdict::pass(
                "mutastic gate: passed: the tests pass, and the task changed no lines mutastic mutates"
                    .into(),
            )),
            Err(error) => red_verdict(here, state, &error),
        };
    }
    let mut report = match gate_run(parsed, project, changed, time) {
        Ok(report) => report,
        Err(error) => return red_verdict(here, state, &error),
    };
    if !report.failing_alone().is_empty() {
        return Ok(gate::Verdict::block(gate::false_caught(&report)));
    }
    let proposed: std::collections::BTreeSet<String> = ignores::proposed(here)?
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    // A miss the baseline had before the task is the project's backlog, not the task's.
    let ids_with = |status: Status| -> Vec<String> {
        report
            .results
            .iter()
            .filter(|r| r.status == status)
            .map(|r| report.found.mutants[r.mutant].id.clone())
            .filter(|id| !older.contains(id))
            .collect()
    };
    let backlog = report
        .results
        .iter()
        .filter(|r| baseline::uncaught(r))
        .filter(|r| older.contains(&report.found.mutants[r.mutant].id))
        .count();
    let (survived, uncovered) = (ids_with(Status::Survived), ids_with(Status::NoCoverage));
    let missed: Vec<String> = survived.iter().chain(&uncovered).cloned().collect();
    let open = |ids: &[String]| -> Vec<String> {
        ids.iter()
            .filter(|id| !proposed.contains(*id))
            .cloned()
            .collect()
    };
    let (open_missed, open_uncovered) = (open(&survived), open(&uncovered));
    if open_missed.is_empty() && open_uncovered.is_empty() {
        let caught = report.count(Status::Killed) + report.count(Status::Timeout);
        let scored = report.results.len() - report.count(Status::Ignored);
        let waiting = if missed.is_empty() {
            String::new()
        } else {
            format!(
                "; the rest wait for a person, proposed in .mutastic/proposals.yaml: {}",
                missed.join(", ")
            )
        };
        let backlog = if backlog == 0 {
            String::new()
        } else {
            format!(
                "; {backlog}, missed before the task and in {}, {} the project's backlog, not the task's",
                baseline::FILE,
                if backlog == 1 { "is" } else { "are" }
            )
        };
        if scored == 0 {
            return Ok(gate::Verdict::pass(
                format!(
                    "mutastic gate: passed: the tests pass, and the lines the task changed hold no mutant to run (operators: {})",
                    parsed.operators_chosen
                ),
            ));
        }
        return Ok(gate::Verdict::pass(format!(
            "mutastic gate: passed: the tests {} on the lines the task changed (operators: {}){waiting}{backlog}",
            command::catches(caught, scored),
            parsed.operators_chosen
        )));
    }
    let waiting: Vec<String> = missed
        .iter()
        .filter(|id| proposed.contains(*id))
        .cloned()
        .collect();
    // The cards are for what holds the gate: a proposed mutant waits on a person, not the agent.
    report.results.retain(|r| {
        let id = &report.found.mutants[r.mutant].id;
        !older.contains(id)
            && (!proposed.contains(id)
                || !matches!(r.status, Status::Survived | Status::NoCoverage))
    });
    let cards: String = report::render(&report, Format::Agent, Style::default())
        .lines()
        .skip_while(|line| line.starts_with("mutastic: "))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(gate::Verdict::block(format!(
        "{}\n\n{cards}",
        gate::held_by(
            &open_missed,
            &open_uncovered,
            &waiting,
            &parsed.operators_chosen
        )
    )))
}

/// The gate's run of the lines the task changed. It always builds and runs the tests, as
/// `--force-coverage` does: a change with no mutant on its lines (a constant, an import, a log line)
/// can still break a test, and the gate mustn't pass it.
fn gate_run(
    parsed: &Parsed,
    project: &workspace::Project,
    changed: crate::since::ChangedLines,
    time: &CheckTime,
) -> Result<engine::Report, Failure> {
    let mut options = options(parsed, Vec::new());
    options.since = Some(changed);
    options.force_coverage = true;
    // A watched test's catch counts only if it repeats, so the gate never passes on a lucky one.
    watching(&mut options, project);
    let progress = Progress::start(Shown::None, Style::default(), (false, parsed.workers), None);
    let report = engine::run(project, &options, &|step| progress.step(step));
    // Red or not, it ran: how long it took is the next check's estimate of its own.
    gate_budget::ran(&project.mutastic_dir(), time.own_since.elapsed());
    report
}

/// Tests that fail before any mutant, each time they run. One that was there when the task
/// started is most likely broken by the change, and rewriting what it expects would pass a wrong
/// change: the agent is told to find out which is wrong, and to ask. The gate remembers them, so
/// taking one away later holds the gate. The words are the Java edition's.
fn red_verdict(
    here: &std::path::Path,
    state: &gate::State,
    failure: &Failure,
) -> Result<gate::Verdict, Failure> {
    let Some((failing, error)) = crate::flaky::failing_tests(&failure.message) else {
        return Err(failure.clone());
    };
    // `the tests fail without any mutant: a (it timed out), b; their output is in <log>`: the
    // tests' names are the project's, so they're named in a fence, after what to do.
    let (listed, log) = error
        .strip_prefix("the tests fail without any mutant: ")
        .and_then(|rest| rest.rsplit_once("; their output is in "))
        .unwrap_or_default();
    let before: Vec<&String> = failing
        .iter()
        .filter(|test| {
            let name = gate::function_of(test, here);
            crate::since::git(here, &["grep", "-q", "-w", &name, &state.base, "--", "."]).is_some()
        })
        .collect();
    let named: Vec<String> = crate::flaky::listed(listed)
        .into_iter()
        .map(|test| {
            let name = test.split(' ').next().unwrap_or(test);
            let there = if before.iter().any(|was| was.as_str() == name) {
                " (there when the task started)"
            } else {
                ""
            };
            format!("{}{there}", untrusted::value(test))
        })
        .collect();
    let fenced = untrusted::fence(&named.join("\n"));
    let log = untrusted::value(log);
    let text = if before.is_empty() {
        format!(
            "mutastic gate: the tests named below fail without any mutant; their output is in {log}. Make them pass first, unless the spec or plan is what's wrong, in which case say so and stop. Either way, leave a failing test in place: the gate doesn't pass a task by taking it away\n\n{fenced}"
        )
    } else {
        let one = before.len() == 1;
        format!(
            "mutastic gate: the tests named below fail without any mutant; their output is in {log}.\n\n{} there when the task started, marked so below: if {} passed then, the task's change broke {}. Find out whether the change or the test is wrong. Don't change what a test expects, or take it away, to make it pass unless the task asked for that behaviour, and if you're not sure, ask\n\n{fenced}",
            if one {
                "One was".to_string()
            } else {
                format!("{} were", before.len())
            },
            if one { "it" } else { "they" },
            if one { "it" } else { "them" }
        )
    };
    Ok(gate::Verdict {
        red: gate::remember(&failing, here),
        ..gate::Verdict::block(text)
    })
}

/// Ids from a file the project keeps (ignores, a baseline), as a message names them: each
/// [`untrusted::value`]d, since nothing but mutastic checks what's in them.
/// The tests mutastic.yaml's `exclude-tests:` leaves out, by name.
fn configured_names(parsed: &Parsed) -> std::collections::BTreeSet<String> {
    parsed
        .configured_tests
        .iter()
        .map(|test| test.test.clone())
        .collect()
}

/// What the gate says of tests the task left out under `exclude-tests:` itself.
fn self_excluded(added: &[String]) -> String {
    let one = added.len() == 1;
    format!(
        "mutastic gate: the task left out {} under exclude-tests: in mutastic.yaml itself, which takes {} away, and leaving a test out is a person's call. Take {} back out of the list and leave the test in place: find out whether the change or the test is wrong, then tell the person, or propose leaving it out, for them to decide",
        ids_shown(added),
        if one { "a test" } else { "tests" },
        if one { "it" } else { "them" }
    )
}

fn ids_shown(ids: &[String]) -> String {
    ids.iter()
        .map(|id| untrusted::value(id))
        .collect::<Vec<_>>()
        .join(", ")
}

fn mutants(parsed: &Parsed) -> Result<ExitCode, Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let project = Rust.read(dir)?;
    let estimates = if parsed.estimate {
        measured_estimates(parsed, &project)?
    } else if parsed.operators_given.is_some() {
        vec![recorded_estimate(parsed, &project)?]
    } else {
        Vec::new()
    };
    let found = engine::find_with(&project, &parsed.operators, parsed.own.unsafe_mode);
    let mut listed: Vec<&crate::sites::Mutant> = if parsed.at.is_empty() {
        found.mutants.iter().collect()
    } else {
        let lines = crate::at::files(&parsed.at, &project, &found)?;
        let on = crate::at::on(&lines, &found, |_| true, &project.given)?;
        found
            .mutants
            .iter()
            .filter(|mutant| on.contains(&mutant.id))
            .collect()
    };
    by_place(&mut listed);
    for mutant in &listed {
        let function = &found.functions[mutant.function];
        stdout_line!(
            "{} {}:{}:{} {} {} in {}{}",
            mutant.id,
            untrusted::value(&mutant.file.display().to_string()),
            mutant.line,
            mutant.column,
            mutant.operator,
            untrusted::escape(&crate::words::plain(
                &crate::words::advise(mutant, &function.name, &Default::default()).change
            )),
            untrusted::value(&function.path),
            mutant
                .near_unsafe
                .map(|near| format!(" (near unsafe: {near})"))
                .unwrap_or_default()
        );
    }
    for estimate in &estimates {
        stdout_line!("{estimate}");
    }
    stdout_line!("{}", crate::amounts::count(listed.len(), "mutant"));
    // What wasn't mutated is counted over the package, not the lines `--at` asked for.
    if !parsed.at.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    if found.not_mutated_unsafe > 0 {
        stdout_line!(
            "not mutated: unsafe ({}): --unsafe=enclosing or --unsafe=all includes them",
            found.not_mutated_unsafe
        );
    }
    for (cfg, count) in &found.not_built {
        stdout_line!("not built here: `{}` ({count})", untrusted::value(cfg));
    }
    Ok(ExitCode::SUCCESS)
}

/// `mutants`' order, as every edition lists them (the contract's decision 34): by file, then line,
/// then column, as each line shows them, and mutants at one place in the order they were found.
fn by_place(mutants: &mut [&crate::sites::Mutant]) {
    mutants.sort_by(|a, b| {
        (&a.file, a.line, a.column, a.ordinal).cmp(&(&b.file, b.line, b.column, b.ordinal))
    });
}

/// Where a package's tests' times are kept: beside its last run's record.
fn test_times_file(project: &workspace::Project) -> std::path::PathBuf {
    project.mutastic_dir().join(test_times::FILE)
}

/// Keeps what a whole run's coverage pass measured, for `mutants --operators` to estimate from. An
/// estimate is a convenience: a record that can't be written leaves the next one saying there's
/// none, and the run goes on.
fn keep_test_times(report: &engine::Report) {
    let record = TestTimes {
        kind: test_times::Kind::Run,
        at: report::files::utc(report.started),
        operators: test_times::joined(&report.operators),
        code: test_times::code(&report.found),
        base: report.found.mutants.iter().map(|m| m.id.clone()).collect(),
        sites: report.measured.clone(),
    };
    let _ = record.write(&test_times_file(&report.project));
}

/// `mutants --operators=…`: what the set listed adds to the tests' time over the last run's, from
/// its record, or why there's no estimate. Nothing is built or run.
fn recorded_estimate(parsed: &Parsed, project: &workspace::Project) -> Result<String, Failure> {
    let Some(record) = TestTimes::read(&test_times_file(project)) else {
        return Ok(test_times::NO_RECORD.to_string());
    };
    // As a run would find them, with the project's ignores and rules: a skipped mutant costs
    // nothing.
    let (found, _) = engine::find_for_run(project, &options(parsed, Vec::new()))?;
    let now = test_times::Now {
        code: &test_times::code(&found),
        configured: &test_times::joined(&parsed.run_operators),
        mutants: &found.mutants,
    };
    Ok(record.against(&now, command::set_named::<Rust>))
}

/// `mutants --estimate`: one coverage pass with every mutant's site measured and no mutant run,
/// kept as the record the next `mutants --operators` estimates from, then what each of the
/// defaults, stronger and all would take.
fn measured_estimates(
    parsed: &Parsed,
    project: &workspace::Project,
) -> Result<Vec<String>, Failure> {
    let started = std::time::SystemTime::now();
    let progress = start(parsed, false);
    progress.package(&project.package);
    let under = |set: &str| -> Result<Options, Failure> {
        let mut options = options(parsed, Vec::new());
        options.operators = cli::operators::<Rust>(set)?;
        Ok(options)
    };
    let sites = engine::estimate(project, &under("all")?, &|step| progress.step(step))?;
    progress.finished();
    let mut configured = options(parsed, Vec::new());
    configured.operators = parsed.run_operators.clone();
    let (base, _) = engine::find_for_run(project, &configured)?;
    let record = TestTimes {
        kind: test_times::Kind::CoveragePass,
        at: report::files::utc(started),
        operators: test_times::joined(&parsed.run_operators),
        code: test_times::code(&base),
        base: base.mutants.iter().map(|m| m.id.clone()).collect(),
        sites,
    };
    let _ = record.write(&test_times_file(project));
    ["defaults", "stronger", "all"]
        .into_iter()
        .map(|set| {
            let (found, _) = engine::find_for_run(project, &under(set)?)?;
            Ok(record.whole_set(set, &found.mutants))
        })
        .collect()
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
