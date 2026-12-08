# Architecture

How mutastic for Rust is built, for people working on it. To use it, see the [docs](docs/README.md);
for the conventions the code is held to, [AGENTS.md](AGENTS.md).

## How a run works

1. **The project.** `workspace` reads the package from `cargo metadata`: its targets, its features
   and the workspace around it. A workspace's root that isn't itself a package is refused, with
   the members named. `cfg` judges which `cfg` predicates hold, so code this build doesn't have
   is counted rather than mutated: from the `cfg`s the package's last build in the copy had, which
   the wrapper keeps as it compiles it (`rustc --print cfg` with every `--cfg` it was given), where
   a name not among them is off; before a build, from `rustc --print cfg` for the target and the
   package's default features, where a predicate rustc doesn't know for every target is never
   taken as off. Once the copy is built, a run whose build's `cfg`s leave out code it mutated
   finds the mutants again with them and builds again.
2. **Mutants.** `sites` parses every file reachable from the package's targets with
   rust-analyzer's parser (`ra_ap_syntax`), from syntax alone, with no type information: by each
   `mod name;`, including one in the expansion of a `macro_rules!` of the crate's that a module
   calls as an item, as serde's `crate_root!()` declares its modules. It finds
   each site for each operator the run uses: the defaults in `sites.rs`, and `stronger` and
   `extended` in `sites/stronger.rs`, `sites/rollback.rs`, `sites/operators.rs` and
   `sites/extended.rs`. Only function bodies are mutated, and never test code. Unsafe code is
   fenced off by its syntax (`UnsafeMode`): left alone, or mutated and marked near unsafe. A
   mutant's id (`id`) is a hash of what it is, without its line, so it stays the same while code
   around it moves. Some mutants are made but skipped, with a reason by kind (`equivalent:`), so
   they keep their ids but stay out of the score.
3. **One build.** `workspace` copies the workspace to `target/mutastic/copy`, writing a file only
   when its bytes change, so Cargo's freshness checks keep the next build short. `schema` writes
   every mutant into the copy, each site a `match` on a switch whose last arm is the original code,
   without adding a line, and puts the switch's runtime at the end of the crate root. `compile`
   builds the copy: `cargo check --tests`, then `cargo build --tests`, with mutastic's own profile
   (overflow checks and debug assertions on). It blames each compile error on the mutants it lies
   in, withdraws them as unviable, and builds again. Flags reach only the user's crate, through
   `RUSTC_WORKSPACE_WRAPPER`, which is the mutastic binary itself (`wrapper`), never `RUSTFLAGS`.
4. **Coverage.** `testrun` lists the tests in each built test binary, `engine` drops those
   `--exclude-tests` names, and each of the rest runs alone with
   the switches recording which sites it reaches and the whole numbers each function was called
   with: the "inputs seen" on a card. Every test must pass here: one that fails runs again on its
   own, and if it then passes it's flaky, left out of the run, with what it reaches that varies
   (`flaky`); one that fails every time stops the run.
5. **Mutants, side by side.** `engine` runs each mutant against only the tests that reach its site,
   the fastest binary first, with `MUTASTIC_ACTIVE` naming it, each run a process of its own under a
   time limit, on `--workers` threads. The first failing test catches it; with
   `--confirm-catches`, the first whose failure repeats when it runs again on its own against the
   mutant, and with `--kill-matrix` the binaries after the catching one run too, to name every
   test that catches it. A process that dies without a test failing is run again, one test at a
   time, to see how: in safe code that's caught
   by the crash, and near unsafe code, or in std's own check of an unsafe precondition, it's a
   `RuntimeError`, out of the score. Near-unsafe mutants run with one test thread. Then `guard`
   runs each test that caught a mutant again, on its own with no mutant in: one that fails there
   is left out as flaky, the run can't pass, and each mutant it reached runs again without it.
6. **Suggested tests.** For each missed mutant whose function a test can call with whole numbers
   alone (`sites/callable.rs`), `suggest` runs the probe `schema` built beside that function, on
   the worker that found it missed: a test of mutastic's own, left out of the test list, that calls
   it on candidate inputs, as the code is and with the mutant in. The first input where they
   differ, and both values, go on the card, before the mutant's `mutant-finished` goes out. A probe
   that doesn't compile is dropped, not blamed on a mutant. A mutant no test reaches is probed the
   same way, for the assertion to start its function's first test with (`try:`, `start with:`).
