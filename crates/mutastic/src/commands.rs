//! The commands and options `mutastic` takes, declared once. The parser accepts an option only as
//! declared here, and only on the commands it names; `--help` is written from these ([`crate::help`]);
//! and so is `docs/commands.json`, the docs site's reference pages, in the Java edition's shape
//! (`mutastic.commands/v1`). The docs test fails while the committed copy differs from
//! [`model`]: `just docs-output` (`MUTASTIC_DOCS_WRITE=1 cargo test --test docs`) writes it again.

use mutastic_core::commands::Declaring;
use serde_json::Value;

use crate::failure::Failure;
use crate::rust_edition::Rust;

pub use mutastic_core::commands::{CliOption, Command, Entry, Kind, SCHEMA};

/// Where the Rust edition's docs are served.
pub const DOCS: &str = "https://docs.mutastic.io/rust/";

/// A mutant of the pricing fixture, for the examples: its boundary at `total == 100`.
const ID: &str = "mb2f8ae57";

const EVERY_COMMAND: &[&str] = &[
    "run",
    "verify",
    "explain",
    "ignore",
    "gate open",
    "gate check",
    "gate close",
    "mutants",
    "next",
    "baseline",
    "doctor",
];

/// Every command `mutastic` takes, as `--help` and the docs show it.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "run",
        page: "run",
        synopsis: "mutastic run [DIR] [OPTIONS]",
        summary: "Mutate the package and run its tests against each mutant",
        detail: "DIR is the package's directory, here unless given; in a workspace, a member's. The \
                 run passes when the score reaches the threshold, or with --fail-on-new when every \
                 mutant no test catches is in the baseline. A full run, one without --only or \
                 --at, writes report files, and offers the commands to work on each missed mutant. Its \
                 progress goes to stderr, so stdout holds only the result. --shard runs one share \
                 of the mutants, for splitting a run across CI jobs, and --from-shards puts the \
                 shares back together as the whole run. A package that needs an argument to build, \
                 a feature to turn on, say, gets what follows -- on the line.",
        exits: "0 when the score reaches the threshold, 1 when it doesn't; with --fail-on-new, 0 \
                when every mutant no test catches is in the baseline, and the score reaches any \
                --threshold given, 1 when not; with \
                --only or --at, 0 when each mutant named is caught or skipped, as verify judges \
                it, and 1 while one is still missed or not covered.",
        takes_id: false,
        examples: &[
            "mutastic run",
            "mutastic run fixtures/pricing --threshold=70",
            "mutastic run --since=HEAD",
            "mutastic run --since=main",
            "mutastic run fixtures/pricing --at=src/lib.rs:26-29",
            "mutastic run --fail-on-new",
            "mutastic run fixtures/pricing --operators=stronger",
            "mutastic run --shard=2/4 --threshold=0",
            "mutastic run --from-shards=shares --threshold=70",
        ],
    },
    Command {
        name: "verify",
        page: "verify",
        synopsis: "mutastic verify ID... [DIR]",
        summary: "Run mutants' tests: it passes when they catch every one not skipped",
        detail: "How a fix is proved: each missed mutant offers it as \"done when\", and a card \
                 with several mutants names them all, split by commas; spaces split them too, and \
                 the directory comes after them. An id names its mutant whatever options showed \
                 it, so verify needs no --operators or --unsafe to find one.",
        exits: "0 when it catches each mutant named, or the mutant is skipped or crashed where a \
                crash proves nothing; 1 while one is still missed or not covered.",
        takes_id: true,
        examples: &[
            "mutastic verify mb2f8ae57",
            "mutastic verify mb2f8ae57 fixtures/pricing",
            "mutastic verify mb2f8ae57 m95f96847 fixtures/pricing",
        ],
    },
    Command {
        name: "explain",
        page: "explain",
        synopsis: "mutastic explain ID [DIR]",
        summary: "Everything known of one mutant, with its tests run",
        detail: "Its card when it's missed, or what became of it otherwise, then what the change \
                 is, its operator, how its id is made, where it is, and how the last run of every \
                 mutant, by run or next, went for it, from that run's mutation.json.",
        exits: "0 whatever the mutant's result: it explains, it doesn't judge.",
        takes_id: true,
        examples: &[
            "mutastic explain mb2f8ae57",
            "mutastic explain mb2f8ae57 fixtures/pricing",
        ],
    },
    Command {
        name: "ignore",
        page: "ignore",
        synopsis: "mutastic ignore ID [DIR] --reason=WHY",
        summary: "Record a decision not to test one mutant",
        detail: "It goes in .mutastic/ignores.yaml in the package's directory with its line and \
                 the reason, to commit and review, and lapses when that line changes: the mutant \
                 runs again, and run-finished lists it in staleIgnores. --remove takes one back; \
                 ignore --prune takes away every one that has lapsed. --propose records it in \
                 .mutastic/proposals.yaml instead, for a person to accept with --accept: how a \
                 coding agent says a mutant isn't worth a test, since until then it still counts \
                 as missed. A proposal that a mutant is equivalent or unreachable says the one case \
                 where it differs, and why that can't happen. It runs no tests, and each step says \
                 how to undo it.",
        exits: "0 when the decision is recorded, proposed, accepted or removed; 1 when --accept \
                names a mutant that isn't proposed, or --remove one that isn't ignored.",
        takes_id: true,
        examples: &[
            "mutastic ignore mb2f8ae57 --reason=\"totals are rounded to tens\"",
            "mutastic ignore mb2f8ae57 --propose --as=unreachable --reason=\"Differs only when total is 100. That can't happen because prices end in 9.\"",
            "mutastic ignore --accept mb2f8ae57",
            "mutastic ignore --remove mb2f8ae57",
            "mutastic ignore --prune",
        ],
    },
    Command {
        name: "next",
        page: "next",
        synopsis: "mutastic next [DIR] [OPTIONS]",
        summary: "Show the missed mutant most worth a test first, and why",
        detail: "The missed mutants as a queue, one line's at a time, in the order a run ranks \
                 them: its card, why it's first, and the command that says when it's done. --top \
                 shows the first few, spread over the code. With a baseline, new misses come before \
                 the baseline's. While the code under test is the same, \
                 it runs only the mutants the last next left uncaught, so any a new test catches \
                 drop out; once that code changes, it runs every mutant again. A mutant proposed \
                 for ignoring isn't queued: it waits on a person. For an agent, one task, and to \
                 run next again after it.",
        exits: "0 when nothing missed is left, or only mutants proposed for ignoring; 1 while \
                something is queued.",
        takes_id: false,
        examples: &[
            "mutastic next",
            "mutastic next --since=origin/main",
            "mutastic next --top=5",
            "mutastic next --format=agent",
        ],
    },
    Command {
        name: "baseline",
        page: "baseline",
        synopsis: "mutastic baseline [DIR]",
        summary: "Record every mutant missed now, so later misses are told from them",
        detail: "Runs the mutants and writes each one missed or not covered, by id, to \
                 .mutastic/baseline.yaml in the package's directory, to commit. From then on a \
                 miss that isn't in it is new: gate holds only new misses, next offers them first, \
                 and run --fail-on-new fails only on them. It's never rewritten to take in new \
                 misses: --prune runs the mutants and drops the baseline's that are caught now.",
        exits: "0 when the baseline is written or pruned; 1 when there's one already and --prune \
                isn't given, or --prune is given and there's none.",
        takes_id: false,
        examples: &["mutastic baseline", "mutastic baseline --prune"],
    },
    Command {
        name: "gate open",
        page: "gate-open",
        synopsis: "mutastic gate open [DIR]",
        summary: "Start gating a coding agent's task: keep where it starts",
        detail: "Keeps the commit the task starts from, its ignores, and how many tests run and \
                 are ignored, in target/mutastic, so gate check can say whether the task is done. \
                 With --hook, once for each of the agent's sessions; at a later prompt, it takes in \
                 the ignores made since the agent stopped.",
        exits: "0 once it has kept where the task starts; 2 outside a git repository with a \
                commit.",
        takes_id: false,
        examples: &["mutastic gate open", "mutastic gate open --hook=claude"],
    },
    Command {
        name: "gate check",
        page: "gate-check",
        synopsis: "mutastic gate check [DIR]",
        summary: "Say whether a gated task is done: its changed lines' mutants caught",
        detail: "Runs the tests and the mutants on the lines changed since gate open: the tests \
                 run even with no mutant on those lines, and only a task that changed nothing \
                 skips them. The task is done when the tests pass, each mutant is caught or \
                 proposed for a person to ignore, no ignore was made by the task, and no test was \
                 taken away or ignored; until then it says what's left, as the agent \
                 format does. With --hook it answers as the agent's hook, and lets the agent stop, \
                 saying what's left, when it changed nothing since it was sent back, or after \
                 --tries.",
        exits: "0 when the task is done, 1 when it isn't, 2 when no task is open. With --hook, 0 \
                either way: the answer is what it prints, a block or a message, as the agent's \
                hooks read it, and with nothing open the agent may stop.",
        takes_id: false,
        examples: &["mutastic gate check", "mutastic gate check --hook=claude"],
    },
    Command {
        name: "gate close",
        page: "gate-close",
        synopsis: "mutastic gate close [DIR]",
        summary: "Stop gating a task: forget where it started",
        detail: "The next gate open starts a new task.",
        exits: "0 whether a task was open or not: it says which, or with --hook says nothing.",
        takes_id: false,
        examples: &["mutastic gate close"],
    },
    Command {
        name: "mutants",
        page: "mutants",
        synopsis: "mutastic mutants [DIR]",
        summary: "List the mutants, without building or running anything",
        detail: "One line each: its id, place, operator, the change, and the function it's in. A \
                 mutant near unsafe code says why it's marked, and the last lines count what was \
                 left out. With --operators and --unsafe, it shows what those would add before a \
                 run. With --operators and a recorded run, the line before the count estimates \
                 what the set adds to the tests' time; --estimate measures the tests first.",
        exits: "0 once they're listed.",
        takes_id: false,
        examples: &[
            "mutastic mutants",
            "mutastic mutants fixtures/pricing --operators=stronger",
            "mutastic mutants fixtures/pricing --at=src/lib.rs:26",
        ],
    },
    Command {
        name: "init",
        page: "init",
        synopsis: "mutastic init --agents [DIR]",
        summary: "Print notes for a coding agent's AGENTS.md or CLAUDE.md, and write them with \
                  --write",
        detail: "The notes say how to check only the lines changed, close a miss, look into one \
                 and set up CI, for the instructions an agent always loads: AGENTS.md, which most \
                 agents read, or CLAUDE.md, Claude Code's. They're printed on stdout and nothing \
                 else, so >> AGENTS.md works. --write puts them in DIR's AGENTS.md, or \
                 --write=FILE in that file, in place of an older version's where there is one, \
                 else at its end. Their first line names the version that wrote them, so a later \
                 init tells a stale copy.",
        exits: "0 once the notes are printed, written, or found there already.",
        takes_id: false,
        examples: &[
            "mutastic init --agents",
            "mutastic init --agents --write",
            "mutastic init --agents --write=CLAUDE.md",
        ],
    },
    Command {
        name: "doctor",
        page: "doctor",
        synopsis: "mutastic doctor [DIR]",
        summary: "Say what's wrong with a project's setup and tests, and what fixes each",
        detail: "Reads mutastic.yaml, what's in .mutastic, a coding agent's notes and the last \
                 full run on record. It builds nothing, runs no test and changes nothing. What's \
                 broken stops mutastic doing what the project asks; what's to improve works, and \
                 could work better: tests that run code and don't check it, code no test reaches, \
                 a baseline to prune. Each has a name, and doctor: in mutastic.yaml skips one by \
                 it, with a reason.",
        exits: "0 when nothing is broken, whatever there is to improve; 1 when something is.",
        takes_id: false,
        examples: &[
            "mutastic doctor",
            "mutastic doctor fixtures/pricing",
            "mutastic doctor --format=agent",
        ],
    },
];

