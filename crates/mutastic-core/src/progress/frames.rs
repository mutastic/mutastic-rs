//! What progress says, as text: pure functions of what the run is doing, how long it's been, the
//! spinner's frame and the terminal's width, so each can be tested as text. `PROGRESS.md` is the
//! contract.

use std::borrow::Cow;
use std::time::Duration;

use crate::amounts::count;
use crate::report::Style;
pub use tastic_output::progress::{fit, width};

/// The coverage pass's last step: each test binary's tests run together, one at a time in
/// declaration order, with no mutant in, to find the tests that depend on their order.
pub const ORDER: &str = "running each test binary's tests in order";

/// What the run is doing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Reading the package and finding its mutants.
    Reading,
    /// The build tool's round: its step, `check` or `build` for Cargo, its number, the units
    /// finished and the latest it started.
    Building {
        /// The build's step, in the build tool's word.
        step: String,
        /// The round, from 1.
        round: usize,
        /// The units the step has finished.
        units: usize,
        /// The build tool's latest line.
        last: String,
    },
    /// The coverage pass: tests run so far, of how many; then, once they've all run, the check
    /// for tests that depend on their order, with the test binaries it's run so far, of how many.
    Coverage {
        /// The tests run so far.
        done: usize,
        /// The tests the pass runs.
        total: usize,
        /// The order check, once it's started: the test binaries it's run so far, of how many.
        order: Option<(usize, usize)>,
    },
    /// The mutants, counted in [`Counts`].
    Mutants,
    /// After the mutants: `doing`, `done` of `total`, or both 0 when it isn't counted.
    Checking {
        /// What's under way.
        doing: &'static str,
        /// How many of `total` are done.
        done: usize,
        /// How many there are in all: 0 when it isn't counted.
        total: usize,
    },
    /// Between phases, or after the last: nothing live.
    Idle,
}

/// The mutants' results so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The mutants with a result.
    pub done: usize,
    /// The mutants in all.
    pub total: usize,
    /// How many a test caught.
    pub caught: usize,
    /// How many were missed: every test that covers them passed.
    pub missed: usize,
    /// How many no test covers.
    pub not_covered: usize,
    /// How many timed out.
    pub timed_out: usize,
    /// Skipped, or a runtime error: in no fate, and not scored.
    pub unscored: usize,
}

/// What a worker is running: a test in the coverage pass, a mutant after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    /// `src/lib.rs:26 discount() >= becomes >`, or a test's name.
    pub doing: String,
    /// How long it's been running.
    pub elapsed: Duration,
    /// Whether it's run past what's slow for it.
    pub slow: bool,
}

/// Everything a frame shows.
#[derive(Clone, Debug)]
pub struct View<'a> {
    /// What the run is doing now.
    pub phase: &'a Phase,
    /// The mutants' results so far.
    pub counts: &'a Counts,
    /// The phase's own clock.
    pub elapsed: Duration,
    /// How far the mutants are by what each was expected to take, from 0 to 1.
    pub weighted: Option<f64>,
    /// What's left, once there's enough to tell.
    pub left: Option<Duration>,
    /// Each worker's test or mutant, `None` when it's idle.
    pub workers: &'a [Option<Worker>],
    /// Whether `t` shows what's running here.
    pub keys: bool,
    /// The build tool, in words.
    pub builder: &'a Builder,
}

/// What the progress says of an edition's build tool: the edition's own, or a project's, which may
/// name it, as an Xcode project's scheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Builder {
    /// What a run reads first: `the Cargo package`.
    pub project: Cow<'static, str>,
    /// The build tool's command, before its step: `cargo`.
    pub command: Cow<'static, str>,
    /// What a step of the build finishes, one at a time: `crate`.
    pub unit: Cow<'static, str>,
    /// The build's steps, in the order a build of every mutant takes them, one or more: Cargo's
    /// `check` and `build`, a build tool with one step's `build`.
    pub steps: &'static [&'static str],
}

use tastic_output::glyphs::SPINNER;
use tastic_output::paint::{AMBER, BOLD, DIM, GREEN, RED};

/// `text` in the color `code` names when `style` has color; else `text` as it is.
pub fn paint(style: Style, code: &str, text: &str) -> String {
    tastic_output::paint::paint(style.color, code, text)
}