7. **The report.** `report` prints the result in one of four formats: `full` cards for people,
   `concise` lines, `agent` text for coding agents, and `jsonl`, the `mutastic.events/v1` stream.
   `words` writes what a card says about a mutant: the gap, the change and the fix, in the Java
   edition's words. After a run, `hints` says what to run next, with the run's own values: a
   `hint:` line in each format, and `run-finished`'s `hints`.

`cli` is the `mutastic` command, and `cargo mutastic` runs the same `cli::main`. `run`, `verify`,
`explain` and `next` share the first three steps, and `mutants` stops after the second. `next` runs
every mutant once, then only those it left uncaught while the code under test is the same, and
prints the misses as a queue (`report/next.rs`).

## Modules

All the code is in `crates/mutastic/src`:

| Module | What it does |
|---|---|
| `cli` | The command: the Rust edition's command line, its `Parsing` and `Commanding` for the core's, the one command it runs itself (`build`, which measures the build), and the exit status |
| `commands` | Every command, option, environment variable and exit status, declared once, the Rust edition's through the core's `commands::Declaring`: what the parser takes, `gate --help`, `docs/commands.json` and `docs/reference/commands.md` |
| `workspace` | Reads the package from `cargo metadata`; keeps mutastic's copy in step |
| `locate` | Checks the directory a command names before anything runs there, finds the package that holds it, and says what's wrong with the command to run instead |
| `similar` | The one name close to a mistyped one, offered and never acted on: the output kit's |
| `cfg` | Which `cfg` predicates hold in mutastic's build: built, not built, or not known |
| `rust_model` | The Rust edition's part of the core's run model: a function's call, the package as Cargo has it, and a run's rustc, profile and unsafe mode |
| `sites` | Finds mutants with rust-analyzer's parser; the operators, their sets, and unsafe fencing; `sites/callable.rs`, whether a test can call a function, and how |
| `id` | Mutant ids and fingerprints |
| `schema` | Writes every mutant into the copy behind a switch, and the switch's runtime |
| `compile` | Builds the copy, blames compile errors on mutants, withdraws the unviable ones |
| `incremental` | Whether the copy's build is incremental: `MUTASTIC_INCREMENTAL`, or off when the rustc wrapper Cargo runs refuses it |
| `wrapper` | mutastic as Cargo's `RUSTC_WORKSPACE_WRAPPER`, adding flags to the user's crate only |
| `testrun` | Lists and runs libtest binaries' tests, with a time limit |
| `instrumented` | The user's coverage instrumentation (`cargo llvm-cov show-env`), which mutastic's builds and test runs leave out |
| `cargo_env` | The `CARGO_PKG_*` variables cargo sets for a test binary it runs, which `testrun` sets as it runs one |
| `properties` | Property tests: the frameworks a package uses, the seed and settings each test process gets, the frameworks that can't be seeded, and the input a failing property names |
| `flaky` | Flaky tests: how many reruns, what a test reaches that varies, and the words for a test that always fails |
| `engine` | A run, the core's, with what only Rust's knows (`Running for Rust`): Cargo's build and its `cfg`s, libtest's words for one test at a time, what a crash, an exit or a panic means, where a test is written, and the suggested tests |
| `words` | What a card says: the gap, the change, the inputs seen and the help |
| `suggest` | Suggested tests: candidate inputs, running the probes, and the test written out |
| `report` | The formats and report files, the core's (`report`), with the Rust edition's words for them: its operators' docs and arid rules, Cargo's arguments, rstest's cases, where a test is written, the statement a change is in, the suggested tests, and rustc |
| `nextrun` | What the last `mutastic next` left uncaught, and the hash of the code under test, its test code taken out, that says whether only those run again |
| `shares` | A run split across machines, the core's (`shares`), with the Rust edition's: its code is its Rust files and Cargo manifests, a share's includes the features its build's arguments turned on, and the whole run's mutants are found as a Rust run finds them |