/// Every option, with the commands that take it.
pub const OPTIONS: &[CliOption] = &[
    CliOption {
        name: "threshold",
        value: "N",
        kind: Kind::Value,
        group: "Running",
        choices: &[],
        help: "The score a run must reach to pass, a whole number from 0 to 100; 80 unless set",
        commands: &["run"],
        environment: "",
        example: "--threshold=70",
    },
    CliOption {
        name: "fail-on-new",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Pass when every mutant no test catches is in .mutastic/baseline.yaml, and fail on \
               one that isn't: the threshold isn't applied, unless --threshold is given too, when \
               both must hold. For a package whose score can't reach it yet; mutastic baseline \
               writes the file",
        commands: &["run"],
        environment: "",
        example: "--fail-on-new",
    },
    CliOption {
        name: "since",
        value: "REF",
        kind: Kind::OptionalValue,
        group: "Running",
        choices: &[],
        help: "The fast way while you work: mutate only the lines changed since the merge-base \
               of HEAD and REF, uncommitted and new files included; the default branch without \
               one. With no mutant on those lines, nothing is built or run",
        commands: &["run", "next"],
        environment: "",
        example: "--since=main",
    },
    CliOption {
        name: "only",
        value: "ID",
        kind: Kind::Value,
        group: "Running",
        choices: &[],
        help: "Run one mutant, or several split by commas, whatever --operators says",
        commands: &["run"],
        environment: "",
        example: "--only=mb2f8ae57",
    },
    CliOption {
        name: "at",
        value: "PATH:LINE",
        kind: Kind::Repeated,
        group: "Running",
        choices: &[],
        help: "Run, or list, only the mutants on a line of a source file, or with :FROM-TO on those \
               lines, under the run's operators; several split by commas. The run passes when each \
               is caught or skipped",
        commands: &["run", "mutants"],
        environment: "",
        example: "--at=src/lib.rs:26",
    },
    CliOption {
        name: "workers",
        value: "N",
        kind: Kind::Value,
        group: "Running",
        choices: &[],
        help: "How many mutants run side by side; half the cores, from 1 to 4, unless set",
        commands: &["run", "verify", "explain", "next", "baseline"],
        environment: "",
        example: "--workers=2",
    },
    CliOption {
        name: "confirm-catches",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Run each catching test again on its own, to confirm the catch",
        commands: &["run", "verify", "explain", "next", "baseline"],
        environment: "",
        example: "--confirm-catches",
    },
    CliOption {
        name: "kill-matrix",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Run every test that reaches a caught mutant, to name each that catches it, not \
               only the first: for measuring an order, slower",
        commands: &["run"],
        environment: "",
        example: "--kill-matrix --format=jsonl",
    },
    CliOption {
        name: "shard",
        value: "N/M",
        kind: Kind::Value,
        group: "Running",
        choices: &[],
        help: "Run only the Nth of M shares of the mutants, to split one run across machines. It \
               keeps its results in shares/N-of-M in target/mutastic for --from-shards",
        commands: &["run"],
        environment: "",
        example: "--shard=2/4 --threshold=0",
    },
    CliOption {
        name: "from-shards",
        value: "DIR",
        kind: Kind::Value,
        group: "Running",
        choices: &[],
        help: "Run no mutants: put together the results every share of a split run kept, found \
               anywhere in DIR, as the whole run, with its reports and threshold; for baseline, \
               the whole run its baseline is taken or pruned from",
        commands: &["run", "baseline"],
        environment: "",
        example: "--from-shards=shares",
    },
    CliOption {
        name: "no-suggestions",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Don't look for a test that catches each missed mutant, which runs the missed \
               mutant's function outside the tests",
        commands: &["run", "explain", "next"],
        environment: "",
        example: "--no-suggestions",
    },
    CliOption {
        name: "force-coverage",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Build and run every test even when no mutant is there to run, to check or time \
               the suite",
        commands: &["run"],
        environment: "",
        example: "--since --force-coverage",
    },
    CliOption {
        name: "exclude-tests",
        value: "TEST",
        kind: Kind::Repeated,
        group: "Running",
        choices: &[],
        help: "A test to leave out of the run, by its name as a run shows it, or a module of \
               tests by its path: one that can't run reliably here, with a race or a fixed port; \
               the summary names it, and says so of a name that matches no test. mutastic.yaml's \
               exclude-tests: leaves one out of every run, with its reason",
        commands: &["run", "verify", "explain", "next", "baseline"],
        environment: "",
        example: "--exclude-tests=tests::small_orders_pay_full_price",
    },
    CliOption {
        name: "operators",
        value: "OPERATORS",
        kind: Kind::Repeated,
        group: "Running",
        choices: &[],
        help: "Which operators run: a set (defaults, stronger, extended or all), an operator's id \
               or namespace, or any with - in front to leave it out, in place of mutastic.yaml's \
               operators; defaults unless set",
        commands: &["run", "mutants", "next", "baseline", "gate open", "gate check"],
        environment: "",
        example: "--operators=stronger",
    },
    CliOption {
        name: "estimate",
        value: "",
        kind: Kind::Flag,
        group: "Running",
        choices: &[],
        help: "Run every test once, with no mutant in, and estimate what defaults, stronger and \
               all would take",
        commands: &["mutants"],
        environment: "",
        example: "--estimate",
    },
    CliOption {
        name: "unsafe",
        value: "MODE",
        kind: Kind::Value,
        group: "Running",
        choices: &["skip", "enclosing", "all"],
        help: "Which unsafe code is mutated: skip leaves unsafe code and the functions holding \
               an unsafe block alone, enclosing mutates those functions too, all unsafe code as \
               well; skip unless set",
        commands: &["run", "mutants", "next", "baseline"],
        environment: "",
        example: "--unsafe=enclosing",
    },
    CliOption {
        name: "report",
        value: "KIND[:PATH]",
        kind: Kind::Repeated,
        group: "Running",
        choices: &["json", "html", "sarif", "none"],
        help: "A report file a full run writes: json (mutation.json), html (mutation.html) or \
               sarif (mutation.sarif), in target/mutastic unless a path is given, or none; json and \
               html unless set",
        commands: &["run"],
        environment: "",
        example: "--report=json",
    },
    CliOption {
        name: "format",
        value: "FORMAT",
        kind: Kind::Value,
        group: "Output",
        choices: &["full", "brief", "concise", "grouped", "agent", "jsonl"],
        help: "How the result is shown; full on a terminal, concise elsewhere, agent for coding \
               agents; explain takes full and jsonl, and doctor those and agent",
        commands: &["run", "next", "explain", "doctor"],
        environment: "MUTASTIC_FORMAT, MUTASTIC_AGENT",
        example: "--format=jsonl",
    },
    CliOption {
        name: "each-mutant",
        value: "",
        kind: Kind::Flag,
        group: "Output",
        choices: &[],
        help: "A card for every missed mutant, not one for the mutants of each line",
        commands: &["run"],
        environment: "",
        example: "--each-mutant",
    },
    CliOption {
        name: "vocabulary",
        value: "WORDS",
        kind: Kind::Value,
        group: "Output",
        choices: &["plain", "classic"],
        help: "plain says caught and missed; classic says killed and survived",
        commands: &["run", "explain", "next"],
        environment: "MUTASTIC_VOCABULARY",
        example: "--vocabulary=classic",
    },
    CliOption {
        name: "color",
        value: "WHEN",
        kind: Kind::Value,
        group: "Output",
        choices: &["auto", "always", "never"],
        help: "Colour: auto uses it on a terminal that wants it",
        commands: &["run", "explain", "next", "doctor"],
        environment: "NO_COLOR, FORCE_COLOR",
        example: "--color=never",
    },
    CliOption {
        name: "hyperlinks",
        value: "WHEN",
        kind: Kind::Value,
        group: "Output",
        choices: &["auto", "always", "never"],
        help: "File locations as links a terminal can open: auto uses them on a terminal",
        commands: &["run", "explain", "next"],
        environment: "",
        example: "--hyperlinks=never",
    },
    CliOption {
        name: "progress",
        value: "STYLE",
        kind: Kind::Value,
        group: "Output",
        choices: &["auto", "bar", "counter", "none"],
        help: "Progress on stderr: redrawn in place on a terminal, a line every 30 s in logs, CI and \
               agents' runs, or none",
        commands: &["run", "verify", "explain", "next", "baseline"],
        environment: "MUTASTIC_PROGRESS",
        example: "--progress=counter",
    },
    CliOption {
        name: "top",
        value: "N",
        kind: Kind::Value,
        group: "Output",
        choices: &[],
        help: "How many of the queue next shows, at most one a function and two a file; 1 unless \
               set, at most 25",
        commands: &["next"],
        environment: "",
        example: "mutastic next --top=5",
    },
    CliOption {
        name: "reason",
        value: "WHY",
        kind: Kind::Value,
        group: "Ignoring",
        choices: &[],
        help: "Why the mutant isn't worth a test: every ignore says",
        commands: &["ignore"],
        environment: "",
        example: "--reason=\"totals are rounded to tens\"",
    },
    CliOption {
        name: "as",
        value: "KIND",
        kind: Kind::Value,
        group: "Ignoring",
        choices: crate::ignores::KINDS,
        help: "What sort of decision it is",
        commands: &["ignore"],
        environment: "",
        example: "--as=unreachable --reason=\"totals are rounded to tens\"",
    },
    CliOption {
        name: "remove",
        value: "",
        kind: Kind::Flag,
        group: "Ignoring",
        choices: &[],
        help: "Take the mutant's ignore, or its proposal, away, so it runs again",
        commands: &["ignore"],
        environment: "",
        example: "mutastic ignore --remove mb2f8ae57",
    },
    CliOption {
        name: "propose",
        value: "",
        kind: Kind::Flag,
        group: "Ignoring",
        choices: &[],
        help: "Propose the ignore for a person to accept, rather than make it: a coding agent's \
               way. An equivalent or unreachable mutant's reason says the one case where it \
               differs and why that can't happen",
        commands: &["ignore"],
        environment: "",
        example:
            "--propose --as=unreachable --reason=\"Differs only when total is 100. That can't \
                  happen because prices end in 9.\"",
    },
    CliOption {
        name: "accept",
        value: "",
        kind: Kind::Flag,
        group: "Ignoring",
        choices: &[],
        help: "Accept a proposed ignore: it moves into the ignores, as proposed",
        commands: &["ignore"],
        environment: "",
        example: "mutastic ignore --accept mb2f8ae57",
    },
    CliOption {
        name: "prune",
        value: "",
        kind: Kind::Flag,
        group: "Ignoring",
        choices: &[],
        help: "Take away every ignore whose line has changed; with baseline, every mutant the \
               tests catch now",
        commands: &["ignore", "baseline"],
        environment: "",
        example: "--prune",
    },
    CliOption {
        name: "hook",
        value: "AGENT",
        kind: Kind::Value,
        group: "Gate",
        choices: &["claude"],
        help: "Run as the agent's hook: read its input on stdin, and answer as its hooks do",
        commands: &["gate open", "gate check", "gate close"],
        environment: "",
        example: "--hook=claude",
    },
    CliOption {
        name: "tries",
        value: "N",
        kind: Kind::Value,
        group: "Gate",
        choices: &[],
        help: "With --hook, how many times check sends the agent back before it lets it stop and \
               says what's left, from 1 to 100; 3 unless set",
        commands: &["gate check"],
        environment: "",
        example: "mutastic gate check --hook=claude --tries=5",
    },
    CliOption {
        name: "agents",
        value: "",
        kind: Kind::Flag,
        group: "Init",
        choices: &[],
        help: "Notes for a coding agent's always-loaded instructions, AGENTS.md or CLAUDE.md",
        commands: &["init"],
        environment: "",
        example: "mutastic init --agents",
    },
    CliOption {
        name: "write",
        value: "FILE",
        kind: Kind::OptionalValue,
        group: "Init",
        choices: &[],
        help: "Write the notes into DIR's AGENTS.md, or FILE, in place of an older version's; \
               without it they're only printed",
        commands: &["init"],
        environment: "",
        example: "mutastic init --agents --write=CLAUDE.md",
    },
    CliOption {
        name: "edition",
        value: "EDITION",
        kind: Kind::Value,
        group: "Editions",
        choices: &["rust", "java", "swift"],
        help: "Which edition runs; unless set, the build file in DIR, or the nearest above it: \
               Cargo.toml for rust, pom.xml, build.gradle or settings.gradle for java, \
               Package.swift, an .xcodeproj or an .xcworkspace for swift",
        commands: EVERY_COMMAND,
        environment: "",
        example: "--edition=rust",
    },
];

