//! The commands and options a tool takes, declared once, by the tool or its edition
//! ([`Declaring`]). Its parser accepts an option only as declared, and only on the commands it
//! names; its `--help` is written from them; and so is its `commands.json`, the docs site's
//! reference pages, in the family's shape (`<tool>.commands/v1`), and its `commands.md`.

use serde_json::{json, Map, Value};

use crate::failure::{self, Failure};

/// A tool's commands, options, environment and exit codes, each declared once, with where its
/// docs are served and the ways to run it.
pub trait Declaring {
    /// The tool's name, as a command line starts with it: `mutastic`.
    const TOOL: &'static str;
    /// What the tool does, after its name and version on the first line of its help: `finds the
    /// changes your tests don't notice.`
    const TAGLINE: &'static str;
    /// The version of `commands.json`'s shape, for the docs site to check: `mutastic.commands/v1`.
    const SCHEMA: &'static str;
    /// Where its docs are served: `https://docs.mutastic.io/rust/`.
    const DOCS: &'static str;
    /// An id a command takes, for the examples: a mutant of mutastic's pricing fixture.
    const EXAMPLE_ID: &'static str;
    /// What `commands.json` calls a command's taking an id first: `takesMutantId`.
    const TAKES_ID_KEY: &'static str = "takesId";
    /// The options whose examples name no id, even on a command that takes one: mutastic's
    /// `--prune`, which takes away every ignore that has lapsed.
    const WITHOUT_ID: &'static [&'static str] = &[];
    /// Options whose own error says what an empty value needs, so the parser's doesn't.
    const SAY_WHAT_THEY_NEED: &'static [&'static str] = &[];
    /// Its commands, in the order its help lists them.
    const COMMANDS: &'static [Command];
    /// Its options, each naming the commands that take it.
    const OPTIONS: &'static [CliOption];
    /// The environment variables it reads.
    const ENVIRONMENT: &'static [Entry];
    /// The statuses it exits with.
    const EXIT_CODES: &'static [Entry];
    /// Each other way to run a command line, as `commands.json`'s examples name it, and what it
    /// puts before the line: the Rust edition's `cargo`, `cargo mutastic …`.
    const RUNNERS: &'static [(&'static str, &'static str)];
    /// The commands as typed after the tool's name, `help` among them, in the order a close one is
    /// offered for a mistyped one: `run`, `gate`, never `gate open`.
    const WORDS: &'static [&'static str];
    /// A few commands to start from, for the tool's `--help`.
    const EXAMPLES: &'static [&'static str];
    /// What to run first, each with what it's for: the start-here screen the tool shows with no
    /// arguments, and the top of its `--help`. None leaves both out, and no arguments shows the
    /// whole `--help`.
    const START_HERE: &'static [Entry] = &[];
    /// What `commands.md` says under its heading: where it's written from, and the other ways to
    /// run the words it lists.
    const PAGE_HEAD: &'static str;

    /// What `--name value` was meant as, for an option whose value is optional, as the error that
    /// asks for its `=` says it before the line to write: mutastic's `for the changes since main, `.
    fn value_meant(name: &str, value: &str) -> String {
        let _ = (name, value);
        String::new()
    }
}

/// A command a tool takes, as its help and its reference pages show it.
pub struct Command {
    /// As it's typed after the tool's name: `run`, `gate open`.
    pub name: &'static str,
    /// Its page in the docs: `run`, `gate-open`.
    pub page: &'static str,
    /// The words it takes, as an error about them shows them.
    pub synopsis: &'static str,
    /// What it does, in a line: the help's first sentence about it.
    pub summary: &'static str,
    /// More on what it does, after the summary.
    pub detail: &'static str,
    /// How it exits, as its help says after `Exits`: `0 when the score reaches the threshold, …`.
    pub exits: &'static str,
    /// Whether it takes an id first, such as a mutant's.
    pub takes_id: bool,
    /// Command lines that use it, for its help and reference page.
    pub examples: &'static [&'static str],
}

/// How an option takes a value.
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

/// An option a tool takes, as its parser reads it and its help shows it.
pub struct CliOption {
    /// Without its dashes: `threshold`.
    pub name: &'static str,
    /// What its value stands for, `N`; empty for a flag.
    pub value: &'static str,
    /// How it takes a value.
    pub kind: Kind,
    /// The heading it's listed under, as the Java edition groups its options.
    pub group: &'static str,
    /// Every value it takes, when it takes only a few.
    pub choices: &'static [&'static str],
    /// What it does, as its help says it.
    pub help: &'static str,
    /// The commands that take it.
    pub commands: &'static [&'static str],
    /// The environment variables that stand in for it.
    pub environment: &'static str,
    /// What an example adds to a command for it, `--threshold=70`; or, starting with the tool's
    /// name, the whole example, for an option only one command takes.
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
        if self
            .example
            .strip_prefix(D::TOOL)
            .is_some_and(|rest| rest.starts_with(' '))
        {
            return self.example.to_string();
        }
        let id = if command.takes_id && !D::WITHOUT_ID.contains(&self.name) {
            format!(" {}", D::EXAMPLE_ID)
        } else {
            String::new()
        };
        format!("{} {}{id} {}", D::TOOL, command.name, self.example)
    }
}

/// A variable of the environment a tool reads, or a status it exits with.
pub struct Entry {
    /// The variable's name, or the status: `0`.
    pub name: &'static str,
    /// What it means, as the help lists it.
    pub meaning: &'static str,
    /// More on it, for the reference pages: empty when there's nothing more.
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

/// Whether `command` takes `--name`, given `value` (`None` without an `=`): an option the tool
/// doesn't declare, one this command doesn't take, or a flag given a value is an error.
pub fn accepts<D: Declaring>(
    command: Option<&Command>,
    name: &str,
    value: Option<&str>,
) -> Result<(), Failure> {
    let Some(option) = option::<D>(name) else {
        return Err(Failure::new(
            failure::UNKNOWN_OPTION,
            format!("unknown option --{name}"),
        ));
    };
    if let Some(command) = command {
        if !option.commands.contains(&command.name) {
            return Err(Failure::new(
                failure::OPTION_NOT_TAKEN,
                format!(
                    "{} doesn't take --{name}: {}",
                    command.name, command.synopsis
                ),
            ));
        }
    }
    if option.kind == Kind::Flag && value.is_some() {
        return Err(Failure::new(
            failure::OPTION_VALUE,
            format!("--{name} takes no value"),
        ));
    }
    Ok(())
}

/// `commands.json`: the commands and options as the docs site's reference pages read them, in the
/// family's shape. Each example is written for each way to run the tool: by its name, and its
/// [`Declaring::RUNNERS`].
pub fn model<D: Declaring>() -> Value {
    json!({
        "schema": D::SCHEMA,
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
    let examples: Vec<Value> = command.examples.iter().copied().map(runners::<D>).collect();
    let mut model = Map::new();
    model.insert("name".into(), command.name.into());
    model.insert("page".into(), command.page.into());
    model.insert("synopsis".into(), command.synopsis.into());
    model.insert("summary".into(), command.summary.into());
    model.insert("detail".into(), command.detail.into());
    model.insert("exits".into(), command.exits.into());
    model.insert(D::TAKES_ID_KEY.into(), command.takes_id.into());
    model.insert("examples".into(), examples.into());
    model.insert("options".into(), options.into());
    Value::Object(model)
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
            "- [`{} {}`](#{}): {}\n",
            D::TOOL,
            command.name,
            command.page,
            command.summary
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
