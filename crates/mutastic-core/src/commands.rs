//! The commands and options an edition takes, declared once, by the edition ([`Declaring`]). Its
//! parser accepts an option only as declared, and only on the commands it names; its `--help` is
//! written from them; and so is its `commands.json`, the docs site's reference pages, in the Java
//! edition's shape (`mutastic.commands/v1`), and its `commands.md`.

use serde_json::{json, Value};

use crate::failure::{Code, Failure};

/// The version of `commands.json`'s shape, the Java edition's, for the docs site to check.
pub const SCHEMA: &str = "mutastic.commands/v1";

/// An edition's commands, options, environment and exit codes, each declared once, with where its
/// docs are served and the ways to run it.
pub trait Declaring {
    /// Where its docs are served: `https://docs.mutastic.io/rust/`.
    const DOCS: &'static str;
    /// A mutant of its pricing fixture, for the examples.
    const EXAMPLE_ID: &'static str;
    const COMMANDS: &'static [Command];
    const OPTIONS: &'static [CliOption];
    const ENVIRONMENT: &'static [Entry];
    const EXIT_CODES: &'static [Entry];
    /// Each other way to run a command line, as `commands.json`'s examples name it, and what it
    /// puts before the line: the Rust edition's `cargo`, `cargo mutastic …`.
    const RUNNERS: &'static [(&'static str, &'static str)];
    /// The commands as typed after `mutastic`, `help` among them, in the order a close one is
    /// offered for a mistyped one: `run`, `gate`, never `gate open`.
    const WORDS: &'static [&'static str];
    /// A few commands to start from, for `mutastic --help`.
    const EXAMPLES: &'static [&'static str];
    /// What `commands.md` says under its heading: where it's written from, and the other ways to
    /// run the words it lists.
    const PAGE_HEAD: &'static str;
}

pub struct Command {
    /// As it's typed after `mutastic`: `run`, `gate open`.
    pub name: &'static str,
    /// Its page in the docs: `run`, `gate-open`.
    pub page: &'static str,
    /// The words it takes, as an error about them shows them.
    pub synopsis: &'static str,
    pub summary: &'static str,
    pub detail: &'static str,
    pub exits: &'static str,
    pub takes_mutant_id: bool,
    pub examples: &'static [&'static str],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// `--propose`: nothing after it.
    Flag,
    /// `--threshold=70`.
    Value,
    /// `--since`, or `--since=main`.
    OptionalValue,
    /// `--report=json --report=html`: given again, it adds.
    Repeated,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Flag => "flag",
            Kind::Value => "value",
            Kind::OptionalValue => "optional_value",
            Kind::Repeated => "repeated",
        }
    }
}

pub struct CliOption {
    /// Without its dashes: `threshold`.
    pub name: &'static str,
    /// What its value stands for, `N`; empty for a flag.
    pub value: &'static str,
    pub kind: Kind,
    /// The heading it's listed under, as the Java edition groups its options.
    pub group: &'static str,
    /// Every value it takes, when it takes only a few.
    pub choices: &'static [&'static str],
    pub help: &'static str,
    /// The commands that take it.
    pub commands: &'static [&'static str],
    /// The environment variables that stand in for it.
    pub environment: &'static str,
    /// What an example adds to a command for it, `--threshold=70`; or, starting `mutastic `, the
    /// whole example, for an option only one command takes.
    pub example: &'static str,
}

impl CliOption {
    /// `--threshold=N`, `--since[=REF]`, `--propose`.
    pub fn synopsis(&self) -> String {
        match self.kind {
            Kind::Flag => format!("--{}", self.name),
            Kind::OptionalValue => format!("--{}[={}]", self.name, self.value),
            Kind::Value | Kind::Repeated => format!("--{}={}", self.name, self.value),
        }
    }

    /// The option at work on `command`, as the command line writes it.
    pub fn example_for<D: Declaring>(&self, command: &Command) -> String {
        if self.example.starts_with("mutastic ") {
            return self.example.to_string();
        }
        // `ignore --prune` names no mutant: it takes away every ignore that has lapsed.
        let id = if command.takes_mutant_id && self.name != "prune" {
            format!(" {}", D::EXAMPLE_ID)
        } else {
            String::new()
        };
        format!("mutastic {}{id} {}", command.name, self.example)
    }
}