/// The environment variables mutastic reads, and what each does.
pub const ENVIRONMENT: &[Entry] = &[
    Entry {
        name: "MUTASTIC_FORMAT",
        meaning: "The format when --format isn't given",
        detail: "For a machine or a CI job that always wants the same format, `concise` say. A \
                 format mutastic doesn't have is refused, as the option's is.",
    },
    Entry {
        name: "MUTASTIC_AGENT=1",
        meaning: "The agent format, for coding agents; 0 for neither it nor an agent's progress",
        detail: "A coding agent's harness is seen by its own variable (`CLAUDECODE` and the \
                 rest), so mutastic answers in the format agents read best, with progress as \
                 lines; 1 says so anywhere else. 0 says no agent runs it, where a harness's \
                 variable is set but a person reads the output. `--format` and `MUTASTIC_FORMAT` \
                 still win.",
    },
    Entry {
        name: "MUTASTIC_VOCABULARY",
        meaning: "plain or classic, when --vocabulary isn't given",
        detail: "`classic` says killed and survived instead of caught and missed. The JSON report \
                 and the event stream always use the standard names. Any other value is refused.",
    },
    Entry {
        name: "MUTASTIC_PILLS",
        meaning: "Labels: square (the default), rounded (for a Nerd Font) or off",
        detail: "How labels such as MISSED and PASS are drawn. `rounded` needs a terminal font with \
                 Nerd Font glyphs; `off` leaves out the coloured blocks and keeps the words. Any \
                 other value is refused.",
    },
    Entry {
        name: "MUTASTIC_ARID=audit",
        meaning: "Run the mutants the arid filters skip, and say what happened",
        detail: "Adds an Arid audit row to the summary: how many of those mutants ran, and how \
                 many the tests caught.",
    },
    Entry {
        name: "MUTASTIC_GITHUB=off",
        meaning: "No GitHub Actions annotations or job summary",
        detail: "On GitHub Actions (`GITHUB_ACTIONS=true`), a full run annotates the line of each \
                 of its first ten misses and adds a summary to the job's page. `off` leaves them \
                 out.",
    },
    Entry {
        name: "MUTASTIC_GATE_BUDGET",
        meaning: "Seconds a hooked gate check may take",
        detail: "600 unless set: what the agents' plugins' Stop hook allows. The check waits for \
                 the count of the task's start only as long as this leaves, and hands over before \
                 it runs when its last run took longer.",
    },
    Entry {
        name: "MUTASTIC_GATE_COUNT_WAIT",
        meaning: "Seconds gate check waits for the count of the task's start",
        detail: "240 unless set. A count not done by then is left, and a pass says the check \
                 compared the test attributes in the source only.",
    },
    Entry {
        name: "NO_COLOR",
        meaning: "No colour",
        detail: "Set to anything, it turns colour off, as it does for many tools.",
    },
    Entry {
        name: "FORCE_COLOR",
        meaning: "Colour even off a terminal",
        detail: "Set to anything, it turns colour on where mutastic can't tell a person is \
                 reading, such as a CI log that shows colour. It wins over `NO_COLOR`.",
    },
    Entry {
        name: "TERM=dumb",
        meaning: "No colour, unless `FORCE_COLOR` is set, and progress as lines",
        detail: "",
    },
    Entry {
        name: "MUTASTIC_BUILD_ARGS",
        meaning: "Arguments for the build tool, unless the command line gives some",
        detail: "Split at spaces, with quotes around an argument that has some: `--offline --locked`. \
                 The tests don't get them, and no command mutastic offers repeats them, so a \
                 secret goes here rather than after `--`. It replaces `build:`'s `args:` in \
                 `mutastic.yaml`.",
    },
    Entry {
        name: "MUTASTIC_PROGRESS",
        meaning: "auto, bar, counter or none, when --progress isn't given",
        detail: "For a script or a CI job that always wants the same. Any other value is refused.",
    },
    Entry {
        name: "MUTASTIC_TERM_PROGRESS",
        meaning: "true or false: whether the terminal's tab shows the run's progress",
        detail: "Unset, it does in Windows Terminal, ConEmu, Ghostty and WezTerm, which say they \
                 draw it. Cargo's `CARGO_TERM_PROGRESS_TERM_INTEGRATION` is read too.",
    },
    Entry {
        name: "MUTASTIC_HEARTBEAT",
        meaning: "Seconds a log may go without a progress line",
        detail: "30 unless set. Off a terminal, a line with the phase, its counts and its clock is \
                 printed whenever this long has passed since the last. A value that isn't a number \
                 above 0 is refused.",
    },
    Entry {
        name: "MUTASTIC_HINTS=0",
        meaning: "No hints of what to run next",
        detail: "After a run, the `hint:` lines of the summary and the agent format, and \
                 `run-finished`'s `hints`, say what to run next, with every value filled in, only \
                 where it applies: `explain` for one miss, `next` for several, and after a run of \
                 every mutant that took two minutes or more, the `--since` that checks only your \
                 branch's or your uncommitted changes, which a progress note names before a long \
                 run too. 0 leaves them all out.",
    },
    Entry {
        name: "CI",
        meaning: "Progress as lines, not redrawn in place",
        detail: "Set to anything but `false` or `0`; as are `TF_BUILD`, `GITHUB_ACTIONS`, \
                 `GITLAB_CI`, `BUILDKITE`, `JENKINS_URL`, `TEAMCITY_VERSION` and `CIRCLECI`, \
                 since some CI services pretend to be a terminal.",
    },
    Entry {
        name: "CLAUDECODE",
        meaning: "The agent format and progress as lines, for a coding agent",
        detail: "As are `CLAUDE_CODE`, `AI_AGENT`, `GEMINI_CLI`, `CODEX_SANDBOX`, \
                 `CODEX_THREAD_ID`, `OPENCODE`, `CURSOR_AGENT`, `COPILOT_AGENT`, `COPILOT_CLI`, \
                 `AUGMENT_AGENT` and `JUNIE_DATA`, which coding agents' harnesses set, unless \
                 `MUTASTIC_AGENT=0`; `--format` and `MUTASTIC_FORMAT` still win. `REPL_ID` and \
                 `GOOSE_PROVIDER`, which can be set where a person types, change only progress.",
    },
    Entry {
        name: "CARGO",
        meaning: "The cargo mutastic runs",
        detail: "Cargo sets it for `cargo mutastic`; `cargo` on the `PATH` otherwise.",
    },
    Entry {
        name: "RUSTC",
        meaning: "The rustc Cargo builds with, as for any Cargo build",
        detail: "The result names its version.",
    },
    Entry {
        name: "MUTASTIC_VERSION",
        meaning: "In a Maven or Gradle project, the Java edition's release to use",
        detail: "Such as `0.5.0`, fetched if it isn't kept. Unset, from 1.0.0 it's the newest release of this mutastic's own major and minor version.",
    },
    Entry {
        name: "MUTASTIC_INCREMENTAL",
        meaning: "0 to build the mutants without Cargo's incremental compilation",
        detail: "1 unless set: Cargo's `CARGO_INCREMENTAL` for the build mutastic makes with the \
                 mutants in, which keeps the next run's build quick. 0 saves the disk it takes. \
                 Unset, it's 0 when the build's rustc wrapper is sccache, which refuses it.",
    },
    Entry {
        name: "MUTASTIC_HOME",
        meaning: "Where the Java edition's releases, and the Swift edition installed, are kept",
        detail: "`~/.mutastic` unless set.",
    },
    Entry {
        name: "MUTASTIC_STDERR_TTY",
        meaning: "Whether stderr is a terminal, 1 or 0, for the Java edition",
        detail: "The JDK can't tell, so `mutastic` sets it when it runs the Java edition, unless \
                 it's set already.",
    },
    Entry {
        name: "MUTASTIC_COLUMNS",
        meaning: "The terminal's width, for the Java edition",
        detail: "The JDK can't ask the terminal, so `mutastic` sets it when it runs the Java \
                 edition on a terminal, unless it's set already.",
    },
    Entry {
        name: "MUTASTIC_JAVA_ENGINE",
        meaning:
            "A Java edition's `bin/mutastic` to run instead, such as one built from its source",
        detail: "Nothing is fetched.",
    },
    Entry {
        name: "MUTASTIC_JAVA_RELEASES",
        meaning: "Where the Java edition's releases are downloaded from, for a mirror",
        detail: "GitHub's releases of `mutastic/mutastic` unless set.",
    },
    Entry {
        name: "MUTASTIC_SWIFT_ENGINE",
        meaning: "A Swift edition's mutastic to run in a Swift project, such as one built from \
                  its source",
        detail: "Unless set, the Swift edition installed in `~/.mutastic/swift-<version>/`, by \
                 `just install` in its checkout or fetched from its releases: the newest of this \
                 mutastic's minor version, or else the newest. With none installed, the release \
                 for this machine is fetched the first time; with none published, a Swift \
                 package or Xcode project is refused.",
    },
    Entry {
        name: "MUTASTIC_SWIFT_RELEASES",
        meaning: "Where the Swift edition's releases are downloaded from, for a mirror",
        detail: "GitHub's releases of `mutastic/mutastic-swift` unless set.",
    },
    Entry {
        name: "MUTASTIC_JAVA_HOME",
        meaning: "The JDK mutastic runs on, 25 or later",
        detail: "Unless set, the newest JDK 25 or later of `JAVA_HOME` and those installed where \
                 SDKMAN, asdf, mise, Gradle, IntelliJ, Homebrew, macOS and Linux keep them. Your \
                 build and its tests keep the `JAVA_HOME` and `PATH` you gave them.",
    },
    Entry {
        name: "JAVA_HOME",
        meaning: "In a Maven or Gradle project, the JDK the build runs on",
        detail: "`java` on the `PATH` unless set. mutastic leaves it as it is for the build and \
                 its tests, and runs on it too when it's the newest JDK 25 or later found.",
    },
];

