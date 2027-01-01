# Commands

<!-- Written from crates/mutastic/src/commands.rs by the docs test, with just docs-output (MUTASTIC_DOCS_WRITE=1 cargo test --test docs); change the declarations, not this page. -->

Every command `mutastic` takes, with its options, the environment it reads and the codes it exits with. `cargo mutastic` takes the same words.

- [`mutastic run`](#run): Mutate the package and run its tests against each mutant
- [`mutastic verify`](#verify): Run mutants' tests: it passes when they catch every one not skipped
- [`mutastic explain`](#explain): Everything known of one mutant, with its tests run
- [`mutastic ignore`](#ignore): Record a decision not to test one mutant
- [`mutastic next`](#next): Show the missed mutant most worth a test first, and why
- [`mutastic baseline`](#baseline): Record every mutant missed now, so later misses are told from them
- [`mutastic gate open`](#gate-open): Start gating a coding agent's task: keep where it starts
- [`mutastic gate check`](#gate-check): Say whether a gated task is done: its changed lines' mutants caught
- [`mutastic gate close`](#gate-close): Stop gating a task: forget where it started
- [`mutastic mutants`](#mutants): List the mutants, without building or running anything
- [`mutastic init`](#init): Print notes for a coding agent's AGENTS.md or CLAUDE.md, and write them with --write
- [`mutastic doctor`](#doctor): Say what's wrong with a project's setup and tests, and what fixes each
- [Environment](#environment) and [exit codes](#exit-codes)

## run

`mutastic run [DIR] [OPTIONS]`

Mutate the package and run its tests against each mutant. DIR is the package's directory, here unless given; in a workspace, a member's. The run passes when the score reaches the threshold, or with --fail-on-new when every mutant no test catches is in the baseline. A full run, one without --only or --at, writes report files, and offers the commands to work on each missed mutant. Its progress goes to stderr, so stdout holds only the result. --shard runs one share of the mutants, for splitting a run across CI jobs, and --from-shards puts the shares back together as the whole run. A package that needs an argument to build, a feature to turn on, say, gets what follows -- on the line.

```sh
mutastic run
mutastic run fixtures/pricing --threshold=70
mutastic run --since=HEAD
mutastic run --since=main
mutastic run fixtures/pricing --at=src/lib.rs:26-29
mutastic run --fail-on-new
mutastic run fixtures/pricing --operators=stronger
mutastic run --shard=2/4 --threshold=0
mutastic run --from-shards=shares --threshold=70
```

**Options:** [`--threshold=N`](#--threshold), [`--fail-on-new`](#--fail-on-new), [`--since[=REF]`](#--since), [`--only=ID`](#--only), [`--at=PATH:LINE`](#--at), [`--workers=N`](#--workers), [`--confirm-catches`](#--confirm-catches), [`--kill-matrix`](#--kill-matrix), [`--shard=N/M`](#--shard), [`--from-shards=DIR`](#--from-shards), [`--no-suggestions`](#--no-suggestions), [`--force-coverage`](#--force-coverage), [`--exclude-tests=TEST`](#--exclude-tests), [`--operators=OPERATORS`](#--operators), [`--unsafe=MODE`](#--unsafe), [`--report=KIND[:PATH]`](#--report), [`--format=FORMAT`](#--format), [`--each-mutant`](#--each-mutant), [`--vocabulary=WORDS`](#--vocabulary), [`--color=WHEN`](#--color), [`--hyperlinks=WHEN`](#--hyperlinks), [`--progress=STYLE`](#--progress), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when the score reaches the threshold, 1 when it doesn't; with --fail-on-new, 0 when every mutant no test catches is in the baseline, and the score reaches any --threshold given, 1 when not; with --only or --at, 0 when each mutant named is caught or skipped, as verify judges it, and 1 while one is still missed or not covered.

## verify

`mutastic verify ID... [DIR]`

Run mutants' tests: it passes when they catch every one not skipped. How a fix is proved: each missed mutant offers it as "done when", and a card with several mutants names them all, split by commas; spaces split them too, and the directory comes after them. An id names its mutant whatever options showed it, so verify needs no --operators or --unsafe to find one.

```sh
mutastic verify mb2f8ae57
mutastic verify mb2f8ae57 fixtures/pricing
mutastic verify mb2f8ae57 m95f96847 fixtures/pricing
```

**Options:** [`--workers=N`](#--workers), [`--confirm-catches`](#--confirm-catches), [`--exclude-tests=TEST`](#--exclude-tests), [`--progress=STYLE`](#--progress), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when it catches each mutant named, or the mutant is skipped or crashed where a crash proves nothing; 1 while one is still missed or not covered.

## explain

`mutastic explain ID [DIR]`

Everything known of one mutant, with its tests run. Its card when it's missed, or what became of it otherwise, then what the change is, its operator, how its id is made, where it is, and how the last run of every mutant, by run or next, went for it, from that run's mutation.json.

```sh
mutastic explain mb2f8ae57
mutastic explain mb2f8ae57 fixtures/pricing
```

**Options:** [`--workers=N`](#--workers), [`--confirm-catches`](#--confirm-catches), [`--no-suggestions`](#--no-suggestions), [`--exclude-tests=TEST`](#--exclude-tests), [`--format=FORMAT`](#--format), [`--vocabulary=WORDS`](#--vocabulary), [`--color=WHEN`](#--color), [`--hyperlinks=WHEN`](#--hyperlinks), [`--progress=STYLE`](#--progress), [`--edition=EDITION`](#--edition).

**Exit status:** 0 whatever the mutant's result: it explains, it doesn't judge.

## ignore

`mutastic ignore ID [DIR] --reason=WHY`

Record a decision not to test one mutant. It goes in .mutastic/ignores.yaml in the package's directory with its line and the reason, to commit and review, and lapses when that line changes: the mutant runs again, and run-finished lists it in staleIgnores. --remove takes one back; ignore --prune takes away every one that has lapsed. --propose records it in .mutastic/proposals.yaml instead, for a person to accept with --accept: how a coding agent says a mutant isn't worth a test, since until then it still counts as missed. A proposal that a mutant is equivalent or unreachable says the one case where it differs, and why that can't happen. It runs no tests, and each step says how to undo it.

```sh
mutastic ignore mb2f8ae57 --reason="totals are rounded to tens"
mutastic ignore mb2f8ae57 --propose --as=unreachable --reason="Differs only when total is 100. That can't happen because prices end in 9."
mutastic ignore --accept mb2f8ae57
mutastic ignore --remove mb2f8ae57
mutastic ignore --prune
```

**Options:** [`--reason=WHY`](#--reason), [`--as=KIND`](#--as), [`--remove`](#--remove), [`--propose`](#--propose), [`--accept`](#--accept), [`--prune`](#--prune), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when the decision is recorded, proposed, accepted or removed; 1 when --accept names a mutant that isn't proposed, or --remove one that isn't ignored.

## next

`mutastic next [DIR] [OPTIONS]`

Show the missed mutant most worth a test first, and why. The missed mutants as a queue, one line's at a time, in the order a run ranks them: its card, why it's first, and the command that says when it's done. --top shows the first few, spread over the code. With a baseline, new misses come before the baseline's. While the code under test is the same, it runs only the mutants the last next left uncaught, so any a new test catches drop out; once that code changes, it runs every mutant again. A mutant proposed for ignoring isn't queued: it waits on a person. For an agent, one task, and to run next again after it.

```sh
mutastic next
mutastic next --since=origin/main
mutastic next --top=5
mutastic next --format=agent
```

**Options:** [`--since[=REF]`](#--since), [`--workers=N`](#--workers), [`--confirm-catches`](#--confirm-catches), [`--no-suggestions`](#--no-suggestions), [`--exclude-tests=TEST`](#--exclude-tests), [`--operators=OPERATORS`](#--operators), [`--unsafe=MODE`](#--unsafe), [`--format=FORMAT`](#--format), [`--vocabulary=WORDS`](#--vocabulary), [`--color=WHEN`](#--color), [`--hyperlinks=WHEN`](#--hyperlinks), [`--progress=STYLE`](#--progress), [`--top=N`](#--top), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when nothing missed is left, or only mutants proposed for ignoring; 1 while something is queued.

## baseline

`mutastic baseline [DIR]`

Record every mutant missed now, so later misses are told from them. Runs the mutants and writes each one missed or not covered, by id, to .mutastic/baseline.yaml in the package's directory, to commit. From then on a miss that isn't in it is new: gate holds only new misses, next offers them first, and run --fail-on-new fails only on them. It's never rewritten to take in new misses: --prune runs the mutants and drops the baseline's that are caught now.

```sh
mutastic baseline
mutastic baseline --prune
```

**Options:** [`--workers=N`](#--workers), [`--confirm-catches`](#--confirm-catches), [`--from-shards=DIR`](#--from-shards), [`--exclude-tests=TEST`](#--exclude-tests), [`--operators=OPERATORS`](#--operators), [`--unsafe=MODE`](#--unsafe), [`--progress=STYLE`](#--progress), [`--prune`](#--prune), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when the baseline is written or pruned; 1 when there's one already and --prune isn't given, or --prune is given and there's none.

## gate open

`mutastic gate open [DIR]`

Start gating a coding agent's task: keep where it starts. Keeps the commit the task starts from, its ignores, and how many tests run and are ignored, in target/mutastic, so gate check can say whether the task is done. With --hook, once for each of the agent's sessions; at a later prompt, it takes in the ignores made since the agent stopped.

```sh
mutastic gate open
mutastic gate open --hook=claude
```

**Options:** [`--operators=OPERATORS`](#--operators), [`--hook=AGENT`](#--hook), [`--edition=EDITION`](#--edition).

**Exit status:** 0 once it has kept where the task starts; 2 outside a git repository with a commit.

## gate check

`mutastic gate check [DIR]`

Say whether a gated task is done: its changed lines' mutants caught. Runs the tests and the mutants on the lines changed since gate open: the tests run even with no mutant on those lines, and only a task that changed nothing skips them. The task is done when the tests pass, each mutant is caught or proposed for a person to ignore, no ignore was made by the task, and no test was taken away or ignored; until then it says what's left, as the agent format does. With --hook it answers as the agent's hook, and lets the agent stop, saying what's left, when it changed nothing since it was sent back, or after --tries.

```sh
mutastic gate check
mutastic gate check --hook=claude
```

**Options:** [`--operators=OPERATORS`](#--operators), [`--hook=AGENT`](#--hook), [`--tries=N`](#--tries), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when the task is done, 1 when it isn't, 2 when no task is open. With --hook, 0 either way: the answer is what it prints, a block or a message, as the agent's hooks read it, and with nothing open the agent may stop.

## gate close

`mutastic gate close [DIR]`

Stop gating a task: forget where it started. The next gate open starts a new task.

```sh
mutastic gate close
```

**Options:** [`--hook=AGENT`](#--hook), [`--edition=EDITION`](#--edition).

**Exit status:** 0 whether a task was open or not: it says which, or with --hook says nothing.

## mutants

`mutastic mutants [DIR]`

List the mutants, without building or running anything. One line each: its id, place, operator, the change, and the function it's in. A mutant near unsafe code says why it's marked, and the last lines count what was left out. With --operators and --unsafe, it shows what those would add before a run. With --operators and a recorded run, the line before the count estimates what the set adds to the tests' time; --estimate measures the tests first.

```sh
mutastic mutants
mutastic mutants fixtures/pricing --operators=stronger
mutastic mutants fixtures/pricing --at=src/lib.rs:26
```

**Options:** [`--at=PATH:LINE`](#--at), [`--operators=OPERATORS`](#--operators), [`--estimate`](#--estimate), [`--unsafe=MODE`](#--unsafe), [`--edition=EDITION`](#--edition).

**Exit status:** 0 once they're listed.

## init

`mutastic init --agents [DIR]`

Print notes for a coding agent's AGENTS.md or CLAUDE.md, and write them with --write. The notes say how to check only the lines changed, close a miss, look into one and set up CI, for the instructions an agent always loads: AGENTS.md, which most agents read, or CLAUDE.md, Claude Code's. They're printed on stdout and nothing else, so >> AGENTS.md works. --write puts them in DIR's AGENTS.md, or --write=FILE in that file, in place of an older version's where there is one, else at its end. Their first line names the version that wrote them, so a later init tells a stale copy.

```sh
mutastic init --agents
mutastic init --agents --write
mutastic init --agents --write=CLAUDE.md
```

**Options:** [`--agents`](#--agents), [`--write[=FILE]`](#--write).

**Exit status:** 0 once the notes are printed, written, or found there already.

## doctor

`mutastic doctor [DIR]`

Say what's wrong with a project's setup and tests, and what fixes each. Reads mutastic.yaml, what's in .mutastic, a coding agent's notes and the last full run on record. It builds nothing, runs no test and changes nothing. What's broken stops mutastic doing what the project asks; what's to improve works, and could work better: tests that run code and don't check it, code no test reaches, a baseline to prune. Each has a name, and doctor: in mutastic.yaml skips one by it, with a reason.

```sh
mutastic doctor
mutastic doctor fixtures/pricing
mutastic doctor --format=agent
```

**Options:** [`--format=FORMAT`](#--format), [`--color=WHEN`](#--color), [`--edition=EDITION`](#--edition).

**Exit status:** 0 when nothing is broken, whatever there is to improve; 1 when something is.

## Options

### `--threshold`

`--threshold=N`, for [`run`](#run). The score a run must reach to pass, a whole number from 0 to 100; 80 unless set.

```sh
mutastic run --threshold=70
```

### `--fail-on-new`

`--fail-on-new`, for [`run`](#run). Pass when every mutant no test catches is in .mutastic/baseline.yaml, and fail on one that isn't: the threshold isn't applied, unless --threshold is given too, when both must hold. For a package whose score can't reach it yet; mutastic baseline writes the file.

```sh
mutastic run --fail-on-new
```

### `--since`

`--since[=REF]`, for [`next`](#next), [`run`](#run). The fast way while you work: mutate only the lines changed since the merge-base of HEAD and REF, uncommitted and new files included; the default branch without one. With no mutant on those lines, nothing is built or run.

```sh
mutastic next --since=main
mutastic run --since=main
```

### `--only`

`--only=ID`, for [`run`](#run). Run one mutant, or several split by commas, whatever --operators says.

```sh
mutastic run --only=mb2f8ae57
```

### `--at`

`--at=PATH:LINE`, for [`mutants`](#mutants), [`run`](#run). Run, or list, only the mutants on a line of a source file, or with :FROM-TO on those lines, under the run's operators; several split by commas. The run passes when each is caught or skipped.

```sh
mutastic mutants --at=src/lib.rs:26
mutastic run --at=src/lib.rs:26
```

### `--workers`

`--workers=N`, for [`baseline`](#baseline), [`explain`](#explain), [`next`](#next), [`run`](#run), [`verify`](#verify). How many mutants run side by side; half the cores, from 1 to 4, unless set.

```sh
mutastic baseline --workers=2
mutastic explain mb2f8ae57 --workers=2
mutastic next --workers=2
mutastic run --workers=2
mutastic verify mb2f8ae57 --workers=2
```

### `--confirm-catches`

`--confirm-catches`, for [`baseline`](#baseline), [`explain`](#explain), [`next`](#next), [`run`](#run), [`verify`](#verify). Run each catching test again on its own, to confirm the catch.

```sh
mutastic baseline --confirm-catches
mutastic explain mb2f8ae57 --confirm-catches
mutastic next --confirm-catches
mutastic run --confirm-catches
mutastic verify mb2f8ae57 --confirm-catches
```

### `--kill-matrix`

`--kill-matrix`, for [`run`](#run). Run every test that reaches a caught mutant, to name each that catches it, not only the first: for measuring an order, slower.

```sh
mutastic run --kill-matrix --format=jsonl
```

### `--shard`

`--shard=N/M`, for [`run`](#run). Run only the Nth of M shares of the mutants, to split one run across machines. It keeps its results in shares/N-of-M in target/mutastic for --from-shards.

```sh
mutastic run --shard=2/4 --threshold=0
```

### `--from-shards`

`--from-shards=DIR`, for [`baseline`](#baseline), [`run`](#run). Run no mutants: put together the results every share of a split run kept, found anywhere in DIR, as the whole run, with its reports and threshold; for baseline, the whole run its baseline is taken or pruned from.

```sh
mutastic baseline --from-shards=shares
mutastic run --from-shards=shares
```

### `--no-suggestions`

`--no-suggestions`, for [`explain`](#explain), [`next`](#next), [`run`](#run). Don't look for a test that catches each missed mutant, which runs the missed mutant's function outside the tests.

```sh
mutastic explain mb2f8ae57 --no-suggestions
mutastic next --no-suggestions
mutastic run --no-suggestions
```

### `--force-coverage`

`--force-coverage`, for [`run`](#run). Build and run every test even when no mutant is there to run, to check or time the suite.

```sh
mutastic run --since --force-coverage
```

### `--exclude-tests`

`--exclude-tests=TEST`, for [`baseline`](#baseline), [`explain`](#explain), [`next`](#next), [`run`](#run), [`verify`](#verify). A test to leave out of the run, by its name as a run shows it, or a module of tests by its path: one that can't run reliably here, with a race or a fixed port; the summary names it, and says so of a name that matches no test. mutastic.yaml's exclude-tests: leaves one out of every run, with its reason.

```sh
mutastic baseline --exclude-tests=tests::small_orders_pay_full_price
mutastic explain mb2f8ae57 --exclude-tests=tests::small_orders_pay_full_price
mutastic next --exclude-tests=tests::small_orders_pay_full_price
mutastic run --exclude-tests=tests::small_orders_pay_full_price
mutastic verify mb2f8ae57 --exclude-tests=tests::small_orders_pay_full_price
```

### `--operators`

`--operators=OPERATORS`, for [`baseline`](#baseline), [`gate check`](#gate-check), [`gate open`](#gate-open), [`mutants`](#mutants), [`next`](#next), [`run`](#run). Which operators run: a set (defaults, stronger, extended or all), an operator's id or namespace, or any with - in front to leave it out, in place of mutastic.yaml's operators; defaults unless set.

```sh
mutastic baseline --operators=stronger
mutastic gate check --operators=stronger
mutastic gate open --operators=stronger
mutastic mutants --operators=stronger
mutastic next --operators=stronger
mutastic run --operators=stronger
```

### `--estimate`

`--estimate`, for [`mutants`](#mutants). Run every test once, with no mutant in, and estimate what defaults, stronger and all would take.

```sh
mutastic mutants --estimate
```

### `--unsafe`

`--unsafe=MODE`, for [`baseline`](#baseline), [`mutants`](#mutants), [`next`](#next), [`run`](#run). Which unsafe code is mutated: skip leaves unsafe code and the functions holding an unsafe block alone, enclosing mutates those functions too, all unsafe code as well; skip unless set. One of `skip`, `enclosing`, `all`.

```sh
mutastic baseline --unsafe=enclosing
mutastic mutants --unsafe=enclosing
mutastic next --unsafe=enclosing
mutastic run --unsafe=enclosing
```

### `--report`

`--report=KIND[:PATH]`, for [`run`](#run). A report file a full run writes: json (mutation.json), html (mutation.html) or sarif (mutation.sarif), in target/mutastic unless a path is given, or none; json and html unless set. One of `json`, `html`, `sarif`, `none`.

```sh
mutastic run --report=json
```

### `--format`

`--format=FORMAT`, for [`doctor`](#doctor), [`explain`](#explain), [`next`](#next), [`run`](#run). How the result is shown; full on a terminal, concise elsewhere, agent for coding agents; explain takes full and jsonl, and doctor those and agent. One of `full`, `brief`, `concise`, `grouped`, `agent`, `jsonl`. Also set by `MUTASTIC_FORMAT` or `MUTASTIC_AGENT`.

```sh
mutastic doctor --format=jsonl
mutastic explain mb2f8ae57 --format=jsonl
mutastic next --format=jsonl
mutastic run --format=jsonl
```

### `--each-mutant`

`--each-mutant`, for [`run`](#run). A card for every missed mutant, not one for the mutants of each line.

```sh
mutastic run --each-mutant
```

### `--vocabulary`

`--vocabulary=WORDS`, for [`explain`](#explain), [`next`](#next), [`run`](#run). plain says caught and missed; classic says killed and survived. One of `plain`, `classic`. Also set by `MUTASTIC_VOCABULARY`.

```sh
mutastic explain mb2f8ae57 --vocabulary=classic
mutastic next --vocabulary=classic
mutastic run --vocabulary=classic
```

### `--color`

`--color=WHEN`, for [`doctor`](#doctor), [`explain`](#explain), [`next`](#next), [`run`](#run). Colour: auto uses it on a terminal that wants it. One of `auto`, `always`, `never`. Also set by `NO_COLOR` or `FORCE_COLOR`.

```sh
mutastic doctor --color=never
mutastic explain mb2f8ae57 --color=never
mutastic next --color=never
mutastic run --color=never
```

### `--hyperlinks`

`--hyperlinks=WHEN`, for [`explain`](#explain), [`next`](#next), [`run`](#run). File locations as links a terminal can open: auto uses them on a terminal. One of `auto`, `always`, `never`.

```sh
mutastic explain mb2f8ae57 --hyperlinks=never
mutastic next --hyperlinks=never
mutastic run --hyperlinks=never
```

### `--progress`

`--progress=STYLE`, for [`baseline`](#baseline), [`explain`](#explain), [`next`](#next), [`run`](#run), [`verify`](#verify). Progress on stderr: redrawn in place on a terminal, a line every 30 s in logs, CI and agents' runs, or none. One of `auto`, `bar`, `counter`, `none`. Also set by `MUTASTIC_PROGRESS`.

```sh
mutastic baseline --progress=counter
mutastic explain mb2f8ae57 --progress=counter
mutastic next --progress=counter
mutastic run --progress=counter
mutastic verify mb2f8ae57 --progress=counter
```

### `--top`

`--top=N`, for [`next`](#next). How many of the queue next shows, at most one a function and two a file; 1 unless set, at most 25.

```sh
mutastic next --top=5
```

### `--reason`

`--reason=WHY`, for [`ignore`](#ignore). Why the mutant isn't worth a test: every ignore says.

```sh
mutastic ignore mb2f8ae57 --reason="totals are rounded to tens"
```

### `--as`

`--as=KIND`, for [`ignore`](#ignore). What sort of decision it is. One of `equivalent`, `unreachable`, `telemetry`, `deprecated`, `accepted-risk`.

```sh
mutastic ignore mb2f8ae57 --as=unreachable --reason="totals are rounded to tens"
```

### `--remove`

`--remove`, for [`ignore`](#ignore). Take the mutant's ignore, or its proposal, away, so it runs again.

```sh
mutastic ignore --remove mb2f8ae57
```

### `--propose`

`--propose`, for [`ignore`](#ignore). Propose the ignore for a person to accept, rather than make it: a coding agent's way. An equivalent or unreachable mutant's reason says the one case where it differs and why that can't happen.

```sh
mutastic ignore mb2f8ae57 --propose --as=unreachable --reason="Differs only when total is 100. That can't happen because prices end in 9."
```

### `--accept`

`--accept`, for [`ignore`](#ignore). Accept a proposed ignore: it moves into the ignores, as proposed.

```sh
mutastic ignore --accept mb2f8ae57
```

### `--prune`

`--prune`, for [`baseline`](#baseline), [`ignore`](#ignore). Take away every ignore whose line has changed; with baseline, every mutant the tests catch now.

```sh
mutastic baseline --prune
mutastic ignore --prune
```

### `--hook`

`--hook=AGENT`, for [`gate check`](#gate-check), [`gate close`](#gate-close), [`gate open`](#gate-open). Run as the agent's hook: read its input on stdin, and answer as its hooks do. One of `claude`.

```sh
mutastic gate check --hook=claude
mutastic gate close --hook=claude
mutastic gate open --hook=claude
```

### `--tries`

`--tries=N`, for [`gate check`](#gate-check). With --hook, how many times check sends the agent back before it lets it stop and says what's left, from 1 to 100; 3 unless set.

```sh
mutastic gate check --hook=claude --tries=5
```

### `--agents`

`--agents`, for [`init`](#init). Notes for a coding agent's always-loaded instructions, AGENTS.md or CLAUDE.md.

```sh
mutastic init --agents
```

### `--write`

`--write[=FILE]`, for [`init`](#init). Write the notes into DIR's AGENTS.md, or FILE, in place of an older version's; without it they're only printed.

```sh
mutastic init --agents --write=CLAUDE.md
```

### `--edition`

`--edition=EDITION`, for [`baseline`](#baseline), [`doctor`](#doctor), [`explain`](#explain), [`gate check`](#gate-check), [`gate close`](#gate-close), [`gate open`](#gate-open), [`ignore`](#ignore), [`mutants`](#mutants), [`next`](#next), [`run`](#run), [`verify`](#verify). Which edition runs; unless set, the build file in DIR, or the nearest above it: Cargo.toml for rust, pom.xml, build.gradle or settings.gradle for java, Package.swift, an .xcodeproj or an .xcworkspace for swift. One of `rust`, `java`, `swift`.

```sh
mutastic baseline --edition=rust
mutastic doctor --edition=rust
mutastic explain mb2f8ae57 --edition=rust
mutastic gate check --edition=rust
mutastic gate close --edition=rust
mutastic gate open --edition=rust
mutastic ignore mb2f8ae57 --edition=rust
mutastic mutants --edition=rust
mutastic next --edition=rust
mutastic run --edition=rust
mutastic verify mb2f8ae57 --edition=rust
```

## Environment

- `MUTASTIC_FORMAT`: The format when --format isn't given. For a machine or a CI job that always wants the same format, `concise` say. A format mutastic doesn't have is refused, as the option's is.
- `MUTASTIC_AGENT=1`: The agent format, for coding agents; 0 for neither it nor an agent's progress. A coding agent's harness is seen by its own variable (`CLAUDECODE` and the rest), so mutastic answers in the format agents read best, with progress as lines; 1 says so anywhere else. 0 says no agent runs it, where a harness's variable is set but a person reads the output. `--format` and `MUTASTIC_FORMAT` still win.
- `MUTASTIC_VOCABULARY`: plain or classic, when --vocabulary isn't given. `classic` says killed and survived instead of caught and missed. The JSON report and the event stream always use the standard names. Any other value is refused.
- `MUTASTIC_PILLS`: Labels: square (the default), rounded (for a Nerd Font) or off. How labels such as MISSED and PASS are drawn. `rounded` needs a terminal font with Nerd Font glyphs; `off` leaves out the coloured blocks and keeps the words. Any other value is refused.
- `MUTASTIC_ARID=audit`: Run the mutants the arid filters skip, and say what happened. Adds an Arid audit row to the summary: how many of those mutants ran, and how many the tests caught.
- `MUTASTIC_GITHUB=off`: No GitHub Actions annotations or job summary. On GitHub Actions (`GITHUB_ACTIONS=true`), a full run annotates the line of each of its first ten misses and adds a summary to the job's page. `off` leaves them out.
- `MUTASTIC_GATE_BUDGET`: Seconds a hooked gate check may take. 600 unless set: what the agents' plugins' Stop hook allows. The check waits for the count of the task's start only as long as this leaves, and hands over before it runs when its last run took longer.
- `MUTASTIC_GATE_COUNT_WAIT`: Seconds gate check waits for the count of the task's start. 240 unless set. A count not done by then is left, and a pass says the check compared the test attributes in the source only.
- `NO_COLOR`: No colour. Set to anything, it turns colour off, as it does for many tools.
- `FORCE_COLOR`: Colour even off a terminal. Set to anything, it turns colour on where mutastic can't tell a person is reading, such as a CI log that shows colour. It wins over `NO_COLOR`.
- `TERM=dumb`: No colour, unless `FORCE_COLOR` is set, and progress as lines.
- `MUTASTIC_BUILD_ARGS`: Arguments for the build tool, unless the command line gives some. Split at spaces, with quotes around an argument that has some: `--offline --locked`. The tests don't get them, and no command mutastic offers repeats them, so a secret goes here rather than after `--`. It replaces `build:`'s `args:` in `mutastic.yaml`.
- `MUTASTIC_PROGRESS`: auto, bar, counter or none, when --progress isn't given. For a script or a CI job that always wants the same. Any other value is refused.
- `MUTASTIC_TERM_PROGRESS`: true or false: whether the terminal's tab shows the run's progress. Unset, it does in Windows Terminal, ConEmu, Ghostty and WezTerm, which say they draw it. Cargo's `CARGO_TERM_PROGRESS_TERM_INTEGRATION` is read too.
- `MUTASTIC_HEARTBEAT`: Seconds a log may go without a progress line. 30 unless set. Off a terminal, a line with the phase, its counts and its clock is printed whenever this long has passed since the last. A value that isn't a number above 0 is refused.
- `MUTASTIC_HINTS=0`: No hints of what to run next. After a run, the `hint:` lines of the summary and the agent format, and `run-finished`'s `hints`, say what to run next, with every value filled in, only where it applies: `explain` for one miss, `next` for several, and after a run of every mutant that took two minutes or more, the `--since` that checks only your branch's or your uncommitted changes, which a progress note names before a long run too. 0 leaves them all out.
- `CI`: Progress as lines, not redrawn in place. Set to anything but `false` or `0`; as are `TF_BUILD`, `GITHUB_ACTIONS`, `GITLAB_CI`, `BUILDKITE`, `JENKINS_URL`, `TEAMCITY_VERSION` and `CIRCLECI`, since some CI services pretend to be a terminal.
- `CLAUDECODE`: The agent format and progress as lines, for a coding agent. As are `CLAUDE_CODE`, `AI_AGENT`, `GEMINI_CLI`, `CODEX_SANDBOX`, `CODEX_THREAD_ID`, `OPENCODE`, `CURSOR_AGENT`, `COPILOT_AGENT`, `COPILOT_CLI`, `AUGMENT_AGENT` and `JUNIE_DATA`, which coding agents' harnesses set, unless `MUTASTIC_AGENT=0`; `--format` and `MUTASTIC_FORMAT` still win. `REPL_ID` and `GOOSE_PROVIDER`, which can be set where a person types, change only progress.
- `CARGO`: The cargo mutastic runs. Cargo sets it for `cargo mutastic`; `cargo` on the `PATH` otherwise.
- `RUSTC`: The rustc Cargo builds with, as for any Cargo build. The result names its version.
- `MUTASTIC_VERSION`: In a Maven or Gradle project, the Java edition's release to use. Such as `0.5.0`, fetched if it isn't kept. Unset, from 1.0.0 it's the newest release of this mutastic's own major and minor version.
- `MUTASTIC_INCREMENTAL`: 0 to build the mutants without Cargo's incremental compilation. 1 unless set: Cargo's `CARGO_INCREMENTAL` for the build mutastic makes with the mutants in, which keeps the next run's build quick. 0 saves the disk it takes. Unset, it's 0 when the build's rustc wrapper is sccache, which refuses it.
- `MUTASTIC_HOME`: Where the Java edition's releases, and the Swift edition installed, are kept. `~/.mutastic` unless set.
- `MUTASTIC_STDERR_TTY`: Whether stderr is a terminal, 1 or 0, for the Java edition. The JDK can't tell, so `mutastic` sets it when it runs the Java edition, unless it's set already.
- `MUTASTIC_COLUMNS`: The terminal's width, for the Java edition. The JDK can't ask the terminal, so `mutastic` sets it when it runs the Java edition on a terminal, unless it's set already.
- `MUTASTIC_JAVA_ENGINE`: A Java edition's `bin/mutastic` to run instead, such as one built from its source. Nothing is fetched.
- `MUTASTIC_JAVA_RELEASES`: Where the Java edition's releases are downloaded from, for a mirror. GitHub's releases of `mutastic/mutastic` unless set.
- `MUTASTIC_SWIFT_ENGINE`: A Swift edition's mutastic to run in a Swift project, such as one built from its source. Unless set, the Swift edition installed in `~/.mutastic/swift-<version>/`, by `just install` in its checkout or fetched from its releases: the newest of this mutastic's minor version, or else the newest. With none installed, the release for this machine is fetched the first time; with none published, a Swift package or Xcode project is refused.
- `MUTASTIC_SWIFT_RELEASES`: Where the Swift edition's releases are downloaded from, for a mirror. GitHub's releases of `mutastic/mutastic-swift` unless set.
- `MUTASTIC_JAVA_HOME`: The JDK mutastic runs on, 25 or later. Unless set, the newest JDK 25 or later of `JAVA_HOME` and those installed where SDKMAN, asdf, mise, Gradle, IntelliJ, Homebrew, macOS and Linux keep them. Your build and its tests keep the `JAVA_HOME` and `PATH` you gave them.
- `JAVA_HOME`: In a Maven or Gradle project, the JDK the build runs on. `java` on the `PATH` unless set. mutastic leaves it as it is for the build and its tests, and runs on it too when it's the newest JDK 25 or later found.

## Exit codes

- **0**: The score reaches the threshold, or with --fail-on-new no miss is new; for verify, each mutant named is caught, skipped, or crashed where a crash proves nothing; for gate check, the task is done; for next, nothing missed is left but what's proposed for ignoring.
- **1**: The score is below the threshold, or with --fail-on-new a miss is new; for verify, a mutant named is still missed or not covered; for gate check, the task isn't done; for ignore --accept or --remove, the mutant isn't proposed or ignored; for next, something is queued; for baseline, there's one already, or none to prune; for doctor, something is broken.
- **2**: mutastic couldn't run: an unknown option, a word the command doesn't take, not a Cargo package, a workspace's root, an id that isn't a mutant of the package, shares --from-shards can't put together as one run, --fail-on-new with no baseline, a Java or Swift edition that can't start, or no task open for gate check.
- **3**: The tests fail without any mutant: a test fails with no mutant in, so the run stops; or, for run and verify, a test that caught mutants fails on its own, with no mutant in. Its message offers the way past it: leaving the test out, with a reason, under exclude-tests: in mutastic.yaml.
