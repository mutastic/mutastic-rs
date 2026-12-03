//! A command line mutastic doesn't take, answered in the person's own words: the core's
//! (`cli::mistyped`), with the Rust edition's commands and options.

use mutastic_core::cli::mistyped as core;

use crate::commands::{self, CliOption, Command};
use crate::rust_edition::Rust;

pub use mutastic_core::cli::mistyped::{commands_usage, line, listed, not_one_of, shell};

/// The commands, as typed after `mutastic`.
pub const COMMANDS: &[&str] = commands::WORDS;

/// `args[0]` isn't a command: a close one, the command typed after an option, or the commands.
pub fn command(args: &[String]) -> String {
    core::command::<Rust>(args)
}

/// `args[at]` isn't a command, where one goes: first, or after `help`.
pub fn command_at(args: &[String], at: usize) -> String {
    core::command_at::<Rust>(args, at)
}

/// `--name`, at `args[at]`, is no option mutastic has: the close one this command takes, with the
/// line again using it, or how to list its options.
pub fn option(
    command: Option<&Command>,
    args: &[String],
    at: usize,
    name: &str,
    value: Option<&str>,
) -> String {
    core::option::<Rust>(command, args, at, name, value)
}

/// `--name`, at `args[at]`, needs a value and has none: the form it takes, and its choices.
pub fn value(option: &CliOption, args: &[String], at: usize) -> Option<String> {
    core::value::<Rust>(option, args, at)
}

/// `value`, given to `--name`, isn't one of its choices: they're listed, and a close one is offered,
/// with the line again using it.
pub fn choice(option: &CliOption, args: &[String], at: usize, value: &str) -> String {
    core::choice::<Rust>(option, args, at, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn a_close_command_is_offered_in_the_line_typed() {
        assert_eq!(
            command(&words("rnu fixtures/pricing --format=agent")),
            "mutastic has no command rnu. There's one called run.\n  \
             mutastic run fixtures/pricing --format=agent"
        );
        assert_eq!(
            command(&words("build")),
            "mutastic has no command build. To see its commands:\n  mutastic --help"
        );
        assert_eq!(
            command(&words("--format=agent run .")),
            "mutastic takes its command first, then the command's options.\n  \
             mutastic run --format=agent ."
        );
    }

    #[test]
    fn a_close_option_is_offered_with_the_value_typed() {
        let run = commands::command("run");
        assert_eq!(
            option(run, &words("run --formt=agent"), 1, "formt", Some("agent")),
            "run has no option --formt. There's one called --format.\n  mutastic run --format=agent"
        );
        assert_eq!(
            option(run, &words("run --formt agent"), 1, "formt", None),
            "run has no option --formt. There's one called --format.\n  mutastic run --format=agent"
        );
        assert_eq!(
            option(run, &words("run --verbose"), 1, "verbose", None),
            "run has no option --verbose. To see its options:\n  mutastic run --help"
        );
    }

    #[test]
    fn a_value_after_a_space_is_shown_after_an_equals() {
        let format = commands::option("format").unwrap();
        assert_eq!(
            value(format, &words("run --format"), 1).unwrap(),
            "--format needs a value, one of full, brief, concise, grouped, agent or jsonl.\n  \
             mutastic run --format=<format>"
        );
        let since = commands::option("since").unwrap();
        assert_eq!(
            value(since, &words("run --since main"), 1).unwrap(),
            "--since takes its value after an =, not a space: for the changes since main, write \
             --since=main.\n  mutastic run --since=main"
        );
        assert_eq!(value(since, &words("run --since ."), 1), None);
    }

    #[test]
    fn a_close_choice_is_offered() {
        let format = commands::option("format").unwrap();
        assert_eq!(
            choice(format, &words("run --format=agnet"), 1, "agnet"),
            "--format has no value agnet. There's one called agent.\n  mutastic run --format=agent"
        );
        assert_eq!(
            choice(format, &words("run --format=xyz"), 1, "xyz"),
            "--format takes full, brief, concise, grouped, agent or jsonl, not xyz"
        );
    }
}