/// The codes mutastic exits with, and what each means.
pub const EXIT_CODES: &[Entry] = &[
    Entry {
        name: "0",
        meaning: "The score reaches the threshold, or with --fail-on-new no miss is new; for verify, each mutant named is caught, \
                  skipped, or crashed where a crash proves nothing; for gate check, the task is \
                  done; for next, nothing missed is left but what's proposed for ignoring",
        detail: "",
    },
    Entry {
        name: "1",
        meaning: "The score is below the threshold, or with --fail-on-new a miss is new; for verify, a mutant named is still missed or \
                  not covered; for gate check, the task isn't done; for ignore --accept or --remove, \
                  the mutant isn't proposed or ignored; for next, something is queued; for baseline, there's one \
                  already, or none to prune; for doctor, something is broken",
        detail: "",
    },
    Entry {
        name: "2",
        meaning: "mutastic couldn't run: an unknown option, a word the command doesn't take, not \
                  a Cargo package, a workspace's root, an id that isn't a mutant of the package, \
                  shares --from-shards can't put together as one run, --fail-on-new with no \
                  baseline, a Java or Swift edition that can't start, or no task open for gate \
                  check",
        detail: "",
    },
    Entry {
        name: "3",
        meaning: "The tests fail without any mutant: a test fails with no mutant in, so the run \
                  stops; or, for run and verify, a test that caught mutants fails on its own, \
                  with no mutant in. Its message offers the way past it: leaving the test out, \
                  with a reason, under exclude-tests: in mutastic.yaml",
        detail: "",
    },
];

