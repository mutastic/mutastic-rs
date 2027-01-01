//! What `mutastic --help` and `mutastic <command> --help` print: the core's (`cli::help`), written
//! from the Rust edition's declarations in [`commands`].

use mutastic_core::cli::help as core;

use crate::commands::{self, Command};
use crate::rust_edition::Rust;

pub use mutastic_core::cli::help::{example_lines, wrapped, WIDTH};

/// A few commands to start from, for `mutastic --help`.
pub const EXAMPLES: &[&str] = commands::EXAMPLES;

/// `mutastic --help`: every command, examples, every option by its group, the environment and the
/// exit codes.
pub fn general() -> String {
    core::general::<Rust>(env!("CARGO_PKG_VERSION"))
}

/// `mutastic run --help`: its usage, what it does, how it exits, examples, its options, the exit
/// codes and its page in the docs.
pub fn of(command: &Command) -> String {
    core::of::<Rust>(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_help() -> Vec<String> {
        let mut every: Vec<String> = commands::COMMANDS.iter().map(of).collect();
        every.push(general());
        every.push(start_here());
        every
    }

    fn start_here() -> String {
        core::start_here::<Rust>(env!("CARGO_PKG_VERSION"))
    }

    /// With no arguments, what to run first and where the rest is (decision 77); `--help` starts
    /// with the same, before `Usage:`.
    #[test]
    fn where_to_start_comes_first() {
        let recipes = "\n\
            Start here:\n\
            \x20 mutastic run                      Every mutant in the project, and which ones no test catches\n\
            \x20 mutastic run --since=HEAD         While you change code: only what changed since the last commit\n\
            \x20 mutastic run --since=origin/main  On a branch or pull request: only the lines it changes\n\
            \x20 mutastic next                     The missed mutants one at a time, the one most worth a test\n\
            \x20                                   first\n\
            \x20 mutastic explain ID               Why no test catches a mutant, and a test that would\n\
            \x20 mutastic verify ID                Whether a test catches it now\n\
            \x20 mutastic baseline                 Today's misses, so run --fail-on-new fails only on new ones\n\
            \x20 mutastic init --agents            Notes for a coding agent's AGENTS.md; agents read --format=agent\n\
            \x20 mutastic doctor                   What to fix in the setup and the tests, and how\n";
        let tagline = format!(
            "mutastic {}: finds the changes your tests don't notice.\n",
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(
            start_here(),
            format!(
                "{tagline}{recipes}\nmutastic --help shows every command and option. Docs: \
                 https://docs.mutastic.io/rust/"
            )
        );
        assert!(general().starts_with(&format!("{tagline}{recipes}\nUsage:\n")));
    }

    #[test]
    fn no_line_of_help_is_wider_than_the_width() {
        for help in every_help() {
            for line in help.lines() {
                assert!(line.chars().count() <= WIDTH, "{line}");
                assert_eq!(line, line.trim_end(), "{line}");
            }
        }
    }

    #[test]
    fn a_command_help_lists_each_option_it_takes() {
        for command in commands::COMMANDS {
            let help = of(command);
            assert!(help.starts_with(&format!("Usage: {}\n\n", command.synopsis)));
            for option in commands::options_for(command.name) {
                assert!(
                    help.contains(&format!("\n  {}", option.synopsis())),
                    "{}: {}",
                    command.name,
                    option.name
                );
            }
        }
    }

    /// Each command's `Docs:` link is the page the docs site writes for it from the committed
    /// `docs/commands.json`: its `docs` root, `reference/`, and the command's `page`, as
    /// `rust/reference/<page>/`. The top help links the root.
    #[test]
    fn each_docs_link_is_a_page_the_docs_site_writes() {
        let model: serde_json::Value =
            serde_json::from_str(include_str!("../../../docs/commands.json")).unwrap_or_default();
        let root = model["docs"].as_str().unwrap_or_default();
        assert!(root.ends_with("/rust/"), "{root}");
        let pages: Vec<&str> = model["commands"]
            .as_array()
            .map(|commands| commands.iter().filter_map(|c| c["page"].as_str()).collect())
            .unwrap_or_default();
        assert_eq!(pages.len(), commands::COMMANDS.len());
        for (command, page) in commands::COMMANDS.iter().zip(pages) {
            let docs: Vec<String> = of(command)
                .lines()
                .filter_map(|line| line.strip_prefix("Docs: "))
                .map(str::to_string)
                .collect();
            assert_eq!(
                docs,
                [format!("{root}reference/{page}/")],
                "{}",
                command.name
            );
        }
        assert!(general().ends_with(&format!("Docs: {root}")));
    }

    #[test]
    fn a_long_example_breaks_outside_its_quotes() {
        let long = "mutastic ignore mb2f8ae57 --propose --as=unreachable --reason=\"Differs only \
                    when total is 100. That can't happen because prices end in 9.\"";
        let lines = example_lines(long);
        assert_eq!(
            lines,
            [
                "  mutastic ignore mb2f8ae57 --propose --as=unreachable \\",
                "      --reason=\"Differs only when total is 100. That can't happen because prices \
                 end in 9.\""
            ]
        );
        let joined: Vec<&str> = lines
            .iter()
            .map(|line| line.trim().trim_end_matches(" \\"))
            .collect();
        assert_eq!(joined.join(" "), long);
    }

    #[test]
    fn text_breaks_between_words() {
        assert_eq!(wrapped("one two three", 7), ["one two", "three"]);
        assert_eq!(wrapped("", 7), [""]);
    }
}
