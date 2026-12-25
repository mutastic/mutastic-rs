# Working on mutastic for Rust

mutastic for Rust is the Rust edition of mutastic, a mutation-testing tool. Read the
[README](README.md) for what it does and [ARCHITECTURE.md](ARCHITECTURE.md) for how it's built.
This file is the conventions the code is held to, and why. Some are enforced by CI; the rest are
judgement, written down so they're designed around rather than met as a failure in review.

Use `just <verb>`: `just --list` shows them. Run `just check` before a pull request; `just ci` is
what CI runs. Call `cargo` directly only when no recipe exists. The words are the same in the Java
edition, so a command learned here works there.

Releases go through the `release` recipes, in [RELEASING.md](RELEASING.md)'s order. An agent may
run `release-prepare`, `release-check`, `release-verify` and `candidate`; `release` pushes the tag
that publishes, and is Brian's alone.

## Build

```sh
just setup        # once per clone: the commit message hook
just tiers        # each test in its tier: cargo xtask tiers (ARCHITECTURE.md, Tests)
just test-unit    # the unit tier; just test-e2e, the end-to-end tier
just check        # the format, every lint as an error, the tiers, and the tests: unit tests, then
                  # mutastic run on the fixtures
just fmt          # format the code
just lint         # the format and every lint, without the tests
just test --test docs  # one test crate, or whatever cargo test takes
just docs-output  # after changing what mutastic prints or takes: the docs' copies; read the diff
just ids          # after adding an operator or a shape: the ids list
just run          # builds mutastic, then runs it on fixtures/pricing; a command and
                  # arguments go after it: just run explain mb2f8ae57
```

`just ci` is what CI runs: the checks, on Linux, and nightly on macOS; a build on the oldest toolchain
`rust-version` names (`just msrv`); and the dependencies checked with cargo-deny (`just audit`,
`deny.toml`). Each CI job calls the recipes, so a job runs here as it runs there.

## Code conventions

Formatting is rustfmt's, with its defaults: that is the spec, not taste.

1. Every warning fails the build. A warning nobody acts on hides the next one.
2. One formatter. Layout is not a conversation.
3. A snippet must stand alone. Code is read without its imports or its file — in a review, a
   chat, an article. Prefer the form that survives being torn out.
4. Limits are set where the code already is, then held. Never lower a floor (a score, a count a
   test expects, a threshold) to make a build pass: fix what moved it.
5. When something grows past what reads well, split it and name the pieces.
6. When you allow a lint, write the reason beside it, not in a config file: `#[expect(lint, reason =
   "…")]`, so one that stops firing says so. Keep `#[allow]` where an `expect` can't hold: in code
   written into a user's crate, and in a module some test crates use and others don't.
7. Name and structure carefully; let the formatter handle whitespace. Identifiers and shape
   change what a reader and a model understand. Indentation changes neither.
8. Boundaries are asserted in tests, not described in comments.
9. A test that skips when its inputs are missing has checked nothing. Let the everyday task
   skip; make CI run one that fails.
10. A line should read as a sentence. Name locals for what they hold.
11. Name what you'd otherwise repeat or imply. A call made three times becomes a local; a long
    iterator chain inside a bigger function becomes a function named for what it returns.
12. Say what the collection is, and keep its order steady. `contains` followed by `insert` means a
    set. Output follows the order of a `BTreeMap` or `BTreeSet`, or an explicit sort, never a
    `HashMap`'s.
13. Name every regex group, including the ones nothing reads back. Never read a group by number.
14. One concern per type.
15. No unsafe code in mutastic itself (`unsafe_code = "forbid"`). Take a dependency, or a process,
    before reaching for it. The one exception is `crates/tastic-terminal`, the C calls for the
    terminal: one operation to an `unsafe` block, each with its `// SAFETY:` comment, in an `ffi`
    module, and the logic over them tested against a fake (see [ARCHITECTURE.md](ARCHITECTURE.md)).