impl Declaring for Rust {
    const TOOL: &'static str = "mutastic";
    const TAGLINE: &'static str = mutastic_core::commands::TAGLINE;
    const SCHEMA: &'static str = mutastic_core::commands::SCHEMA;
    const TAKES_ID_KEY: &'static str = mutastic_core::commands::TAKES_ID_KEY;
    const WITHOUT_ID: &'static [&'static str] = mutastic_core::commands::WITHOUT_ID;
    const SAY_WHAT_THEY_NEED: &'static [&'static str] = mutastic_core::commands::SAY_WHAT_THEY_NEED;
    const DOCS: &'static str = DOCS;
    const EXAMPLE_ID: &'static str = ID;
    const COMMANDS: &'static [Command] = COMMANDS;
    const OPTIONS: &'static [CliOption] = OPTIONS;
    const ENVIRONMENT: &'static [Entry] = ENVIRONMENT;
    const EXIT_CODES: &'static [Entry] = EXIT_CODES;
    /// The Java edition's Maven and Gradle runners have no counterpart here.
    const RUNNERS: &'static [(&'static str, &'static str)] = &[("cargo", "cargo ")];
    const PAGE_HEAD: &'static str = PAGE_HEAD;
    const WORDS: &'static [&'static str] = WORDS;
    const EXAMPLES: &'static [&'static str] = EXAMPLES;
    const START_HERE: &'static [Entry] = mutastic_core::cli::help::START_HERE;

    fn value_meant(name: &str, value: &str) -> String {
        mutastic_core::commands::value_meant(name, value)
    }
}

