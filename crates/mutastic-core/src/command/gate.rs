//! `gate open`, `gate check` and `gate close`, as every edition runs them: an agent's task held
//! to the mutants its change made, as the Java edition holds it (see [`crate::gate`]).

#![expect(
    clippy::disallowed_methods,
    reason = "a hooked check reads its budget and the agent's session"
)]

use std::process::ExitCode;

use super::{Commanding, Parsed, Progress};
use tastic_output::untrusted;

use crate::cli::{chosen, gate_action};
use crate::failure::{Code, Failure};
use crate::progress::Shown;
use crate::project::Project;
use crate::report::Style;
use crate::report::{self, Format};
use crate::run::Report;
use crate::status::Status;

/// Every test the project has now, from its build in mutastic's copy with no mutant in: what the
/// gate counts and looks tests up by, as a run names them.
pub fn listed<E: Commanding>(project: &Project<E>) -> Result<crate::gate::Names, Failure> {
    let edition = E::default();
    let found = edition.find_all(project)?;
    let none = std::collections::BTreeSet::new();
    let built = edition.build(project, &found, &none, &none, &|_| {})?;
    edition.names(
        &built.artifacts,
        &project.copy_dir().join(&project.package_dir),
    )
}

/// `gate open`, `gate check` or `gate close`, as the Java edition's: see `gate`.
pub fn gate_command<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    // A hooked check's budget counts from here.
    let started = std::time::Instant::now();
    let action = gate_action(parsed)?.to_string();
    if parsed.help {
        stdout_line!("{}", crate::cli::gate_help::<E>(&action)?);
        return Ok(ExitCode::SUCCESS);
    }
    let dir = parsed.positional.get(1).map_or(".", String::as_str);
    let hooked = !parsed.hook.is_empty();
    // A hook runs in whatever project the agent is in: where mutastic reads no Cargo package,
    // there's nothing to gate, and it says nothing.
    let project = match E::default().read(dir) {
        Ok(project) => project,
        Err(_) if hooked => return Ok(ExitCode::SUCCESS),
        Err(error) => return Err(error),
    };
    let session = if hooked {
        let mut input = String::new();
        let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
        crate::gate::session(&input)
    } else {
        String::new()
    };
    let work = project.mutastic_dir();
    let here = std::path::Path::new(dir);
    match action.as_str() {
        "open" => gate_open::<E>(parsed, &project, here, &session),
        "close" => {
            crate::gate_count::stop(&work);
            let closed = crate::gate::State::close(&work);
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
        _ => gate_check::<E>(parsed, &project, here, &work, started),
    }
}