/// A variable of the environment mutastic reads, or a status it exits with.
pub struct Entry {
    pub name: &'static str,
    pub meaning: &'static str,
    pub detail: &'static str,
}

/// The command declared by that name: `run`, `gate open`.
pub fn command<D: Declaring>(name: &str) -> Option<&'static Command> {
    D::COMMANDS.iter().find(|command| command.name == name)
}

/// The option declared by that name, without its dashes.
pub fn option<D: Declaring>(name: &str) -> Option<&'static CliOption> {
    D::OPTIONS.iter().find(|option| option.name == name)
}

/// The options `command` takes, in the order they're declared.
pub fn options_for<D: Declaring>(command: &str) -> Vec<&'static CliOption> {
    D::OPTIONS
        .iter()
        .filter(|option| option.commands.contains(&command))
        .collect()
}

/// Whether `command` takes `--name`, given `value` (`None` without an `=`): an option mutastic
/// doesn't declare, one this command doesn't take, or a flag given a value is an error.
pub fn accepts<D: Declaring>(
    command: Option<&Command>,
    name: &str,
    value: Option<&str>,
) -> Result<(), Failure> {
    let Some(option) = option::<D>(name) else {
        return Err(Code::UnknownOption.with(format!("unknown option --{name}")));
    };
    if let Some(command) = command {
        if !option.commands.contains(&command.name) {
            return Err(Code::OptionNotTaken.with(format!(
                "{} doesn't take --{name}: {}",
                command.name, command.synopsis
            )));
        }
    }
    if option.kind == Kind::Flag && value.is_some() {
        return Err(Code::OptionValue.with(format!("--{name} takes no value")));
    }
    Ok(())
}

/// `commands.json`: the commands and options as the docs site's reference pages read them, in the
/// Java edition's shape. Each example is written for each way to run the edition: `mutastic`, and
/// its [`Declaring::RUNNERS`].
pub fn model<D: Declaring>() -> Value {
    json!({
        "schema": SCHEMA,
        "docs": D::DOCS,
        "commands": D::COMMANDS.iter().map(command_model::<D>).collect::<Vec<_>>(),
        "options": D::OPTIONS.iter().map(option_model::<D>).collect::<Vec<_>>(),
        "environment": D::ENVIRONMENT.iter().map(entry_model).collect::<Vec<_>>(),
        "exitCodes": D::EXIT_CODES.iter().map(entry_model).collect::<Vec<_>>(),
    })
}

/// A command line, as each runner writes it.
fn runners<D: Declaring>(command_line: &str) -> Value {
    let mut each = serde_json::Map::new();
    each.insert("commandLine".into(), command_line.into());
    for (runner, before) in D::RUNNERS {
        each.insert((*runner).into(), format!("{before}{command_line}").into());
    }
    Value::Object(each)
}

fn command_model<D: Declaring>(command: &Command) -> Value {
    let options: Vec<String> = options_for::<D>(command.name)
        .into_iter()
        .map(|option| format!("--{}", option.name))
        .collect();
    json!({
        "name": command.name,
        "page": command.page,
        "synopsis": command.synopsis,
        "summary": command.summary,
        "detail": command.detail,
        "exits": command.exits,
        "takesMutantId": command.takes_mutant_id,
        "examples": command.examples.iter().copied().map(runners::<D>).collect::<Vec<_>>(),
        "options": options,
    })
}

fn option_model<D: Declaring>(option: &CliOption) -> Value {
    let mut commands: Vec<&Command> = option
        .commands
        .iter()
        .filter_map(|name| command::<D>(name))
        .collect();
    commands.sort_by_key(|command| command.name);
    let examples: serde_json::Map<String, Value> = commands
        .iter()
        .map(|command| {
            (
                command.name.to_string(),
                runners::<D>(&option.example_for::<D>(command)),
            )
        })
        .collect();
    json!({
        "name": format!("--{}", option.name),
        "synopsis": option.synopsis(),
        "kind": option.kind.name(),
        "group": option.group,
        "value": option.value,
        "choices": option.choices,
        "help": option.help,
        "commands": commands.iter().map(|command| command.name).collect::<Vec<_>>(),
        "environment": option.environment,
        "examples": examples,
    })
}