/// The commands, as typed after `mutastic`.
pub const WORDS: &[&str] = &[
    "run", "verify", "explain", "ignore", "gate", "mutants", "next", "baseline", "init", "doctor",
    "help",
];

/// A few commands to start from, for `mutastic --help`.
pub const EXAMPLES: &[&str] = &[
    "mutastic run",
    "mutastic run fixtures/pricing --threshold=70",
    "mutastic run --since=main",
    "mutastic verify mb2f8ae57",
];

/// What `commands.md` says under its heading.
const PAGE_HEAD: &str = "<!-- Written from crates/mutastic/src/commands.rs by the docs test, with \
     just docs-output (MUTASTIC_DOCS_WRITE=1 cargo test --test docs); change the declarations, \
     not this page. -->\n\n\
     Every command `mutastic` takes, with its options, the environment it reads and the codes it \
     exits with. `cargo mutastic` takes the same words.\n\n";

/// The command declared by that name: `run`, `gate open`.
pub fn command(name: &str) -> Option<&'static Command> {
    mutastic_core::commands::command::<Rust>(name)
}

/// The option declared by that name, without its dashes.
pub fn option(name: &str) -> Option<&'static CliOption> {
    mutastic_core::commands::option::<Rust>(name)
}

/// The options `command` takes, in the order they're declared.
pub fn options_for(command: &str) -> Vec<&'static CliOption> {
    mutastic_core::commands::options_for::<Rust>(command)
}

/// Whether `command` takes `--name`, given `value` (`None` without an `=`).
pub fn accepts(command: Option<&Command>, name: &str, value: Option<&str>) -> Result<(), Failure> {
    mutastic_core::commands::accepts::<Rust>(command, name, value).map_err(Failure::from)
}

/// `commands.json`, the commands and options as the docs site's reference pages read them. Each
/// example is written for the two ways to run mutastic, `mutastic` and `cargo mutastic`.
pub fn model() -> Value {
    mutastic_core::commands::model::<Rust>()
}

/// `commands.json` as it's kept in `docs/`.
pub fn json() -> String {
    mutastic_core::commands::json::<Rust>()
}

/// `docs/reference/commands.md`, the same declarations as a page GitHub shows.
pub fn markdown() -> String {
    mutastic_core::commands::markdown::<Rust>()
}