`crates/tastic-terminal` is mutastic's one crate with unsafe code, which `mutastic` reads as
`mutastic::terminal`: the terminal's width, its input read a key at a time for `t`, and the signals
a run listens for and leaves the terminal as it was on. It calls the C library directly rather
than take a dependency for a handful of calls, so the crate is the audit boundary. The workspace
forbids unsafe code, which no `#[allow]` can undo; this crate denies it, allows it only in each
platform's `ffi` module, and denies `unsafe_op_in_unsafe_fn`, `undocumented_unsafe_blocks`,
`multiple_unsafe_ops_per_block` and `missing_safety_doc`: one operation to an `unsafe` block, each
with a `// SAFETY:` comment. Everything else in it is safe logic over a trait of those calls,
tested against a fake. Nightly, `.github/workflows/unsafe.yml` runs its tests under Miri, which
can't call C, for each platform it lays out C's structs for, and under AddressSanitizer on a
terminal, the C calls included. The tests also hold each struct and constant declared for C to the
`libc` and `windows-sys` crates', its only dependencies, and only its tests'. `tests/docs.rs` keeps
the unsafe code there. It's `publish = false`, as `mutastic` is.

`crates/tastic-output` is the output kit, carved out for the other tools in the family to share:
colour roles, glyphs and labels (`paint`, `glyphs`), escaping and the agent's fence (`untrusted`),
the one name close to a mistyped one (`similar`), help's layout (`layout`), and a progress line's
bar, width and heartbeat (`progress`), and the events' envelope (`envelope`). It knows nothing of mutastic: it depends on none of the
workspace's crates, so it can't reach up, and `tests/layers.rs` holds it to that. `mutastic`
re-exports `similar` and `untrusted` whole, as `mutastic::similar` and `mutastic::untrusted`, and
draws its report, progress and help with the rest. It's `publish = false`. Its crates are named
`tastic-*`, as the family's, not mutastic's: `proptastic/proptastic-rs` takes them from git at a
commit, as another edition takes the core.

`crates/tastic-cli` is the family's command line, carved out of the core for proptastic's CLI:
commands, options, environment and exit codes declared once (`commands`, through
`commands::Declaring`, which names the tool, its tagline and its `commands.json` shape), `--help`
written from them (`help`), the one close name for a mistyped word with the line again to copy
(`mistyped`, `command_line`), the errors' shape, a code as a string with its correction and how sure
a command it offers is (`failure`), and which edition reads a directory by its build files, with
`--edition` when two are there (`routing`). It knows no tool: each gives its words, and lists its
own codes. The core re-exports it in the modules it came from (`commands`, `cli::help`,
`cli::mistyped`, `command_line`) with mutastic's words, keeps its closed list of codes
(`failure::Code`, which a `tastic_cli::failure::Failure` converts to by name), and keeps what's
mutation-shaped: `cli::Parsing`, `cli::prepare` and the variables that stand in for options.
`mutastic`'s `edition` routes with `tastic_cli::routing`, naming the Rust, Java and Swift
editions' builds. It depends on the kit alone of the workspace's crates, and `tests/layers.rs`
holds it to that and to naming no tool. It's `publish = false`.

`crates/mutastic-core` is what every edition shares and no language's, carved out for the Swift
edition to depend on: errors and their codes (`failure`), the command line written back to copy
(`command_line`), mutant ids (`id`), the project's ignores and proposals (`ignores`), the lines a
change touched (`since`), a mutant's fate (`status`), the run records and their comparison
(`record`, `records`), the tests watched since a run named them likely flaky (`watch`), the
baseline's file (`baseline`), what to run next after a run (`hints`), whether a coding agent's
harness runs mutastic (`harness`), `init --agents`'s notes (`init`), and amounts and times as
mutastic writes them (`amounts`, `slept`). It
knows no Cargo, rustc or Rust parser: where an edition's own words go in, the edition gives them,
as `since::changed_since_in` takes the source files' pathspecs and `id::of` the edition's name,
each one of the words an `edition::Edition` names (`NAME`, `ISSUES`, `TOOLS`, `SOURCES`), which
the Rust edition gives as `rust_edition::Rust`.
`mutastic` re-exports the modules that need nothing of Rust's whole (`amounts`, `ignores`,
`records`, `slept`), and wraps the others in modules of the same name with Rust's words: `failure`
(where to report a bug, and that Cargo is a tool a command it offers runs), `id` (`rust`), `since`
(`*.rs`) and `mistyped` (`command_line`'s line and shell); and `record`, `baseline` and `watch`
with what they make of a Rust run's `engine::Report`, which the core doesn't know yet. `engine`
re-exports `Status`.

The core holds the run's model too, which every reader of a run takes: what a run finds
(`sites`: each `Mutant`, its `Change` and `Form`, the `Function`s and `File`s, the `Crate`), the
project (`project::Project`), the lines `--at` asks for (`at`), and the run's result (`run`: each
`MutantResult`, the `Report`, and the tests it left out, the flaky and the likely flaky).
Which of a run's mutants are twins is the core's too (`twins`): an edition gives each mutant its
keys, the same code at least, and the core skips all but one of each set as the same as it.
What only an edition knows of these is its own, through `edition::Extension`: a type for each of a
function, the project and a run, kept in their `ext`. The Rust edition's are in `rust_model`: how
a test calls a function with whole numbers alone (`Function`), the package as Cargo has it
(`Package`), and the run's rustc, profile and `UnsafeMode` (`Run`). `sites::Function`,
`sites::Crate`, `workspace::Project` and `engine::Report` name the core's types with `Rust`'s, and
what only Cargo's project does (its `cfg` record, `-p`'s spec and the `cargo` command to run) is
`workspace::CargoProject`'s. What a card says of a mutant is the core's too (`words`): the change, the
gap, the inputs seen and the help, in every edition's words, with an edition's own for the shapes
only its language has (`words::Idioms`). The Rust edition's, in `words`, are for `?`, a thread
nothing waits for, `drop`, a file removed, a rules file's operator, and the note on code near
unsafe code; and the suffixes Rust's whole numbers take.