/// A phase's word, in a column of its own: `building  `.
pub fn word(word: &str) -> String {
    format!("{word:<10}")
}

/// A phase's clock: `38s`, `3m12s`, `1h02m`.
pub fn clock(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m{:02}s", seconds / 60, seconds % 60)
    } else {
        format!("{}h{:02}m", seconds / 3600, (seconds / 60) % 60)
    }
}

/// A worker's timer: `[00:03:51]`.
fn timer(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!(
        "[{:02}:{:02}:{:02}]",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

/// What's left, steadily: whole minutes above ten, ten seconds above one, five below.
pub fn left(remaining: Duration) -> String {
    let seconds = remaining.as_secs_f64();
    if seconds >= 600.0 {
        format!("~{}m left", (seconds / 60.0).round())
    } else if seconds >= 60.0 {
        let tens = ((seconds / 10.0).round() * 10.0) as u64;
        format!("~{}m{:02}s left", tens / 60, tens % 60)
    } else {
        format!("~{}s left", (((seconds / 5.0).round() * 5.0) as u64).max(5))
    }
}

/// The fates in words, `✓ 2610 caught · ✗ 41 missed · ○ 214 not covered · ⏱ 6 timed out`, or
/// shorter where there's less room: `✓ 2610 caught · ✗ 41 missed · ○ 214 · ⏱ 6`, then
/// `✓2610 ✗41 ○214 ⏱6`.
pub fn fates(counts: &Counts, style: Style, tier: usize) -> String {
    let (caught, missed) = (counts.caught, counts.missed);
    let (uncovered, timed_out) = (counts.not_covered, counts.timed_out);
    match tier {
        0 => format!(
            "{} · {} · ○ {uncovered} not covered · {}",
            paint(style, GREEN, &format!("✓ {caught} caught")),
            paint(style, RED, &format!("✗ {missed} missed")),
            paint(style, AMBER, &format!("⏱ {timed_out} timed out"))
        ),
        1 => format!(
            "{} · {} · ○ {uncovered} · {}",
            paint(style, GREEN, &format!("✓ {caught} caught")),
            paint(style, RED, &format!("✗ {missed} missed")),
            paint(style, AMBER, &format!("⏱ {timed_out}"))
        ),
        _ => format!(
            "{} {} ○{uncovered} {}",
            paint(style, GREEN, &format!("✓{caught}")),
            paint(style, RED, &format!("✗{missed}")),
            paint(style, AMBER, &format!("⏱{timed_out}"))
        ),
    }
}

/// A bar `columns` wide, filled to `fraction`.
fn bar(fraction: f64, columns: usize, style: Style) -> String {
    tastic_output::progress::bar(fraction, columns, style.color)
}

/// The phase's first line: the spinner and the phase's word, then for coverage and mutants a bar,
/// then what it's done, then its clock and what's left. The bar shrinks first as the terminal
/// narrows, then the fates lose their words.
fn status(view: &View, columns: usize, frame: usize, style: Style) -> Option<String> {
    let spinner = SPINNER[frame % SPINNER.len()].to_string();
    // The word bold and its padding not, as the Java edition writes it.
    let lead = |name: &str| {
        let padding = " ".repeat(10usize.saturating_sub(name.len()));
        format!(
            "{} {}{padding}",
            paint(style, GREEN, &spinner),
            paint(style, BOLD, name)
        )
    };
    let clock = clock(view.elapsed);
    let line = match view.phase {
        Phase::Reading => format!("{}{} · {clock}", lead("reading"), view.builder.project),
        Phase::Building {
            step, round, units, ..
        } => format!(
            "{}{} {step}, round {round} · {} · {clock}",
            lead("building"),
            view.builder.command,
            count(*units, &view.builder.unit)
        ),
        Phase::Coverage { total: 0, .. } => {
            format!("{}listing the tests · {clock}", lead("coverage"))
        }
        Phase::Coverage {
            total,
            order: Some((done, binaries)),
            ..
        } => format!(
            "{}{} · {ORDER}, {done}/{binaries} · {clock}",
            lead("coverage"),
            count(*total, "test")
        ),
        Phase::Coverage { done, total, .. } => {
            let said = format!("  {done}/{total} tests · {clock}");
            let room = columns.saturating_sub(12 + said.chars().count());
            let fraction = *done as f64 / *total as f64;
            format!(
                "{}{}{said}",
                lead("coverage"),
                bar(fraction, room.min(40), style)
            )
        }
        Phase::Mutants => mutants(view, &lead("mutants"), columns, style),
        Phase::Checking { doing, done, total } => format!(
            "{}{} missed · {doing}{} · {clock}",
            lead("checking"),
            view.counts.missed,
            counted(*done, *total)
        ),
        Phase::Idle => return None,
    };
    Some(fit(&line, columns))
}

fn mutants(view: &View, lead: &str, columns: usize, style: Style) -> String {
    let counts = view.counts;
    let percent = view.weighted.map_or(String::new(), |weighted| {
        format!("{}% · ", (weighted * 100.0).floor())
    });
    let head = format!("  {percent}{}/{} · ", counts.done, counts.total);
    let tail = format!(
        " · {}{}",
        clock(view.elapsed),
        view.left
            .map_or(String::new(), |remaining| format!(" · {}", left(remaining)))
    );
    for tier in 0..3 {
        let said = fates(counts, style, tier);
        let room = columns.saturating_sub(12 + width(&head) + width(&said) + width(&tail));
        if room >= if tier == 2 { 6 } else { 12 } {
            let fraction = view
                .weighted
                .unwrap_or(counts.done as f64 / counts.total.max(1) as f64);
            return format!(
                "{lead}{}{head}{said}{tail}",
                bar(fraction, room.min(40), style)
            );
        }
    }
    format!(
        "{lead}{}{}{tail}",
        head.trim_start(),
        fates(counts, style, 2)
    )
}

/// The live block on a terminal: the phase's line, then the build tool's latest line while it
/// builds, or a
/// line for each worker with its own timer, SLOW past what its mutant should take, up to eight
/// (four below 100 columns), and how many more.
pub fn live(view: &View, columns: usize, frame: usize, style: Style) -> Vec<String> {
    let Some(status) = status(view, columns, frame, style) else {
        return Vec::new();
    };
    let mut lines = vec![status];
    if let Phase::Building { last, .. } = view.phase {
        if !last.is_empty() {
            lines.push(fit(&paint(style, DIM, &format!("   └ {last}")), columns));
        }
        return lines;
    }
    let running = matches!(
        view.phase,
        Phase::Coverage { order: None, .. } | Phase::Mutants
    );
    if !running || view.workers.is_empty() {
        return lines;
    }
    let shown = if columns >= 100 { 8 } else { 4 };
    for (number, worker) in view.workers.iter().enumerate().take(shown) {
        let line = match worker {
            None => paint(style, DIM, &format!("{:>4} idle", number + 1)),
            Some(worker) => format!(
                "{:>4} {} {} {}",
                number + 1,
                paint(style, DIM, &timer(worker.elapsed)),
                if worker.slow {
                    paint(style, "1;33", "SLOW ")
                } else {
                    "     ".to_string()
                },
                worker.doing
            ),
        };
        lines.push(fit(&line, columns));
    }
    let more = view
        .workers
        .iter()
        .skip(shown)
        .filter(|w| w.is_some())
        .count();
    let mut footer = Vec::new();
    if more > 0 {
        footer.push(format!("… and {more} more running"));
    }
    if view.keys {
        footer.push("t for what’s running".to_string());
    }
    if !footer.is_empty() {
        lines.push(fit(
            &paint(style, DIM, &format!("     {}", footer.join(" · "))),
            columns,
        ));
    }
    lines
}

/// A heartbeat: the phase's fields as a plain line, for a log.
pub fn heartbeat_line(view: &View) -> Option<String> {
    let clock = clock(view.elapsed);
    let plain = Style::default();
    Some(match view.phase {
        Phase::Reading => format!("{}{} · {clock}", word("reading"), view.builder.project),
        Phase::Building {
            step, round, units, ..
        } => format!(
            "{}{} {step}, round {round} · {} · {clock}",
            word("building"),
            view.builder.command,
            count(*units, &view.builder.unit)
        ),
        Phase::Coverage { total: 0, .. } => {
            format!("{}listing the tests · {clock}", word("coverage"))
        }
        Phase::Coverage {
            total,
            order: Some((done, binaries)),
            ..
        } => format!(
            "{}[{total}/{total} tests] · {ORDER}, {done}/{binaries} · {clock}",
            word("coverage")
        ),
        Phase::Coverage { done, total, .. } => {
            format!("{}[{done}/{total} tests] · {clock}", word("coverage"))
        }
        Phase::Mutants => {
            let counts = view.counts;
            let percent = view.weighted.map_or(String::new(), |weighted| {
                format!(" {}%", (weighted * 100.0).floor())
            });
            let remaining = view
                .left
                .map_or(String::new(), |remaining| format!(" · {}", left(remaining)));
            format!(
                "{}[{}/{}]{percent} · {} · {clock}{remaining}",
                word("mutants"),
                counts.done,
                counts.total,
                fates(counts, plain, 0)
            )
        }
        Phase::Checking { doing, done, total } => format!(
            "{}{} missed · {doing}{} · {clock}",
            word("checking"),
            view.counts.missed,
            counted(*done, *total)
        ),
        Phase::Idle => return None,
    })
}

/// A running mutant for the dump: its id, where it is, its timer against what it should take, and
/// the tests that cover it.
pub struct Held<'a> {
    /// The mutant's id.
    pub id: &'a str,
    /// Where it is and what it changes, as the live block shows it.
    pub doing: &'a str,
    /// How long it's been running.
    pub elapsed: Duration,
    /// What it's expected to take.
    pub expected: Duration,
    /// Whether it's run past what's slow for it.
    pub slow: bool,
    /// The tests that cover it.
    pub tests: usize,
}

/// What's running, for `t`, Ctrl-T or SIGUSR1: a heading, then each worker's work.
pub fn dump(view: &View, held: &[Option<Held>], style: Style) -> Vec<String> {
    let heading = |text: String| format!("{}{text}", paint(style, "1;34", &word("running")));
    let at = clock(view.elapsed);
    match view.phase {
        Phase::Reading => vec![heading(format!("reading {} at {at}", view.builder.project))],
        Phase::Building {
            step,
            round,
            units,
            last,
        } => vec![
            heading(format!(
                "{} {step}, round {round} at {at} · {} done",
                view.builder.command,
                count(*units, &view.builder.unit)
            )),
            paint(style, DIM, &format!("          last: \"{last}\"")),
        ],
        Phase::Coverage {
            order: Some((done, binaries)),
            ..
        } => vec![heading(format!("{ORDER} at {at}, {done}/{binaries}"))],
        Phase::Coverage { done, total, .. } => {
            let mut lines = vec![heading(format!(
                "{} at {at} · {done} of {total} done",
                count(view.workers.iter().flatten().count(), "test")
            ))];
            for (number, worker) in view.workers.iter().enumerate() {
                if let Some(worker) = worker {
                    lines.push(format!(
                        "{:>4} {}  {}{}",
                        number + 1,
                        worker.doing,
                        paint(style, DIM, &timer(worker.elapsed)),
                        if worker.slow {
                            paint(style, "1;33", " SLOW")
                        } else {
                            String::new()
                        }
                    ));
                }
            }
            lines
        }
        Phase::Mutants => {
            let mut lines = vec![heading(format!(
                "{} at {at}",
                count(held.iter().flatten().count(), "worker")
            ))];
            for (number, held) in held.iter().enumerate() {
                let Some(held) = held else {
                    lines.push(paint(style, DIM, &format!("{:>4} idle", number + 1)));
                    continue;
                };
                lines.push(format!(
                    "{:>4} {}  {}  {}{} {}",
                    number + 1,
                    paint(style, "36", held.id),
                    held.doing,
                    paint(style, DIM, &timer(held.elapsed)),
                    if held.slow {
                        paint(style, "1;33", " SLOW")
                    } else {
                        String::new()
                    },
                    paint(style, DIM, &format!("(expected {})", clock(held.expected)))
                ));
                lines.push(paint(
                    style,
                    DIM,
                    &format!("               covered by {}", count(held.tests, "test")),
                ));
            }
            lines
        }
        Phase::Checking { doing, done, total } => {
            vec![heading(format!(
                "{doing} at {at}{}",
                counted(*done, *total)
            ))]
        }
        Phase::Idle => Vec::new(),
    }
}

/// `, 18/52`: how far a counted step after the mutants is; nothing for one that isn't counted.
fn counted(done: usize, total: usize) -> String {
    if total == 0 {
        String::new()
    } else {
        format!(", {done}/{total}")
    }
}

/// `built     5525 mutants in 9m41s · 2 rounds (check and build), none withdrawn`.
pub fn built_line(
    builder: &Builder,
    mutants: usize,
    took: Duration,
    rounds: &[&str],
    withdrawn: usize,
) -> String {
    // Rounds that took the build's steps in their order are named by them; any others, as when a
    // round withdrew mutants and built again, are counted.
    let named = !rounds.is_empty() && builder.steps.starts_with(rounds);
    let rounds = if named {
        let steps: Vec<String> = rounds.iter().map(|step| step.to_string()).collect();
        format!(
            "{} ({})",
            count(rounds.len(), "round"),
            crate::at::listed(&steps, "and")
        )
    } else {
        count(rounds.len(), "round")
    };
    let withdrawn = match withdrawn {
        0 => "none withdrawn".to_string(),
        n => format!("{n} withdrawn"),
    };
    format!(
        "{}{} in {} · {rounds}, {withdrawn}",
        word("built"),
        count(mutants, "mutant"),
        crate::amounts::duration(took)
    )
}

/// `ran       5525 mutants in 34m12s · ✓ 5250 caught · …`.
pub fn ran_line(counts: &Counts, took: Duration, style: Style) -> String {
    format!(
        "{}{} in {} · {}",
        word("ran"),
        count(counts.done, "mutant"),
        crate::amounts::duration(took),
        fates(counts, style, 0)
    )
}

/// `checked   52 missed mutants in 51.0s · a test to write for 41`.
pub fn checked_line(missed: usize, took: Duration, found: usize) -> String {
    let found = if found == 0 {
        "no test found to suggest".to_string()
    } else {
        format!("a test to write for {found}")
    };
    format!(
        "{}{} in {} · {found}",
        word("checked"),
        count(missed, "missed mutant"),
        crate::amounts::duration(took)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A build tool of one step, or of three, is named by its steps, as one of two is.
    #[test]
    fn a_build_of_any_number_of_steps_names_them() {
        let builder = |steps: &'static [&'static str]| Builder {
            project: Cow::Borrowed("the package"),
            command: Cow::Borrowed("swift"),
            unit: Cow::Borrowed("module"),
            steps,
        };
        let line = |steps: &'static [&'static str], rounds: &[&str]| {
            built_line(&builder(steps), 2, Duration::from_secs(3), rounds, 0)
        };
        assert_eq!(
            line(&["build"], &["build"]),
            "built     2 mutants in 3.0s · 1 round (build), none withdrawn"
        );
        assert_eq!(
            line(&["build"], &["build", "build"]),
            "built     2 mutants in 3.0s · 2 rounds, none withdrawn"
        );
        assert_eq!(
            line(
                &["resolve", "check", "build"],
                &["resolve", "check", "build"]
            ),
            "built     2 mutants in 3.0s · 3 rounds (resolve, check and build), none withdrawn"
        );
        assert_eq!(
            line(&["check", "build"], &["build"]),
            "built     2 mutants in 3.0s · 1 round, none withdrawn"
        );
    }

    /// A project's own build tool, an Xcode project's with its scheme, is the one the lines name,
    /// in place of the edition's.
    #[test]
    fn a_projects_build_tool_is_named_in_its_own_words() {
        let xcode = Builder {
            project: Cow::Owned("the Xcode project (scheme Shop)".to_owned()),
            command: Cow::Borrowed("xcodebuild"),
            unit: Cow::Borrowed("target"),
            steps: &["build-for-testing"],
        };
        let counts = Counts::default();
        let view = |phase| View {
            phase,
            counts: &counts,
            elapsed: Duration::from_secs(3),
            weighted: None,
            left: None,
            workers: &[],
            keys: false,
            builder: &xcode,
        };
        let reading = heartbeat_line(&view(&Phase::Reading)).unwrap_or_default();
        assert!(
            reading.contains("the Xcode project (scheme Shop)"),
            "{reading}"
        );
        let building = Phase::Building {
            step: "build-for-testing".to_owned(),
            round: 1,
            units: 2,
            last: String::new(),
        };
        let line = heartbeat_line(&view(&building)).unwrap_or_default();
        assert!(
            line.contains("xcodebuild build-for-testing, round 1 · 2 targets"),
            "{line}"
        );
    }
}
