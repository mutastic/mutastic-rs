//! What a run says while it runs, as `mutastic-core`'s [`progress`](mutastic_core::progress)
//! shows it for every edition, with the Rust edition's words for Cargo's build and rustc, the
//! `run-started` fields of a Rust run, and the terminal, read by `mutastic::terminal`.

use serde_json::{Map, Value};
use std::borrow::Cow;

use crate::rust_edition::Rust;
use crate::sites::UnsafeMode;
use crate::terminal;

pub use mutastic_core::progress::{
    heartbeat, in_ci, resolve, seconds, stopped_from_outside, under_agent, Builder, Counts, Phase,
    Progressing, Shown, Terminal, View, Worker,
};

/// The run's progress on stderr, in the Rust edition's words.
pub type Progress = mutastic_core::progress::Progress<Rust>;

/// What `run-started` says besides the build's profile, for the live events: how unsafe code is
/// treated, the share, for `--shard`, and the lines asked for, for `--at`.
pub type Events = mutastic_core::progress::Events<UnsafeMode>;

impl Progressing for Rust {
    const BUILDER: Builder = Builder {
        project: Cow::Borrowed("the Cargo package"),
        command: Cow::Borrowed("cargo"),
        unit: Cow::Borrowed("crate"),
        steps: &["check", "build"],
    };
    const COMPILER: &'static str = "rustc";
    type Started = UnsafeMode;
    type Terminal = Tty;

    fn started(settings: &Value, unsafe_mode: &UnsafeMode) -> Map<String, Value> {
        crate::report::started(settings, *unsafe_mode)
    }
}

/// The terminal, as `mutastic::terminal` reads it.
pub struct Tty;

impl Terminal for Tty {
    type Guard = terminal::Guard;
    type Keys = terminal::Keys;
    const TAB_CLEARED: &'static str = terminal::TAB_CLEARED;

    fn guard() -> terminal::Guard {
        terminal::Guard::take()
    }

    fn keys() -> terminal::Keys {
        terminal::Keys::listen()
    }

    fn listening(keys: &terminal::Keys) -> bool {
        keys.listening()
    }

    fn tab_progress(var: impl Fn(&str) -> Option<String>) -> bool {
        terminal::tab_progress(var)
    }

    fn tab_shown(shown: bool) {
        terminal::tab_shown(shown);
    }

    fn listen_for_signals() {
        terminal::listen_for_signals();
    }

    fn stopping() -> bool {
        terminal::stopping()
    }

    fn asked() -> bool {
        terminal::asked()
    }

    fn width() -> Option<usize> {
        terminal::width()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_shows_progress_only_where_the_terminal_says_it_draws_it() {
        let with = |vars: &[(&str, &str)]| {
            terminal::tab_progress(|name| {
                vars.iter()
                    .find(|(var, _)| *var == name)
                    .map(|(_, value)| value.to_string())
            })
        };
        assert!(with(&[("WT_SESSION", "f00")]));
        assert!(with(&[("TERM_PROGRAM", "ghostty")]));
        assert!(with(&[("TERM_PROGRAM", "WezTerm")]));
        assert!(with(&[("TERM", "xterm-ghostty")]));
        assert!(with(&[("ConEmuANSI", "ON")]));
        // iTerm2 takes `ESC ] 9` for a notification: nothing unless asked.
        assert!(!with(&[("TERM_PROGRAM", "iTerm.app")]));
        assert!(with(&[
            ("TERM_PROGRAM", "iTerm.app"),
            ("MUTASTIC_TERM_PROGRESS", "true")
        ]));
        assert!(!with(&[
            ("WT_SESSION", "f00"),
            ("MUTASTIC_TERM_PROGRESS", "false")
        ]));
        assert!(with(&[("CARGO_TERM_PROGRESS_TERM_INTEGRATION", "true")]));
        assert!(!with(&[]));
    }
}

#[cfg(test)]
mod frames {
    use std::time::Duration;

    use mutastic_core::progress::frames::*;
    use mutastic_core::progress::Progressing as _;
    use tastic_output::paint::GREEN;

    use crate::report::Style;
    use crate::rust_edition::Rust;

    /// Once the coverage pass's tests have all run, the check for tests that depend on their order
    /// says so, and how many test binaries it's run, in the live line, a heartbeat and what's
    /// running; the coverage pass's last workers aren't shown as if still at work.
    #[test]
    fn the_order_check_says_what_it_runs() {
        let (counts, workers) = (counts(), working());
        let phase = Phase::Coverage {
            done: 302,
            total: 302,
            order: Some((1, 3)),
        };
        let view = view(&phase, &counts, &workers, 95);
        let style = Style::default();
        assert_eq!(
            live(&view, 160, 0, style),
            ["⠋ coverage  302 tests · running each test binary's tests in order, 1/3 · 1m35s"]
        );
        assert_eq!(
            heartbeat_line(&view).unwrap(),
            "coverage  [302/302 tests] · running each test binary's tests in order, 1/3 · 1m35s"
        );
        assert_eq!(
            dump(&view, &[], style),
            ["running   running each test binary's tests in order at 1m35s, 1/3"]
        );
    }

