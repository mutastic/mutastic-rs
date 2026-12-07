//! What a tool's `--help` and `<command> --help` print, written from its declarations
//! ([`Declaring`]), in the family's layout, which mutastic's contract holds every edition to
//! (decision 10): a `Usage:` line, what the command does, an `Exits` paragraph,
//! examples, the options, the exit codes and a `Docs:` link, every line wrapped to [`WIDTH`]. Help
//! can't offer an option the parser doesn't take, nor leave one out.

use tastic_output::layout;
pub use tastic_output::layout::wrapped;

use crate::commands::{self, CliOption, Command, Declaring, Entry};

/// The widest a line of help is, as mutastic's Java edition has it.
pub const WIDTH: usize = 100;

/// Where an option's description starts.
const COLUMN: usize = 26;

/// The tool's `--help`, at `version`: every command, examples, every option by its group, the
/// environment and the exit codes.
pub fn general<D: Declaring>(version: &str) -> String {
    let mut out = vec![tagline::<D>(version)];
    out.extend(start_here_section::<D>());
    out.extend([String::new(), "Usage:".to_string()]);
    let usage: Vec<Entry> = D::COMMANDS
        .iter()
        .map(|command| Entry {
            name: command.synopsis,
            meaning: command.summary,
            detail: "",
        })
        .collect();
    out.extend(entries(&usage));
    out.push(String::new());
    out.push("Examples:".to_string());
    out.extend(
        D::EXAMPLES
            .iter()
            .flat_map(|example| example_lines(example)),
    );
    for group in groups::<D>() {
        out.push(String::new());
        out.push(format!("{group}:"));
        for option in D::OPTIONS.iter().filter(|o| o.group == group) {
            out.extend(described(option));
        }
    }
    out.extend(section("Environment:", D::ENVIRONMENT));
    out.extend(section("Exit codes:", D::EXIT_CODES));
    out.push(String::new());
    out.extend(wrapped(
        &format!(
            "{} <command> --help says more about each. Docs: {}",
            D::TOOL,
            D::DOCS
        ),
        WIDTH,
    ));
    out.join("\n")
}

/// The tool with no arguments, at `version`: the tagline, what to run first and where the rest is,
/// not the whole reference, which buries the few commands a newcomer needs. The whole `--help`
/// when the tool names nothing to start with.
pub fn start_here<D: Declaring>(version: &str) -> String {
    if D::START_HERE.is_empty() {
        return general::<D>(version);
    }
    let mut out = vec![tagline::<D>(version)];
    out.extend(start_here_section::<D>());
    out.push(String::new());
    out.extend(wrapped(
        &format!(
            "{} --help shows every command and option. Docs: {}",
            D::TOOL,
            D::DOCS
        ),
        WIDTH,
    ));
    out.join("\n")
}

/// `mutastic 1.5.1: finds the changes your tests don't notice.`
fn tagline<D: Declaring>(version: &str) -> String {
    format!("{} {version}: {}", D::TOOL, D::TAGLINE)
}

/// `Start here:` and its recipes after a blank line, laid out as `Usage:`'s entries; nothing when
/// the tool names none.
fn start_here_section<D: Declaring>() -> Vec<String> {
    if D::START_HERE.is_empty() {
        return Vec::new();
    }
    section("Start here:", D::START_HERE)
}

/// `<tool> run --help`: its usage, what it does, how it exits, examples, its options, the exit
/// codes and its page in the docs.
pub fn of<D: Declaring>(command: &Command) -> String {
    let mut out = vec![format!("Usage: {}", command.synopsis), String::new()];
    out.extend(wrapped(
        &format!("{}. {}", command.summary, command.detail),
        WIDTH,
    ));
    out.push(String::new());
    out.extend(wrapped(&format!("Exits {}", command.exits), WIDTH));
    out.push(String::new());
    out.push("Examples:".to_string());
    out.extend(
        command
            .examples
            .iter()
            .flat_map(|example| example_lines(example)),
    );
    let options = commands::options_for::<D>(command.name);
    if !options.is_empty() {
        out.push(String::new());
        out.push("Options:".to_string());
        for option in options {
            out.extend(described(option));
        }
    }
    out.extend(section("Exit codes:", D::EXIT_CODES));
    out.push(String::new());
    out.push(format!("Docs: {}reference/{}/", D::DOCS, command.page));
    out.join("\n")
}

/// The options' groups, in the order the options are declared.
fn groups<D: Declaring>() -> Vec<&'static str> {
    let mut seen = Vec::new();
    for option in D::OPTIONS {
        if !seen.contains(&option.group) {
            seen.push(option.group);
        }
    }
    seen
}

/// `  --threshold=N   The score…`, wrapped under its description, with the values it takes and the
/// variables that stand in for it.
fn described(option: &CliOption) -> Vec<String> {
    let mut text = option.help.to_string();
    if !option.choices.is_empty() {
        text.push_str(&format!(" ({})", option.choices.join(", ")));
    }
    if !option.environment.is_empty() {
        text.push_str(&format!(". Also: {}", option.environment));
    }
    hanging(&format!("  {}", option.synopsis()), &text, COLUMN)
}

/// A heading and its entries, each name in a column as wide as the longest, and its meaning beside.
fn section(heading: &str, listed: &[Entry]) -> Vec<String> {
    let mut out = vec![String::new(), heading.to_string()];
    out.extend(entries(listed));
    out
}

fn entries(listed: &[Entry]) -> Vec<String> {
    let column = listed
        .iter()
        .map(|entry| entry.name.chars().count())
        .max()
        .unwrap_or(0)
        + 4;
    listed
        .iter()
        .flat_map(|entry| hanging(&format!("  {}", entry.name), entry.meaning, column))
        .collect()
}

/// `name`, then `text` from `column` on, as wide as help is.
fn hanging(name: &str, text: &str, column: usize) -> Vec<String> {
    layout::hanging(name, text, column, WIDTH)
}

/// An example as it's shown, set in by two spaces, broken as wide as help is.
pub fn example_lines(example: &str) -> Vec<String> {
    layout::example_lines(example, WIDTH)
}