fn entry_model(entry: &Entry) -> Value {
    json!({ "name": entry.name, "meaning": entry.meaning, "detail": entry.detail })
}

/// `commands.json` as it's kept in `docs/`: two-space indents and a final newline.
pub fn json<D: Declaring>() -> String {
    let mut text = serde_json::to_string_pretty(&model::<D>()).unwrap_or_default();
    text.push('\n');
    text
}

/// `docs/reference/commands.md`: the same declarations as `commands.json`, as a page GitHub shows,
/// so the repository's own docs can link to a command (`commands.md#run`), an option
/// (`commands.md#--threshold`), the environment and the exit codes. The docs site renders
/// `commands.json` instead, and maps those links to its own pages.
pub fn markdown<D: Declaring>() -> String {
    let mut page = format!("# Commands\n\n{}", D::PAGE_HEAD);
    for command in D::COMMANDS {
        page.push_str(&format!(
            "- [`mutastic {}`](#{}): {}\n",
            command.name, command.page, command.summary
        ));
    }
    page.push_str("- [Environment](#environment) and [exit codes](#exit-codes)\n");
    for command in D::COMMANDS {
        page.push_str(&command_markdown::<D>(command));
    }
    page.push_str("\n## Options\n");
    for option in D::OPTIONS {
        page.push_str(&option_markdown::<D>(option));
    }
    page.push_str("\n## Environment\n\n");
    page.push_str(&entries_markdown(D::ENVIRONMENT, true));
    page.push_str("\n## Exit codes\n\n");
    page.push_str(&entries_markdown(D::EXIT_CODES, false));
    page
}

/// A command's section, headed by its name so its anchor is its page on the docs site: `gate-open`.
fn command_markdown<D: Declaring>(command: &Command) -> String {
    let options: Vec<String> = options_for::<D>(command.name)
        .into_iter()
        .map(|option| format!("[`{}`](#--{})", option.synopsis(), option.name))
        .collect();
    let listed = if options.is_empty() {
        String::new()
    } else {
        format!("**Options:** {}.\n\n", options.join(", "))
    };
    format!(
        "\n## {}\n\n`{}`\n\n{}. {}\n\n```sh\n{}\n```\n\n{listed}**Exit status:** {}\n",
        command.name,
        command.synopsis,
        command.summary,
        command.detail,
        command.examples.join("\n"),
        command.exits
    )
}

fn option_markdown<D: Declaring>(option: &CliOption) -> String {
    let mut commands: Vec<&Command> = option
        .commands
        .iter()
        .filter_map(|name| command::<D>(name))
        .collect();
    commands.sort_by_key(|command| command.name);
    let taken: Vec<String> = commands
        .iter()
        .map(|command| format!("[`{}`](#{})", command.name, command.page))
        .collect();
    let choices = if option.choices.is_empty() {
        String::new()
    } else {
        let each: Vec<String> = option.choices.iter().map(|c| format!("`{c}`")).collect();
        format!(" One of {}.", each.join(", "))
    };
    let environment = if option.environment.is_empty() {
        String::new()
    } else {
        let each: Vec<String> = option
            .environment
            .split(", ")
            .map(|name| format!("`{name}`"))
            .collect();
        format!(" Also set by {}.", each.join(" or "))
    };
    let examples: Vec<String> = commands
        .iter()
        .map(|command| option.example_for::<D>(command))
        .collect();
    format!(
        "\n### `--{}`\n\n`{}`, for {}. {}.{choices}{environment}\n\n```sh\n{}\n```\n",
        option.name,
        option.synopsis(),
        taken.join(", "),
        option.help,
        examples.join("\n")
    )
}

fn entries_markdown(entries: &[Entry], code: bool) -> String {
    entries
        .iter()
        .map(|entry| {
            let name = if code {
                format!("`{}`", entry.name)
            } else {
                format!("**{}**", entry.name)
            };
            let detail = if entry.detail.is_empty() {
                String::new()
            } else {
                format!(" {}", entry.detail)
            };
            format!("- {name}: {}.{detail}\n", entry.meaning)
        })
        .collect()
}