16. Commits follow Conventional Commits and 42/72: `type(scope): subject` in at most 42
    characters, imperative and lower case; a blank line; then a body wrapped at 72 that says why.
    The diff already says what.

    The types are `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore` and
    `revert`, with `!` or a `BREAKING CHANGE:` footer for a breaking change. The scope, optional, is
    the crate area: `engine`, `sites`, `report`, `cli`, `gate`, `java`, `cargo`, `fixtures`, `docs`,
    `ci` or `release`. [Commit messages](CONTRIBUTING.md#commit-messages) has examples from this
    log. `.githooks/commit-msg` checks each message (`just setup` turns it on), and CI checks
    every new commit. Commits before 9 Nov 2026 use the older style and are never reworded.

    A pull request's title becomes its squash merge's subject with " (#<number>)" added, so keep
    it to 44 characters (43 from #100); CI checks it. Merge with `just merge <number>
    [body-file]` (`.githooks/merge-pr`), never `gh pr merge` by hand: it checks the whole
    message, body wrapped at 72, and once CI is green adds the pull request to the merge queue,
    which lands it only if it still passes merged with the latest main. It returns once queued; `--wait` waits for it to
    land (run it in the background, as the queue can take an hour), and prints the commit. The
    queue takes the body from the pull request's description, which merge-pr sets: don't edit
    it after. See [Commit messages](CONTRIBUTING.md#commit-messages).

## mutastic's own rules

- **Output never names other mutation tools.** Cards, help text and events describe operators in
  mutastic's own terms. Comparisons belong in code comments and notes.
- **A command the output offers exists.** The docs test parses every `mutastic` command a page
  shows with `cli::check`, and every id it names must be a mutant of its fixture.
- **A command takes what it declares, and the docs say so.** Every command, option, environment
  variable and exit status is declared once, in `src/commands.rs`. The parser takes an option only
  on the commands it names there, and `docs/commands.json`, which the docs site's page for each
  command is written from, and `docs/reference/commands.md`, the same reference for GitHub, are
  written from the same declarations: the docs test fails while either is stale. The docs site's
  Rust section is published, at the release the docs pin names: link only pages that are live
  there, such as each command's (`https://docs.mutastic.io/rust/reference/run/`), which help links
  to; a page added since the pin returns 404 until it moves. Link anything else in this repository
  (`commands.md#run`).
- **Ids never change.** A mutant's id is a hash of what it is, never its line. A new operator,
  filter or output must not move an existing id: `tests/ids.rs` holds every fixture's mutants to
  `tests/ids/ids.tsv`, and the list only grows.
- **A false catch is worse than a miss.** Anything that can make a mutant look caught when no test
  caught it (a crash near unsafe code, std's own check of an unsafe precondition) is not counted as
  caught, and said so.
- **Unsafe code is left alone by default.** A mutant that can cause undefined behaviour proves
  nothing either way. Mutating more of it is the user's choice, with `--unsafe`.
- **A card says what its mutant does.** People and agents both act on a card's words, so a wrong
  one costs an agent's tokens, or a wrong test, as well as trust. `tests/e2e/truth.rs` writes each
  card's claim into the source and checks it behaves as the mutant does, for every shape in
  `fixtures/truth`: a new shape an operator finds goes in that fixture. The docs test does the same
  for every missed mutant on `fixtures/operators`.
- **The docs show what mutastic prints.** Every output block in `docs/` and the README is a kept
  copy of a real run, in colour in `docs/output/*.ansi` for the docs site and without it on the
  page for GitHub, and every Rust example is a fixture's own code. Change what's printed, then
  write the copies again and read the diff.
- **The words are the Java edition's.** Where both editions say something, say it the same way, so
  the agent plugins and their users read one product. Where Rust needs different words (crashes,
  unviable mutants, unsafe code), say so in `docs/differences-from-java.md`.
- **Keep tests cheap.** Build each fixture once and run it once per test where you can; put many
  claims in one build, as the truth tests do, rather than a build per claim.
- **Check claims against real crates,** not only the fixtures: the bugs that matter are found
  there.
- **The changelog is files until a release.** An entry is `changes/<section>/<slug>.md`, the
  entry exactly as `CHANGELOG.md` will show it ([changes/README.md](changes/README.md)); never edit
  `CHANGELOG.md` outside a `chore(release)` commit. A change that adds mutants to the default set
  moves scores, so it needs a `changes/scoring-changes/` entry, and waits for a minor release. One
  that only drops mutants that could never run, so a score can only rise, is a
  `changes/score-corrections/` entry, and a patch may have it.