/// The operators a gated task runs, chosen when it opens, as chosen and resolved: `--operators`,
/// else `mutastic.yaml`'s `gate:` `operators:`, else its `operators:`, else the defaults. Checked
/// here, so a set the project doesn't have is said at the open, where it was chosen.
fn gate_operators<E: Commanding>(
    parsed: &Parsed<E>,
) -> Result<(String, Vec<&'static str>), Failure> {
    if parsed.operators_given.is_none() && !parsed.gate_configured.is_empty() {
        let resolved = crate::config::resolve_from::<E>(
            &parsed.gate_configured,
            &parsed.gate_configured_from,
        )?;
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
fn under_the_opens_operators<E: Commanding>(
    parsed: &Parsed<E>,
    open: &crate::gate::State,
) -> Result<Parsed<E>, Failure> {
    let (chosen_at_open, resolved) = if open.operators.is_empty() {
        gate_operators::<E>(parsed)?
    } else {
        let entries: Vec<String> = open.operators.split(',').map(str::to_string).collect();
        let resolved = crate::config::resolve::<E>(&entries, "the gate's operators")?;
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
fn gate_open<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    here: &std::path::Path,
    session: &str,
) -> Result<ExitCode, Failure> {
    let hooked = !parsed.hook.is_empty();
    let work = &project.mutastic_dir();
    let open = crate::gate::State::read(work)
        .filter(|state| !session.is_empty() && state.session == session);
    if let Some(open) = open.filter(|_| hooked) {
        // A later prompt: what the person ignored between turns is the task's to start from.
        if open.stopped.is_some() {
            open.prompted(&ignored_ids(here)?)
                .write(work)
                .map_err(crate::failure::disk)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let base = crate::since::committed(here, crate::failure::NeedsGit::Gate)?;
    let (operators, resolved) = gate_operators::<E>(parsed)?;
    // The tests as the test library lists them, each case its own, are counted in the background, so the
    // agent needn't wait for a build: a check reads the count, and until then the source's test
    // attributes stand in.
    let counting = crate::gate_count::start::<E>(here, work, &crate::gate::tree(here));
    let state = crate::gate::State {
        session: session.to_string(),
        base: base.clone(),
        ignored: ignored_ids(here)?,
        baselined: Some(crate::baseline::ids(here)),
        excluded: Some(configured_names::<E>(parsed)),
        shape: crate::gate::Shape::of::<E>(here),
        written: Some(crate::gate::written::<E>(here)),
        uncounted: if counting.is_empty() {
            "the count couldn't start".into()
        } else {
            String::new()
        },
        counting,
        operators: operators.clone(),
        ..crate::gate::State::default()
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
        E::ending(),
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
    Ok(crate::ignores::read(here)?
        .into_iter()
        .map(|entry| entry.id)
        .collect())
}

/// Whether the task is done: as a hook's answer, or as the exit status, with what's left.
fn gate_check<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    here: &std::path::Path,
    work: &std::path::Path,
    started: std::time::Instant,
) -> Result<ExitCode, Failure> {
    let hooked = !parsed.hook.is_empty();
    let Some(open) = crate::gate::State::read(work) else {
        if !hooked {
            stderr_line!("mutastic gate: none open here: `mutastic gate open` starts one");
        }
        // Nothing gated: a hooked agent may stop.
        return Ok(ExitCode::from(if hooked { 0 } else { 2 }));
    };
    let parsed = &under_the_opens_operators::<E>(parsed, &open)?;
    let time = CheckTime {
        hooked,
        budget: crate::gate_budget::Budget::of(|name| std::env::var(name).ok(), work)?,
        own_since: started,
    };
    let (open, waited) = counted::<E>(open, here, work, &time)?;
    // The check's own time, from here on: its wait for the count left out.
    let time = CheckTime {
        own_since: started + waited,
        ..time
    };
    let verdict = uncounted_note(
        &open,
        gate_verdict::<E>(parsed, project, here, &open, &time)?,
    );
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
        return Ok(gate_answer(
            hooked,
            &for_the_person::<E>(here, &state, verdict),
        ));
    }
    // Sent back, unless, as a hook, it changed nothing since it last was, or it has had its tries:
    // then it's let stop, and the person told what's left.
    let tree = crate::gate::tree(here);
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
    let answer = for_the_person::<E>(here, &open, crate::gate::Verdict::pass(text));
    Ok(gate_answer(hooked, &answer))
}

/// What a check may spend, and since when its own time counts: see [`gate_budget`].
struct CheckTime {
    hooked: bool,
    budget: crate::gate_budget::Budget,
    own_since: std::time::Instant,
}

impl CheckTime {
    /// As a hook, the hand-over of a check whose last run took longer than the hook allows: stopped
    /// by the hook, it would say nothing, and gate nothing.
    fn overrun(&self) -> Option<crate::gate::Verdict> {
        (self.hooked && self.budget.overruns())
            .then(|| crate::gate::Verdict::hand_over(self.budget.overrun()))
    }
}

/// The gate with the count of the tests the task started with read, once a check needs it, and
/// how long it waited: a task that changed nothing needs no count. A count that failed, or isn't
/// done within the wait, leaves the source's test attributes standing in, and says why. As a hook,
/// the wait is what the budget leaves for it, with a run as long as the last still to come.
fn counted<E: Commanding>(
    mut open: crate::gate::State,
    here: &std::path::Path,
    work: &std::path::Path,
    time: &CheckTime,
) -> Result<(crate::gate::State, std::time::Duration), Failure> {
    let no_wait = std::time::Duration::ZERO;
    if open.counting.is_empty() || open.shape.listed || crate::gate::untouched(here, &open.base) {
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
    match crate::gate_count::wait(work, &open.counting, wait) {
        Ok(names) => {
            open.shape = crate::gate::Shape::listed(&names);
            if let Some(written) = &open.written {
                open.started = crate::gate::running::<E>(&names, written);
            }
        }
        Err(why) => {
            crate::gate_count::stop(work);
            open.uncounted = why;
        }
    }
    open.counting.clear();
    open.write(work).map_err(crate::failure::disk)?;
    Ok((open, waiting.elapsed()))
}

/// A pass, saying so when the tests the task started with couldn't be counted as the test library lists
/// them, as the Java edition says it of its count.
fn uncounted_note(
    state: &crate::gate::State,
    verdict: crate::gate::Verdict,
) -> crate::gate::Verdict {
    if !verdict.passes || verdict.handed_over || state.uncounted.is_empty() {
        return verdict;
    }
    crate::gate::Verdict {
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
fn for_the_person<E: Commanding>(
    here: &std::path::Path,
    state: &crate::gate::State,
    verdict: crate::gate::Verdict,
) -> crate::gate::Verdict {
    let changed = crate::gate::changed_expectations::<E>(here, &state.base);
    if changed.is_empty() {
        return verdict;
    }
    let files: Vec<String> = changed.iter().map(|file| untrusted::value(file)).collect();
    crate::gate::Verdict {
        text: format!(
            "{}\n\nThe task changed what tests that were there when it started expect, in the files below: check that's what you asked for\n\n{}",
            verdict.text,
            untrusted::fence(&files.join("\n"))
        ),
        ..verdict
    }
}

/// The verdict, as the hook's answer, or printed, with the exit status.
fn gate_answer(hooked: bool, verdict: &crate::gate::Verdict) -> ExitCode {
    if hooked {
        stdout_line!("{}", crate::gate::claude_hook(verdict));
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
fn gate_verdict<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    here: &std::path::Path,
    state: &crate::gate::State,
    time: &CheckTime,
) -> Result<crate::gate::Verdict, Failure> {
    let untouched = crate::gate::untouched(here, &state.base);
    // The tests there now, by the names a run gives them, where a check below needs them.
    let names = if !state.red.is_empty() || (state.shape.listed && !untouched) {
        Some(crate::command::gate::listed::<E>(project)?)
    } else {
        None
    };
    // First: taking the test away may leave no line changed.
    let gone = names
        .as_ref()
        .map(|names| crate::gate::gone::<E>(&state.red, names, here))
        .unwrap_or_default();
    if !gone.is_empty() {
        let one = gone.len() == 1;
        let names: Vec<String> = gone.iter().map(|test| untrusted::value(test)).collect();
        return Ok(crate::gate::Verdict::block(format!(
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
        return Ok(crate::gate::Verdict::block(format!(
            "mutastic gate: the task ignored {} itself, and whether a mutant is worth a test is a person's call. Take it back with `mutastic ignore --remove ID`, and propose it instead: `mutastic ignore ID --propose --as=KIND --reason=\"…\"`",
            ids_shown(&added)
        )));
    }
    // A test the task left out under `exclude-tests:` itself is a test taken away: leaving one out
    // is a person's call. A file an older gate wrote kept no list, and nothing is compared.
    if let Some(opened) = &state.excluded {
        let added: Vec<String> = configured_names::<E>(parsed)
            .difference(opened)
            .cloned()
            .collect();
        if !added.is_empty() {
            return Ok(crate::gate::Verdict::block(self_excluded(&added)));
        }
    }
    // Compared with the baseline when the gate opened, not the start commit's: where git ignores
    // `.mutastic/`, the commit has none, and every older entry would look like the task's.
    let opened = state
        .baselined
        .clone()
        .unwrap_or_else(|| crate::baseline::ids_at(here, &state.base));
    let older = crate::baseline::ids(here);
    let baselined: Vec<String> = older.difference(&opened).cloned().collect();
    if !baselined.is_empty() {
        let one = baselined.len() == 1;
        return Ok(crate::gate::Verdict::block(format!(
            "mutastic gate: the task added {} to {} itself, and whether a miss is the project's backlog is a person's call. Take {} out, and write the test, or propose ignoring it: `mutastic ignore ID --propose --as=KIND --reason=\"…\"`",
            ids_shown(&baselined),
            crate::baseline::FILE,
            if one { "it" } else { "them" }
        )));
    }
    // A task that changed nothing else can't have taken a test away or broken one.
    if untouched {
        return Ok(crate::gate::Verdict::pass(
            "mutastic gate: passed: the task changed no lines mutastic mutates".into(),
        ));
    }
    let now = match &names {
        Some(names) if state.shape.listed => crate::gate::Shape::listed(names),
        _ => crate::gate::Shape::of::<E>(here),
    };
    let before = state.shape;
    if now.fewer_than(&before) {
        return Ok(crate::gate::Verdict::block(format!(
            "mutastic gate: fewer tests run than when the task started ({}, {} ignored; now {}, {} ignored). Put them back: the gate doesn't pass a change by taking tests away",
            before.tests, before.disabled, now.tests, now.disabled
        )));
    }
    if let Some(written) = &state.written {
        let sources = crate::gate::written::<E>(here);
        let (before, now) = match &names {
            Some(names) if state.shape.listed => (
                state.started.clone(),
                crate::gate::running::<E>(names, &sources),
            ),
            _ => (
                crate::gate::unlisted(written),
                crate::gate::unlisted(&sources),
            ),
        };
        let taken = crate::gate::taken_away::<E>(&before, &now);
        if !taken.is_empty() {
            return Ok(crate::gate::Verdict::block(taken_away(&taken)));
        }
    }
    let changed = E::changed_since(here, &state.base)?;
    let found = E::default().find_all(project)?;
    let ours = found.files.iter().any(|file| {
        std::fs::canonicalize(project.workspace.join(&file.path))
            .is_ok_and(|path| changed.lines.contains_key(&path))
    });
    if let Some(overrun) = time.overrun() {
        return Ok(overrun);
    }
    if !ours {
        // A change to a test, a build file or a test's data may still break a test, so they run.
        return match gate_run::<E>(parsed, project, changed, time) {
            Ok(_) => Ok(crate::gate::Verdict::pass(
                "mutastic gate: passed: the tests pass, and the task changed no lines mutastic mutates"
                    .into(),
            )),
            Err(error) => red_verdict::<E>(here, state, &error),
        };
    }
    let mut report = match gate_run::<E>(parsed, project, changed, time) {
        Ok(report) => report,
        Err(error) => return red_verdict::<E>(here, state, &error),
    };
    if !report.failing_alone().is_empty() {
        return Ok(crate::gate::Verdict::block(crate::gate::false_caught(
            &report,
        )));
    }
    let proposed: std::collections::BTreeSet<String> = crate::ignores::proposed(here)?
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
        .filter(|r| crate::baseline::uncaught(r))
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
                crate::baseline::FILE,
                if backlog == 1 { "is" } else { "are" }
            )
        };
        if scored == 0 {
            return Ok(crate::gate::Verdict::pass(
                format!(
                    "mutastic gate: passed: the tests pass, and the lines the task changed hold no mutant to run (operators: {})",
                    parsed.operators_chosen
                ),
            ));
        }
        return Ok(crate::gate::Verdict::pass(format!(
            "mutastic gate: passed: the tests {} on the lines the task changed (operators: {}){waiting}{backlog}",
            crate::command::catches(caught, scored),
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
    Ok(crate::gate::Verdict::block(format!(
        "{}\n\n{cards}",
        crate::gate::held_by(
            &open_missed,
            &open_uncovered,
            &waiting,
            &parsed.operators_chosen
        )
    )))
}

/// Tests that ran when the task started and don't now, though it added as many: which they are.
fn taken_away(taken: &[String]) -> String {
    let one = taken.len() == 1;
    let named: Vec<String> = taken.iter().map(|test| untrusted::value(test)).collect();
    format!(
        "mutastic gate: {} there when the task started, and {} since taken away or turned off. Put {} back: the gate doesn't pass a change by taking tests away, whatever tests it adds. A test you renamed and rewrote counts as taken away: give it back its old name. If the task asked for {} to go, say so and stop\n\n{}",
        if one {
            "the test named below was".to_string()
        } else {
            format!("the {} tests named below were", taken.len())
        },
        if one { "was" } else { "were" },
        if one { "it" } else { "them" },
        if one { "it" } else { "them" },
        untrusted::fence(&named.join("\n"))
    )
}

/// The gate's run of the lines the task changed. It always builds and runs the tests, as
/// `--force-coverage` does: a change with no mutant on its lines (a constant, an import, a log line)
/// can still break a test, and the gate mustn't pass it.
fn gate_run<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
    changed: crate::since::ChangedLines,
    time: &CheckTime,
) -> Result<Report<E>, Failure> {
    let mut options = crate::command::options::<E>(parsed, Vec::new());
    options.since = Some(changed);
    options.force_coverage = true;
    // A watched test's catch counts only if it repeats, so the gate never passes on a lucky one.
    crate::command::watching::<E>(&mut options, project);
    let progress = Progress::start(Shown::None, Style::default(), (false, parsed.workers), None);
    let report = crate::engine::run(&E::default(), project, &options, &|step| {
        progress.step(step)
    });
    // Red or not, it ran: how long it took is the next check's estimate of its own.
    crate::gate_budget::ran(&project.mutastic_dir(), time.own_since.elapsed());
    report
}

/// Tests that fail before any mutant, each time they run. One that was there when the task
/// started is most likely broken by the change, and rewriting what it expects would pass a wrong
/// change: the agent is told to find out which is wrong, and to ask. The gate remembers them, so
/// taking one away later holds the gate. The words are the Java edition's.
fn red_verdict<E: Commanding>(
    here: &std::path::Path,
    state: &crate::gate::State,
    failure: &Failure,
) -> Result<crate::gate::Verdict, Failure> {
    let Some((failing, error)) = E::failing_tests(&failure.message) else {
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
            let name = crate::gate::function_of::<E>(test, here);
            crate::since::git(here, &["grep", "-q", "-w", &name, &state.base, "--", "."]).is_some()
        })
        .collect();
    let named: Vec<String> = E::listed_tests(listed)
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
    Ok(crate::gate::Verdict {
        red: crate::gate::remember::<E>(&failing, here),
        ..crate::gate::Verdict::block(text)
    })
}

/// Ids from a file the project keeps (ignores, a baseline), as a message names them: each
/// [`untrusted::value`]d, since nothing but mutastic checks what's in them.
/// The tests mutastic.yaml's `exclude-tests:` leaves out, by name.
fn configured_names<E: Commanding>(parsed: &Parsed<E>) -> std::collections::BTreeSet<String> {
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
