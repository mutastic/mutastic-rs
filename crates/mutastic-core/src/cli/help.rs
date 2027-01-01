//! What `mutastic --help` and `mutastic <command> --help` print, written from an edition's
//! declarations ([`Declaring`](crate::commands::Declaring)): the family's (`tastic_cli::help`), in
//! the Java edition's layout, which the editions' contract holds every edition to (decision 10).

pub use tastic_cli::help::*;

use tastic_cli::commands::Entry;

/// What to run first, each with what it's for (decision 77): the start-here screen `mutastic`
/// shows with no arguments, and the top of `--help`, as examples come first in a command line's
/// help. An edition's [`Declaring`](crate::commands::Declaring) names it as its `START_HERE`.
pub const START_HERE: &[Entry] = &[
    recipe(
        "mutastic run",
        "Every mutant in the project, and which ones no test catches",
    ),
    recipe(
        "mutastic run --since=HEAD",
        "While you change code: only what changed since the last commit",
    ),
    recipe(
        "mutastic run --since=origin/main",
        "On a branch or pull request: only the lines it changes",
    ),
    recipe(
        "mutastic next",
        "The missed mutants one at a time, the one most worth a test first",
    ),
    recipe(
        "mutastic explain ID",
        "Why no test catches a mutant, and a test that would",
    ),
    recipe("mutastic verify ID", "Whether a test catches it now"),
    recipe(
        "mutastic baseline",
        "Today's misses, so run --fail-on-new fails only on new ones",
    ),
    recipe(
        "mutastic init --agents",
        "Notes for a coding agent's AGENTS.md; agents read --format=agent",
    ),
    recipe(
        "mutastic doctor",
        "What to fix in the setup and the tests, and how",
    ),
];

const fn recipe(name: &'static str, meaning: &'static str) -> Entry {
    Entry {
        name,
        meaning,
        detail: "",
    }
}