The parts an edition plugs into a run are the core's traits (`parts`), each generic over the
edition's `Extension`: `ProjectReader` reads the project a command names, `SiteFinder` finds its
mutants, `Build` builds them all at once behind their switches, withdrawing the unviable, and
`TestRunner` lists the tests a build made and runs them with a mutant live, none, or the switches
recording what each test reaches (`Switches`). The Swift edition implements them for SwiftPM and
Xcode. The Rust edition's run goes through them: `workspace` reads the package (`ProjectReader`
for `Rust`), `sites::Sites` finds its mutants with unsafe code treated as asked, `compile::Build`
builds them with the recorders and probes a run asks for, its `Built`'s `ext` the profile Cargo
built with and the probes that compiled, and `testrun` lists and runs libtest's binaries
(`TestRunner` for `Rust`), a live switch being `MUTASTIC_ACTIVE` alone, so property tests shrink as
the person has them in every run, and a recording one `MUTASTIC_COVERAGE`. What only Rust's run
does besides, the suggested tests' probes, calls `testrun::run` itself.

The run itself is the core's too (`engine`), so every edition finds, builds, covers and runs
each mutant the same way, and judges a catch alike. `engine::run` picks the mutants a run asks for
(`--only`, `--at`, `--since`, `--shard`, the audit's), skips what the project's ignores and rules
say, builds them once, records what each test reaches and the whole numbers it passes, leaves out
the flaky, runs each mutant against the tests that reach it on `--workers` threads, under the time
limits (`limits`), with `--confirm-catches` and `--kill-matrix`, then checks every catch on the
code as it is (`guard`) and leaves out the tests the run can't trust (`likely`). `engine::estimate`
is `mutants --estimate`'s pass. What only an edition knows of a run is `engine::Running`, over its
parts: its finder, its build and what that knows besides, its test runner's words for running tests
one at a time and uncaptured, the order of its test artifacts, the test running when a process
exited, what a crash and a catch mean in its language, how its tests are listed on a card, its
compiler's version, what its build keeps of what it compiled, its words for tests that fail without
a mutant or reach nothing, and the tests it suggests. The Rust edition's is in `engine`, which names
the core's run with `Rust`; its probes still call `testrun::run` itself.

The commands' bodies are the core's too (`command`): `run`, with a share's events and
`--from-shards`, the run's record and its comparison with the last (`record::of`), the watch of
likely flaky tests (`watch::after`), the report files, GitHub's annotations and summary, and
`--fail-on-new` and the baseline's note; `next`, its pass and its queue; `verify` and `explain`;
`ignore`, with `--propose`, `--accept`, `--remove` and `--prune`; `baseline` (its entries,
`baseline::entries`); `mutants`, with what each set would add from the tests' times
(`test_times`) or `--estimate`'s pass (`command::mutants`); and `gate open`, `check` and `close`,
over the edition's `gate::TestCode` and `gate_count::Counting` (`command::gate`). Each is generic over the edition's `command::Commanding`: what its own
options ask of a run, the hash of its code under test and of the build's arguments, the running
mutastic's hash, the files and lines `--at` names, its note after a run, a split run put back
together, and the tests its failure for tests that fail without a mutant names. The Rust edition's
is in `cli`.

The reports are the core's too (`report`): the formats, `full`, `concise`, `agent` and `jsonl`;
`report/next.rs`, `mutastic next`'s queue, its order and `--top`, in each format; `report/files.rs`,
`mutation.json` and its page, vendored in `report/page/`; `report/sarif.rs`; and
`report/github.rs`, the annotations and job summary a run on GitHub Actions adds. Each is generic
over the edition's `report::Reporting`, which gives what only it knows: its version and docs, its
operators' docs and explanations and its arid rules, what a timeout at the ceiling says, the
arguments given to its build tool, a table's case and the property tests' frameworks, where a test
is written, the statement a change is in, how its operators rank, a program's `main`, the compiler
and the build's settings, and the suggested tests. The Rust edition's is `report`'s `impl
Reporting for Rust`.

The run's progress, a split run's shares, the gate and what `verify` says are the core's too.
`progress` draws the live block, the heartbeat lines and the live events from each
`progress::Step` a run tells it, generic over the edition's `progress::Progressing`: its build
tool's words and its build's steps, one or more (`progress::Builder`), its compiler's name,
what `run-started` says of its build, and the terminal (`progress::Terminal`), which the Rust
edition reads with `mutastic::terminal`.
`shares` deals the mutants to `--shard`s and puts a split run back together, with the edition
saying which of its files are the code a run tests and what its run's `ext` holds. `gate`,
`gate_budget` and `gate_count` hold an agent's task: what the gate reads of an edition's test code
is `gate::TestCode`, and what the count of the tests in the background needs, to read the project
and list the tests its build makes, `gate_count::Counting`. `verify` says each mutant's fate. The
Rust edition's `progress`, `shares`, `gate`, `gate_count` and `gate_budget` name the core's with
`Rust`'s words, and find the whole run's mutants and list its tests from Cargo's build.

`mutastic.yaml` and the commands' declarations are the core's too. `config` reads the file, its
rules, `extends:`, the operators and the gate's, `exclude-tests:`, `build:` and `timeout-ceiling:`,
generic over the edition's `config::Configuring`: how its paths are written (`::` and `crate` in
Rust), its arid rules, its operators and their sets, and what `filters:` is told. `commands` holds
the shape of a command, an option, a variable of the environment and an exit status, and writes the
lookups, the option check, `commands.json` and `commands.md` from an edition's declarations, which
it makes through `commands::Declaring`: its commands, options, environment, exit codes, docs, an
example's id, the words typed for each command, the help's examples and the other ways to run it
(`cargo mutastic`). The Rust edition's `config` and `commands` hold its words and declarations,
and name the core's functions with them.

The command line is read in the core too (`cli`), so every edition's options, errors, corrections
and `--help` are one product's. `cli::prepare` does it in order: the help when it's asked for
(`cli::help`), the command, its options as declared and each value as its option takes it
(`cli::parse`, into a `cli::Parsed`), the words that aren't options (`cli::arguments`), the
variables that stand in for options (`cli::environment`), the directory the command runs in
(`cli::locate`) and `mutastic.yaml` (`cli::configure`); a mistake is answered in the person's
words (`cli::mistyped`), and `cli::format` and `cli::style` choose the output. What only an
edition knows it gives through `cli::Parsing`: its default operators, what `--at` takes, its own
commands and options (Rust's `build` and `--unsafe`, kept in `Parsed`'s `own`), how a directory
names its project, and what it reads of `mutastic.yaml` besides (Rust's rules files and the
build's arguments). The Rust edition's is in `cli`, which then runs the command; its `mistyped`,
`help` and `environment` name the core's with `Rust`.

The core depends on the output kit and the family's command line alone of the
workspace's crates, and `tests/layers.rs` holds it to that and to naming nothing only Rust's
edition knows. It's on crates.io only because `cargo-mutastic` depends on it.

### Another edition's dependency

Another edition, such as `mutastic/mutastic-swift`, takes the core and the kit from git, at a
release's tag, so it moves to a new core on purpose. They're on crates.io too, at each release's
version, but only so `cargo install cargo-mutastic` can build: they make no promise there beyond
what `cargo-mutastic` needs.

```toml
[dependencies]
mutastic-core = { git = "https://github.com/mutastic/mutastic-rs", tag = "vX.Y.Z" }
tastic-output = { git = "https://github.com/mutastic/mutastic-rs", tag = "vX.Y.Z" }
```

Cargo finds each crate in the workspace at that tag by its name. All at the same tag, as the core
depends on the kit and the command line by path; Cargo.lock then pins the commit the tag named.
Tags up to v1.5.0 name the kit and the terminal crate `mutastic-output` and `mutastic-terminal`;
from the commit that carved `tastic-cli`, they're `tastic-output` and `tastic-terminal`, so an
edition moving its pin past it renames them in its manifest (or keeps its own names with
`package = "tastic-output"`), and names its tool, tagline and `commands.json` shape in its
`Declaring`. A sibling tool takes the `tastic-*` crates the same way, by `rev` until it releases. Until a tag holds what
an edition needs, `rev = "<commit on main>"` in place of `tag`, moved to a tag before that edition
releases. A change to the core is a change to every edition that takes it: its pull request says
so, and the next tag carries it.

## The crates on crates.io

`crates/mutastic` is published as `cargo-mutastic`, the name Cargo subcommands go by, with the
crates it depends on (RELEASING.md, *crates.io*); its library keeps the name `mutastic`, as the
tests and the fuzz targets use it. `pointer/` is the `mutastic` crate, which only says to install
`cargo-mutastic`: a workspace of its own, as its `mutastic` binary and the real one would build to
the same file in this one's `target/`. `crates/mutastic-rs` holds the one name reserved there,
empty and `publish = false`.

The operators' pages, `docs/operators/`, are built into the binary for `explain` and the cards,
and a published crate can't reach outside its directory, so `crates/mutastic/operators/` keeps a
copy, which `tests/operator_pages.rs` holds to the pages.

## Layers

All of mutastic is one crate, so nothing in Cargo stops the engine from reaching up into the
report, or the project's model from reaching into the engine; and once one module reaches up, the
two can only change together. So each module is in a layer, and uses only the modules in its own
layer and those below it. Modules in one layer may use each other. `tests/layers.rs` reads this
table and every `crate::` path in each module's files, and fails on one that reaches up, naming
the file and line, and on a module the table doesn't place. A new module goes in the lowest layer
that has everything it uses.

| Layer | Modules | What they are |
|---|---|---|
| command | `cli`, `environment`, `gate`, `gate_budget`, `gate_count` | The commands, the variables that stand in for options, and `gate`, which holds an agent's task |
| output | `report`, `progress`, `nextrun`, `help`, `operator_docs` | What a run prints and writes: the formats, the progress line, `next`'s queue, help and the operators' docs |
| run | `engine`, `watch`, `suggest`, `baseline`, `cases`, `flaky`, `record`, `shares` | A run, with Rust's words for the core's: suggested tests, the flaky tests, and what a run keeps and compares |
| build and tests | `compile`, `incremental`, `testrun`, `schema`, `wrapper`, `test_times`, `test_files`, `words`, `origin`, `at` | The one build, the test binaries and their times, and what a card says of a mutant |
| project | `workspace`, `sites`, `arid`, `callrules`, `cfg`, `config`, `edition`, `locate`, `properties`, `instrumented`, `java`, `swift`, `build_args`, `rust_model`, `cargo_env` | The package, its mutants, its settings and the frameworks it uses |
| base | `failure`, `commands`, `mistyped`, `id`, `limits`, `since`, `rust_edition` | Errors, the commands' declarations, and text, ids and times as mutastic writes them, with the Rust edition's words for the core's |
| core | `amounts`, `guard`, `ignores`, `likely`, `records`, `slept` | The editions' core's modules, from `crates/mutastic-core`, which `lib.rs` re-exports |
| kit | `similar`, `untrusted` | The output kit's modules, from `crates/tastic-output`, which `lib.rs` re-exports |

`commands` is in the base, not beside `cli`: every error that names an option, and the help, read
its declarations.

## What it shares with the Java edition

The two editions share a contract, not code: the operators' ids (`mutastic/boundary` means the same
change in both), the cards' words, the score, and the `mutastic.events/v1` schema. A copy of the
schema, pinned from the Java repository, is in `crates/mutastic/tests/schema/`, and the tests
check the events mutastic prints against it, and `tests/e2e/contract.rs` that it's the copy the
editions' contract names. Every event says `"edition": "rust"`. Where the editions differ,
[docs/differences-from-java.md](docs/differences-from-java.md) says how.

## Tests

| Where | What it holds |
|---|---|
| `#[cfg(test)]` modules in `src/` | Unit tests, beside the code |
| `tests/e2e/samples.rs` | `mutastic run` on the fixtures, through the binary, as a person runs it |
| `tests/e2e/truth.rs` | A card says what its mutant does: each claim written into the source behaves as the mutant does |
| `tests/e2e/properties.rs` | Property tests: two runs with one seed are the same run, a catch names its input, a named mutant's is shrunk, and the frameworks mutastic can't seed are noted |
| `tests/e2e/shares.rs` | Two shares of the pricing fixture, put back together, are the whole run, in every format; shares that aren't one run's are refused |
| `tests/ids.rs` | Every mutant of every fixture, under every operator, held to `tests/ids/ids.tsv` |
| `tests/e2e/contract.rs`, `tests/contract.rs` | The editions' contract, pinned from the Java repository by the newest of `contract/pins`: the command line, help, error codes, the summary, the agent format, events and mutation.json, each as the contract says or a recorded difference |
| `tests/layers.rs` | Each module uses only its own layer and those below, as [Layers](#layers) has them |
| `tests/e2e/docs.rs`, `tests/docs.rs` | Every output block in the docs and the README is what mutastic prints; every link, command, id and Rust example in them is checked; every missed card on the operators fixture is true |

Every test is in one of two tiers. A **unit** test starts no process (mutastic, cargo, git, a
fixture's tests), opens no connection, never sleeps or waits on the clock, and writes only under a
temporary directory or the build directory; it may read the fixtures. Every other test is an
**end-to-end** test, and size decides, not intent: a test that calls a helper that starts a
process is one. The end-to-end tests are `tests/e2e/main.rs`, whose modules are inside `mod e2e`,
and, where a test needs a crate's private items, a `mod e2e` beside them, so each one's name has
`e2e::` in it. `just test-unit` runs the unit tier (`cargo test -- --skip e2e::`) and `just
test-e2e` the other; plain `cargo test` runs both, as mutation does. `cargo xtask tiers` (`xtask/`,
`just tiers`, in `just check` and CI) reads every test and the functions it calls in the
workspace's crates, and fails on a unit test that can reach a process, a connection, a sleep, a
busy wait or a write into the sources, saying the way there, and on an end-to-end test that can't.
A write inside an `if` that reads an environment variable is a bless mode's (`MUTASTIC_IDS_WRITE`),
which no tier's recipe may set; an `#[ignore]`d test is in neither tier, so it says why, or an
end-to-end test runs it again. Its rules and the closed list of exceptions, each with its reason,
are in `xtask/src/tiers/rules.rs`.

`fixtures/` holds the crates they run on, each a package of its own outside mutastic's workspace:
`pricing` (the Java edition's sample, ported), `operators` (an example of each operator), `truth`
(each shape a mutated expression can take), `unsafety`, `loops`, `places`, `platforms`, `ranking`,
`suggestions`, `cfg-off-variants` and `cfg-off-counted` (code under `cfg`s only the build can
judge), `unreached` (code no test reaches, for the assertion to start with), `repeats`
(identical lines in one function), `flaky` (a test that fails on its first
try, and passes after), `properties` (proptest and quickcheck properties, one boundary only some draws catch), `false-catches` (a test that passes before any mutant and fails on its own
after them), `mod-in-macro` (a module a macro declares), `nested-build` (a test that builds a crate depending on
this one with `cargo` itself, under `forbid(unsafe_code)` and `deny(warnings)`), `spin` and `timeout-sum` (a loop a mutant never
ends, reached by one fast test, and by twenty slow ones besides), `transfers` (a small crate whose
ids are kept) and `workspace`. `samples.rs` and
`truth.rs` run mutastic on them in place, so its copy goes in each fixture's own `target/`;
`docs.rs` copies them to the system's temporary directory first, so the commands it captures read
as a person types them at the repository's root. The tests keep their copies there warm for the
next process: at most as many of each as there are cores, and one unused for a day is removed.