    fn counts() -> Counts {
        Counts {
            done: 2871,
            total: 5525,
            caught: 2610,
            missed: 41,
            not_covered: 214,
            timed_out: 6,
            unscored: 0,
        }
    }

    fn building() -> Phase {
        Phase::Building {
            step: "check".into(),
            round: 1,
            units: 212,
            last: "Checking ra_ap_syntax v0.0.301".into(),
        }
    }

    fn working() -> Vec<Option<Worker>> {
        let mut workers = vec![None; 8];
        workers[0] = Some(Worker {
            doing: "src/engine.rs:540 finished() && becomes ||".into(),
            elapsed: Duration::from_secs(4),
            slow: false,
        });
        workers[6] = Some(Worker {
            doing: "src/testrun.rs:114 spawn() call removed".into(),
            elapsed: Duration::from_secs(151),
            slow: true,
        });
        workers[7] = Some(Worker {
            doing: "src/cli.rs:753 line() + becomes -".into(),
            elapsed: Duration::from_secs(1),
            slow: false,
        });
        workers
    }

    fn view<'a>(
        phase: &'a Phase,
        counts: &'a Counts,
        workers: &'a [Option<Worker>],
        seconds: u64,
    ) -> View<'a> {
        static BUILDER: Builder = Rust::BUILDER;
        View {
            phase,
            counts,
            elapsed: Duration::from_secs(seconds),
            weighted: Some(0.52),
            left: Some(Duration::from_secs(1260)),
            workers,
            keys: true,
            builder: &BUILDER,
        }
    }

    #[test]
    fn each_phase_has_a_live_line_with_its_clock() {
        let plain = Style::default();
        let (counts, none) = (counts(), Vec::new());
        let at =
            |phase: &Phase, seconds| live(&view(phase, &counts, &none, seconds), 120, 5, plain);
        assert_eq!(
            at(&Phase::Reading, 1),
            ["⠴ reading   the Cargo package · 1s"]
        );
        assert_eq!(
            at(&building(), 192),
            [
                "⠴ building  cargo check, round 1 · 212 crates · 3m12s",
                "   └ Checking ra_ap_syntax v0.0.301"
            ]
        );
        assert_eq!(
            at(
                &Phase::Checking {
                    doing: mutastic_core::guard::AGAIN,
                    done: 18,
                    total: 52
                },
                38
            ),
            [
                "⠴ checking  41 missed · running again what each test that fails on its own \
                 reached, 18/52 · 38s"
            ]
        );
        assert_eq!(
            at(
                &Phase::Checking {
                    doing: mutastic_core::guard::CATCHERS,
                    done: 0,
                    total: 0
                },
                38
            ),
            ["⠴ checking  41 missed · running each catching test on the unmutated code · 38s"]
        );
        assert!(at(&Phase::Idle, 3).is_empty());
    }

    #[test]
    fn the_mutants_line_has_a_bar_the_weighted_percent_and_whats_left() {
        let (counts, workers) = (counts(), working());
        let lines = live(
            &view(&Phase::Mutants, &counts, &workers, 1450),
            160,
            9,
            Style::default(),
        );
        assert_eq!(
            lines,
            [
                "⠏ mutants   ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━  52% · 2871/5525 · ✓ 2610 caught · ✗ 41 missed · ○ 214 not covered · ⏱ 6 timed out · 24m10s · ~21m left"
                    .replace("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━", &format!("{}{}", "━".repeat(21), "─".repeat(19))),
                "   1 [00:00:04]       src/engine.rs:540 finished() && becomes ||".into(),
                "   2 idle".into(),
                "   3 idle".into(),
                "   4 idle".into(),
                "   5 idle".into(),
                "   6 idle".into(),
                "   7 [00:02:31] SLOW  src/testrun.rs:114 spawn() call removed".into(),
                "   8 [00:00:01]       src/cli.rs:753 line() + becomes -".into(),
                "     t for what’s running".into(),
            ]
        );
    }

    #[test]
    fn a_narrow_terminal_shrinks_the_bar_then_the_words_then_shows_four_workers() {
        let (counts, workers) = (counts(), working());
        let at = |columns| {
            live(
                &view(&Phase::Mutants, &counts, &workers, 1450),
                columns,
                9,
                Style::default(),
            )
        };
        let wide = at(120);
        assert!(
            wide[0].contains("✓ 2610 caught · ✗ 41 missed · ○ 214 · ⏱ 6 · "),
            "{}",
            wide[0]
        );
        assert!(wide.iter().all(|line| width(line) <= 120));
        let narrow = at(80);
        assert!(narrow[0].contains("✓2610 ✗41 ○214 ⏱6"), "{}", narrow[0]);
        assert!(narrow.iter().all(|line| width(line) <= 80), "{narrow:#?}");
        assert_eq!(narrow.len(), 6, "{narrow:#?}");
        assert_eq!(
            narrow[5],
            "     … and 2 more running · t for what’s running"
        );
    }

    #[test]
    fn a_heartbeat_says_the_same_plainly() {
        let (counts, none) = (counts(), Vec::new());
        let beat =
            |phase: &Phase, seconds| heartbeat_line(&view(phase, &counts, &none, seconds)).unwrap();
        assert_eq!(
            beat(&building(), 30),
            "building  cargo check, round 1 · 212 crates · 30s"
        );
        assert_eq!(
            beat(
                &Phase::Coverage {
                    done: 18,
                    total: 181,
                    order: None,
                },
                60
            ),
            "coverage  [18/181 tests] · 1m00s"
        );
        assert_eq!(
            beat(&Phase::Mutants, 270),
            "mutants   [2871/5525] 52% · ✓ 2610 caught · ✗ 41 missed · ○ 214 not covered · ⏱ 6 timed out · 4m30s · ~21m left"
        );
        assert_eq!(
            beat(
                &Phase::Checking {
                    doing: mutastic_core::guard::AGAIN,
                    done: 18,
                    total: 52
                },
                30
            ),
            "checking  41 missed · running again what each test that fails on its own reached, \
             18/52 · 30s"
        );
        assert_eq!(heartbeat_line(&view(&Phase::Idle, &counts, &none, 1)), None);
    }

    #[test]
    fn whats_left_is_steady() {
        assert_eq!(left(Duration::from_secs(1260)), "~21m left");
        assert_eq!(left(Duration::from_secs(1289)), "~21m left");
        assert_eq!(left(Duration::from_secs(254)), "~4m10s left");
        assert_eq!(left(Duration::from_secs(41)), "~40s left");
        assert_eq!(left(Duration::from_secs(1)), "~5s left");
    }

    #[test]
    fn fitting_counts_what_shows_and_closes_the_colour() {
        let style = Style {
            color: true,
            ..Style::default()
        };
        let line = format!("{} and more", paint(style, GREEN, "✓ 10 caught"));
        assert_eq!(width(&line), 20);
        assert_eq!(fit(&line, 8), "\x1b[32m✓ 10 ca…\x1b[0m");
        assert_eq!(fit("short", 8), "short");
    }

    #[test]
    fn the_dump_says_what_each_worker_holds() {
        let (counts, workers) = (counts(), working());
        let held = [
            Some(Held {
                id: "m3c91e0a2",
                doing: "src/testrun.rs:114 spawn() call removed",
                elapsed: Duration::from_secs(164),
                expected: Duration::from_secs(40),
                slow: true,
                tests: 23,
            }),
            None,
        ];
        let lines = dump(
            &view(&Phase::Mutants, &counts, &workers, 1471),
            &held,
            Style::default(),
        );
        assert_eq!(
            lines,
            [
                "running   1 worker at 24m31s",
                "   1 m3c91e0a2  src/testrun.rs:114 spawn() call removed  [00:02:44] SLOW (expected 40s)",
                "               covered by 23 tests",
                "   2 idle",
            ]
        );
    }

    #[test]
    fn each_phase_ends_on_a_line_of_its_own() {
        assert_eq!(
            built_line(
                &Rust::BUILDER,
                5525,
                Duration::from_secs(581),
                &["check", "build"],
                0
            ),
            "built     5525 mutants in 9m41s · 2 rounds (check and build), none withdrawn"
        );
        assert_eq!(
            built_line(
                &Rust::BUILDER,
                1,
                Duration::from_millis(400),
                &["check", "check", "build"],
                12
            ),
            "built     1 mutant in 400ms · 3 rounds, 12 withdrawn"
        );
        let mut done = counts();
        done.done = 5525;
        assert_eq!(
            ran_line(&done, Duration::from_secs(2052), Style::default()),
            "ran       5525 mutants in 34m12s · ✓ 2610 caught · ✗ 41 missed · ○ 214 not covered · ⏱ 6 timed out"
        );
        assert_eq!(
            checked_line(52, Duration::from_secs(51), 41),
            "checked   52 missed mutants in 51.0s · a test to write for 41"
        );
    }
}
