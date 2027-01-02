# Troubleshooting

What to do when a run doesn't go as you expect: a mutant skipped, a run slower than it should be, a
package mutastic won't run, code it doesn't mutate. Each section starts from what you see, shows it
on one of the repository's fixtures where it can, then says what to do. What each exit status
means is on [Environment and exit codes](reference/commands.md#exit-codes).

## Ask mutastic doctor

When you don't know where to start, `mutastic doctor` looks at how a project is set up and at what
its last run said of its tests, and says what to fix, with the command that does it. This is the
pricing fixture after a run held to a threshold above its score:

```sh
mutastic doctor fixtures/pricing
```

<!-- output: troubleshooting/doctor -->
```text
 ! Your tests run this code but miss 1 of the 11 changes made to it  weak-tests
     lib.rs     1 of   11 missed  ━━━━━━━━━━━━━━━━━━━━━━──
     fix  mutastic next fixtures/pricing   the one most worth a test, and the test to write

      From  the run on 1 January, today
    Doctor   PASS  1 to improve · 10 fine
```

It only reads files. It builds nothing, runs no test and changes nothing, so it's quick and safe to
run anywhere. What it can find, by the name each finding ends its first line with:

| Check | What it finds |
|---|---|
| `config-unreadable` | `mutastic.yaml` has a mistake, so every run stops |
| `records-unreadable` | The ignores or proposals in `.mutastic` have a mistake, so every run stops |
| `no-run` | There's no full run on record, so nothing is known of the tests |
| `weak-tests` | Tests run the code and don't notice it change: coverage is high and the score isn't |
| `untested-code` | No test reaches the code at all, and which functions to test first |
| `slow-tests` | A few tests take most of the tests' time: see [A few slow tests](#a-few-slow-tests) |
| `long-run` | A full run takes ten minutes or more: see [A full run that takes too long](#a-full-run-that-takes-too-long) |
| `baseline-caught` | The baseline lists misses your tests catch now, so losing those tests wouldn't count as new |
| `proposals-waiting` | An agent proposed an ignore, and a person has to accept or withdraw it |
| `agent-notes-old` | The notes `mutastic init --agents` wrote are an older version's |
| `agent-notes-unread` | The notes are in `AGENTS.md`, and `CLAUDE.md` doesn't read it |

The first two are broken, and doctor exits with 1 for them. The rest are to improve: doctor says
them and exits with 0, so its advice never fails a build. `weak-tests` and `untested-code` show only
when the last run is below its threshold, as a run that reaches it is as good as you asked for.

A run points you here when doctor can say more than it does: after ten minutes or more with no
quicker run to offer, and when no mutant was missed but the score is low, as no test reaches some of
the code.

A check that doesn't suit a project can be
[skipped, with a reason](reference/configuration.md#skipping-a-doctor-check).

### A few slow tests

mutastic tries each mutant against the tests that reach it, so you pay for a slow test again and
again. `slow-tests` names the tests that take a second or more, and ten times as long as most of the
others, when together they take half of the tests' time. It says nothing where all the
tests take under ten seconds between them, unless the whole run took ten minutes or more.

Even a few seconds add up. In a sample of 24 tests, four waited two and a half seconds each for a
server to start, and the run took 12 minutes. With a server that started at once, it took 16 seconds.
Sharing one slow server between the tests saved nothing, as each mutant's tests start afresh.

Make them faster if you can: look for a sleep, a server started for one test, or a large file read
each time. If a test has to be slow, leave it out of the runs you wait for, and keep it in the full
one:

```sh
mutastic run --since=origin/main --exclude-tests=tests::statement_is_whole
```

A mutant that only that test catches then shows as missed, so go by the full run.

### A full run that takes too long

`long-run` shows when a full run takes ten minutes or more. On each pull request, run only the
mutants on changed lines, with `mutastic run --since=origin/main`, and give the full run a schedule:

| A full run takes | When to run it |
|---|---|
| Under ten minutes | On each merge to main |
| Ten minutes to an hour | Every night |
| Over an hour | Once a week or before a release, [split across CI jobs](concepts/how-a-run-works.md#one-run-across-ci-jobs) |

Keep the full run somewhere. A run of changed lines can't see that a change to a test stopped it
catching mutants elsewhere.

## A mutant is skipped as unviable

A few operators make changes the compiler may reject: a call left out whose result is another type,
arguments swapped whose types differ, a `?` turned into `.unwrap()` where the error type matters.
Each mutant and your code are arms of one `match`, so they must have one type. When one doesn't
compile, the build withdraws it, builds again, and the mutant is skipped as unviable, with the
compiler's error as its reason. It's left out of the score, and you don't need a test for it.

The summary counts them (`1 skipped (1 unviable)`). To see which, and why, use `--format=jsonl`:
each has `"status": "Ignored"`, `"skipKind": "unviable"` and the compiler's error code and message.
This is `.to_lowercase()` left out of `input.trim().to_lowercase()`, which would make a `&str` where
the function returns a `String`:

<!-- output: troubleshooting/unviable-event -->
```text
{
  "schema": "mutastic.events/v1",
  "edition": "rust",
  "reason": "mutant-finished",
  "id": "m4db96a57",
  "fingerprint": "4db96a5721e0ee95",
  "status": "Ignored",
  "operator": "mutastic/omit-call",
  "docs": "https://docs.mutastic.io/rust/operators/arguments/#omit-call",
  "location": {
    "file": "src/arguments.rs",
    "line": 4,
    "column": 17,
    "class": "arguments",
    "method": "username"
  },
  "mutation": {
    "original": ".to_lowercase()",
    "replacement": "",
    "description": "`.to_lowercase()` is left out",
    "applied": {
      "level": "source",
      "text": "input.trim().to_lowercase() -> input.trim()"
    }
  },
  "statusReason": "unviable: doesn't compile (E0308: mismatched types)",
  "skipKind": "unviable",
  "coveredBy": [],
  "testsRun": 0,
  "durationMs": 0
}
```

Unviable mutants cost a round of the build each time some are found, never a test run. If a run
has many, they come from the operators that lean on the compiler, which are in `stronger` and
`extended`. The defaults make changes that compile, but for a `?` turned into `.unwrap()` where the
error has no `Debug` or the type isn't an `Option` or a `Result`, which is rare.

**When the build fails and no mutant explains it,** mutastic stops with the compiler's error:
`the build fails, and not because of a mutant`. Check that `cargo build --tests` passes in the
package as it is. If it does, and mutastic's build still fails, that's a bug in mutastic: please
report it with the error.

## A loop counter takes a long time

A mutant that stops a loop's counter from moving makes the loop run forever. mutastic stops each
such run when it has taken several times as long as its tests do without a mutant, and counts the
mutant as timed out, which counts as caught: the tests did notice, by never finishing. A loop
counter can have several such mutants (`n /= 10` to `n %= 10`, `10` to `1`), and each waits for its
time limit, so a run with many takes noticeably longer. This is a crate whose only function counts
digits, run with `--operators=stronger`:

<!-- from: fixtures/loops/src/lib.rs -->
```rust
pub fn digits(mut n: u64) -> u64 {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}
```

<!-- output: troubleshooting/loops -->
```text
   Mutants  ✓ 16 caught · ✗ 6 missed · ⏱ 5 timed out (27)
  Worst at  digits() 6 ✗
     Build  one build of every mutant, 2 rounds (check and build)
 Test runs  27 (27 without coverage selection)
  Start at  02:20:21
  Duration  10.4s (setup 15ms, build 84ms, coverage 29ms, mutants 10.3s, checking 5ms, reports 4ms)
     Tests  1 on rustc 1.100.0 · 5 workers
   Reports  fixtures/loops/target/mutastic/mutation.json · fixtures/loops/target/mutastic/mutation.html
     Score  77.8%   FAIL  Below the threshold of 80: 6 missed, 0 not covered.
```

Nothing needs fixing: those mutants are caught. If the time matters more than the extra mutants,
run the defaults, which make few of them; `stronger` and `extended` add the constants and the
arithmetic that hang loops.

### How long a mutant's tests may run

The time limit comes from each test's own time: how long it takes with no mutant in. Each test may
take five times that, and a second. A test binary's tests run side by side, as `cargo test` runs
them, so its limit is the longest test's, with the others' shared out between the tests that run at
once, rather than every test's added up; and a run is never stopped before ten seconds. A test that
runs past its own limit stops the run there, once those ten seconds are up: libtest starts a
binary's tests in name order, the next as each finishes, so its results say which are running. Twenty
tests of a second and one fast test, which a mutant makes loop for ever, are stopped after ten
seconds, where their limits added up come to two minutes.

Some tests take far longer in the coverage pass than on their own, as it records every call's whole
numbers: a test that makes millions of calls is run again on its own, without the recording, to
time it. One mutant's tests never run longer than the ceiling: ten minutes, or twenty times the
whole suite's own time when that's longer. A mutant stopped there is timed out, and its card says
so: `its tests ran for the most a mutant's tests may, 10m00s (timeout-ceiling:)`. For a suite
whose mutants need longer, or to stop them sooner, set it in `mutastic.yaml`:

```yaml
timeout-ceiling: 30m
```

## A slow test suite

Each mutant runs only the tests that reach it, and stops at the first that fails, so a run costs
far less than one suite run per mutant. When it's still slow:

- **Look at what's slow in your tests first.** The coverage pass runs every test once, on its own,
  and a mutant's time limit follows its tests' own time (see
  [How long a mutant's tests may run](#how-long-a-mutants-tests-may-run)). A test that sleeps, or
  waits on the network, slows every mutant it reaches.
- **Use more workers** if the machine has the cores: `--workers` sets how many mutants run side by
  side.
- **Run fewer mutants.** `--operators=defaults` is the smallest set, and `--only` runs just the
  mutants you name, such as the ones a card listed.
- **Keep `target/mutastic`.** The copy's build is kept warm between runs; in CI, cache it with the
  rest of `target/`.
- **Split it across CI jobs.** `--shard` runs a share of the mutants in each job, and
  `--from-shards` puts them back together as the whole run: see
  [One run across CI jobs](concepts/how-a-run-works.md#one-run-across-ci-jobs).

A test that starts its own threads still has its work credited to it: mutastic records what each
test reaches by running it alone.

## A workspace

mutastic runs one package at a time. Pointed at a workspace's root, it stops and gives the command
for each member, from where you are:

<!-- output: troubleshooting/workspace -->
```text
mutastic: fixtures/workspace is a workspace's root, and mutastic tests one package at a time.
It has 2 packages. To test one:
  mutastic run fixtures/workspace/billing
  mutastic run fixtures/workspace/shop
```

Run one of them, or `cargo mutastic run` inside the member. A workspace of more than ten packages
is listed by name, with the command to fill in. Anywhere inside a member, such as its `src`,
mutastic runs that member, as Cargo would, and reads its `mutastic.yaml`, ignores and baseline from
the member's directory. A member's package name typed where there's no directory of that name,
`mutastic run shop` with `shop` in `crates/shop`, runs that member, and a note says which
directory it used. A root package that is also the workspace's root runs as itself. Today:

- **Only the package's own tests count.** A test in another member that calls the package's code
  doesn't reach its mutants, so that code may show as not covered. Move or copy such tests into the
  package, or run mutastic on the member whose tests you want to judge.
- **The whole workspace is copied,** so path dependencies on other members build as usual, but
  only the package named is mutated.
- **A proc-macro crate** can't be mutated yet: mutastic says so and stops.

## mutastic says there's no directory, or no project

A directory mutastic is pointed at is checked before anything runs there. One that isn't there is
named as you typed it, with where mutastic looked. A package or directory whose name is close to it
is offered, never run, and the message ends in the command to run instead:

<!-- output: troubleshooting/no-directory -->
```text
mutastic: there's no directory fixtures/workspace/shpo in /home/you/project.
There's a package called shop, in fixtures/workspace/shop. To test it:
  mutastic run fixtures/workspace/shop
```

With no build file in the directory or any above it, `Cargo.toml` for Rust or `pom.xml`,
`build.gradle(.kts)` or `settings.gradle(.kts)` for Java, there's no project to test. Go to your
project, or name its directory. mutastic's options are all long ones, as `--format=full`: a word
such as `-v` is an option it doesn't have, and `mutastic run --help` lists run's. When there's no
`cargo` to run, mutastic says where it looked: the `CARGO` variable, when it's set, or the PATH.

## A word mutastic doesn't take

A command, option or value mutastic doesn't have is never guessed at and run. When one it has is
close, the error says so and ends in your line again with only that word changed:

<!-- output: troubleshooting/mistyped -->
```text
mutastic: run has no option --formt. There's one called --format.
  mutastic run fixtures/pricing --format=agent
```

With nothing close, it gives the command's usage, and `mutastic run --help` for its options. A
`mutastic.yaml`, a rules file and `.mutastic/ignores.yaml` are read the same way: an error names
the file and its line, and what that line could hold.

## Test code isn't mutated

mutastic never mutates your tests, only the code they test. Test code is known by its attributes:

- a function marked `#[test]`, or a test attribute from a crate, such as `#[tokio::test]`,
  `#[rstest]` or `#[test_case(..)]`, and `#[bench]`;
- anything under a `cfg` that needs `test`: `#[cfg(test)]`, and combinations that hold only when
  testing, such as `#[cfg(all(test, unix))]`, or also when testing, such as
  `#[cfg(any(test, feature = "fuzzing"))]`.

`#[cfg(not(test))]` code is yours, and is mutated. Integration tests in `tests/`, examples and
benches aren't crate roots of your library or binaries, so nothing in them is mutated either. In the
unsafety fixture, neither of these is mutated:

<!-- from: fixtures/unsafety/src/lib.rs -->
```rust
/// Test code by its `cfg`, however it's combined.
#[cfg(all(test, unix))]
mod unix_tests {
    pub fn helper(x: u32) -> u32 {
        x + 1
    }

    #[test]
    fn helps() {
        assert_eq!(helper(1), 2);
    }
}

#[cfg(any(test, feature = "fuzzing"))]
pub fn test_helper(x: u32) -> u32 {
    x * 2
}
```

## Code behind other `cfg`s

mutastic builds what Cargo builds by default, on your machine: the default features, for the
platform you're on. Code under a `cfg` that's off, such as `#[cfg(windows)]` on macOS, or a feature
that isn't on by default, isn't in that build, so no test could reach a mutant there. mutastic
doesn't make those mutants: the summary counts them by the `cfg` that's off, and they're out of the
score. This crate has a function for each platform and one behind a feature that isn't on by
default:

<!-- from: fixtures/platforms/src/lib.rs -->
```rust
/// Whether a path starts at a drive, on Windows.
#[cfg(windows)]
pub fn is_absolute(path: &str) -> bool {
    path.len() > 2 && path.as_bytes()[1] == b':'
}
```

<!-- output: troubleshooting/platforms -->
```text
   Mutants  ✓ 9 caught (9)
     Build  one build of every mutant, 2 rounds (check and build)
 Test runs  9 (18 without coverage selection)
  Start at  18:54:37
  Duration  66ms (setup 20ms, build 18ms, coverage 2ms, mutants 6ms, reports 1ms)
     Tests  2 on rustc 1.99.1 · 4 workers
   Reports  fixtures/platforms/target/mutastic/mutation.json · fixtures/platforms/target/mutastic/mutation.html
  Left out  not built here: `cfg(feature = "simd")` (2), `cfg(windows)` (15)
     Score  100.0%   PASS  Every mutant was caught.
```

What's off is what the build left out. As mutastic's build compiles your package, it asks the same
rustc which `cfg`s that compile has (`rustc --print cfg`, with the target and every `--cfg` it was
given: the features Cargo turned on, what your build script printed with `cargo::rustc-cfg`, and
what `RUSTFLAGS` and `.cargo/config.toml` add), and judges each `cfg` as rustc does: a name nothing
set is off. So code under `cfg(docsrs)`, `cfg(loom)`, or a build script's `cfg` it didn't set, isn't
built here, and code under `cfg(not(..))` of them is. `debug_assertions` is on, because mutastic's
build turns it on, and `cfg(test)` code is test code.

Until a build has said, as on the first run, the platform's settings come from `rustc --print cfg`
for the target Cargo builds for (`CARGO_BUILD_TARGET`, and the flags in `RUSTFLAGS`) and the
features from your `Cargo.toml` (the default ones, and what they turn on), and a `cfg` that only a
build script or flags could set counts as built. Once the build has said, and it left out code
that was mutated, the mutants are found again with what it said, and built again, before any test
runs.

To judge the tests of code for another platform, run mutastic on that platform. For a feature,
turn it on for the run: `mutastic run -- --features simd`. See
[Arguments for Cargo](reference/configuration.md#arguments-for-cargo).

## Const code has no mutants

mutastic switches each mutant on while your tests run, and const code is worked out when the crate
compiles, before then. So a `const fn`'s body, a `const` or `static` value, a const block, a const
argument, an enum's discriminant and an array's length get no mutants. The summary counts the
mutants they'd have had, by the item they're in, under `Left out`, and they're out of the score:

<!-- from: fixtures/const-code/src/lib.rs -->
```rust
/// The most items an order may hold.
pub const LIMIT: u32 = 2 + 3;

/// The items a full box holds.
pub static BOX: u32 = LIMIT * 2;

/// The id after `id`.
pub const fn next_id(id: u32) -> u32 {
    id + 1
}
```

<!-- output: troubleshooting/const-code -->
```text
   Mutants  ✓ 3 caught · 2 skipped (2 twin) (5)
     Build  one build of every mutant, 2 rounds (check and build)
 Test runs  3 (6 without coverage selection)
  Start at  13:44:32
  Duration  1.1s (setup 404ms, build 593ms, coverage 43ms, mutants 15ms, reports 1ms)
     Tests  2 on rustc 1.100.0 · 4 workers
   Reports  fixtures/const-code/target/mutastic/mutation.json · fixtures/const-code/target/mutastic/mutation.html
  Left out  not mutated: const (9), in `next_id` (2), `BOX` (1), `Batch` (1), `LIMIT` (1), `Size` (1) and 3 more; const code is worked out when the crate compiles, so a run can't switch it
     Score  100.0%   PASS  Every mutant was caught.
```

A score that leaves out much const code says less about your tests than it seems to: a mistake in
`LIMIT` or `next_id` is as real as one anywhere else, and the run can't tell you whether a test
would notice it. Where a value needn't be worked out while compiling, a plain `fn` is mutated as
any other.

## mutastic finds no JDK 25 for the Java edition

In a Maven or Gradle project, the Java edition runs on JDK 25 or later, and your build needn't.
mutastic looks in `MUTASTIC_JAVA_HOME`, `JAVA_HOME`, and where JDKs are installed, and says where
it looked when none is 25 or later. Install a JDK 25, or point mutastic at one you have, and leave
`JAVA_HOME` where your build wants it:

```sh
export MUTASTIC_JAVA_HOME=/path/to/jdk-25
```

A build whose Gradle can't run on its JDK, or tests whose Mockito can't mock on it, are the Java
edition's to explain: see its [troubleshooting](https://docs.mutastic.io/guides/troubleshooting/).

## The package doesn't build

mutastic builds a copy of the package with its mutants in. When that build fails and no mutant is to
blame, mutastic checks the package as you wrote it, and names each error where it is in your files,
with the command that shows them in full:

<!-- output: troubleshooting/broken -->
```text
mutastic: pricing doesn't build, before any mutant is in it.
The error is in src/lib.rs, line 27: cannot divide `u32` by `&str`.
To see it in full:
  cargo test --no-run --manifest-path fixtures/pricing/Cargo.toml -p pricing
```

If your package builds and only mutastic's copy doesn't, that's a bug in mutastic, and it says so,
with the copy's first error to report.

## sccache as the compiler wrapper

sccache refuses every compile while Cargo's incremental compilation is on, and mutastic builds the
mutants incrementally so the next run's build is quick. So when sccache is the build's rustc
wrapper, by `RUSTC_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER` or `build.rustc-wrapper` in a Cargo
config file, mutastic builds without it, and the run ends with a note on stderr saying so:
`note: the mutants were built without incremental compilation, which sccache, the RUSTC_WRAPPER,
refuses: …`. sccache still caches your dependencies. `MUTASTIC_INCREMENTAL` set chooses instead:
0 builds the same way without the note, and 1 builds incrementally, which sccache accepts only with
its own `SCCACHE_ALLOW_INCREMENTAL` set.

## Coverage tools in the same shell

In a shell `cargo llvm-cov show-env` set up, mutastic's build and test runs leave the coverage
instrumentation out: cargo-llvm-cov's wrapper (your own wrapper, if it ran one, is used instead),
`-C instrument-coverage` in rustflags, and `LLVM_PROFILE_FILE`. mutastic records what each test
reaches itself, so nothing is lost, and no profile of a mutated binary lands beside yours.

## A test fails before any mutant

mutastic runs every test once, alone, before any mutant, and every test has to pass. One that
fails runs again on its own; one that fails every time stops the run, with how it failed, where its
output is, and the command that runs it alone:

<!-- output: troubleshooting/red -->
```text
mutastic: tests::shipping_is_free_from_the_threshold fails without any mutant, so mutastic can't judge one.
It panicked: assertion `left == right` failed: left: 5, right: 4
mutastic runs each test alone: a test that passes with the others, but fails alone, leans on one of them.
To run without it until it's fixed, list it under exclude-tests: in mutastic.yaml with a reason, or for this run add --exclude-tests=tests::shipping_is_free_from_the_threshold
Its output is in fixtures/pricing/target/mutastic/tests.log. To run it alone:
  cargo test --manifest-path fixtures/pricing/Cargo.toml -p pricing --lib -- --exact tests::shipping_is_free_from_the_threshold
```

The run exits with status 3, and its last line is the way past the test while it's fixed: list it
under `exclude-tests:` in `mutastic.yaml` with a reason, which every run then leaves out and the
summary names with that reason, or give `--exclude-tests` for this run alone. See [Leaving a test
out](reference/configuration.md#leaving-a-test-out). Stopping stays the default: no test is ever
left out on its own.

A test that passes in `cargo test` but fails here usually depends on another test having run
first, or on running in parallel with others: mutastic runs each one alone, in a process of its
own. Make it stand alone.

Each test process also gets an empty temporary directory of its own, deleted when it ends. A test
that counts on finding something already in `std::env::temp_dir()`, such as a file another test
or an earlier run left there, won't find it: make the test write what it reads. A file it writes
to a fixed path elsewhere, in the project or `target/`, is beyond mutastic's reach, so clean that
up in the test.

## No tests

A package with no tests has nothing to catch a mutant: every one is not covered, and the run says
`Found no tests` in place of a score below the threshold. mutastic runs what `cargo test` runs:
`#[test]` functions in the package's library, binaries and `tests/`. Doc tests don't count; see
[Doc tests](#doc-tests).

A package whose tests are all `#[ignore]`d is another matter: it has tests, and none ran. mutastic
stops with `no test ran in …`, and says how many are `#[ignore]`d. So is one whose tests all pass
and reach none of the code with mutants, in a run of every mutant: `… ran and passed in …, but none
of them reached any of the … functions with mutants`. In both a score would be 0% and say nothing,
so there is none: see [`no-tests`](reference/errors.md#no-tests) and
[`nothing-covered`](reference/errors.md#nothing-covered).

## A test is flaky

A test that failed, then passed when run again, is left out of the run: `! flaky: … failed, then
passed when run again; left out of this run`. Its catches don't count, so code only it reaches
shows as not covered. When mutastic sees what varies, it says: `it reaches SystemTime::now` (the
code the test runs) or `its own code reaches Instant::now` (the test itself). Making that the same
every run, with a seed or a fixed clock through the code's own seam, is usually the fix. Don't
remove the test, turn it off or loosen what it checks to get a run through. When every test that
ran is flaky, none is left to judge a mutant by: the run stops with exit status 3, naming each and
what it failed with, as [`red-baseline`](reference/errors.md#red-baseline).

A test that takes about 5 minutes isn't flaky, but it can be stopped in one run and pass in the next,
as that's the most time the coverage pass gives a test. It's left out too, and named for what it is:
`! too slow: … was stopped after 5m00s, the most a test gets, then passed in 4m30s when run again`.
Make it faster or split it in two, and it counts.

A test that caught mutants, then failed when run again on its own with no mutant in, once the
mutants had run, is flaky too: `! flaky: … passes among the others but fails on its own, with no
mutant in`. It counts on something the run left behind, most often a file it writes and never
removes. Its catches don't count, every mutant it reached ran again without it, and the run fails
with exit status 3 until it passes on its own. Make it set up what it needs, in a file or directory
of its own, and clean up what it leaves. See [Results](concepts/results.md#a-test-that-fails-on-its-own).
When it fails only for a file the run's tests left or changed in the directory they run in, and
passes without that file or with your project's own back in its place, it's named `! left files: …` instead, and the run doesn't fail
for it, though its catches still don't count.

A test can also fail against a mutant for a reason of its own, and so look as if it caught it.
`--confirm-catches` runs each catching test again, on its own against the same mutant: a catch that
doesn't repeat doesn't count, the other tests that reach the mutant decide, and the test is named
as `! likely flaky: …; its catch of … didn't repeat when run again`. It costs one more test run
for each catch.

For a test that can't run reliably here at all, one with a race or a fixed port, `exclude-tests:`
in `mutastic.yaml` leaves it out of every run, with its reason, and `--exclude-tests=TEST` of one:
by its name as a run shows it, `--exclude-tests=pricing::big_orders_get_ten_percent_off`, or every
test in a module by the module's path, `--exclude-tests=tests`. Give it again, or split names with
commas, for more than one. The summary's `Left out` row names each, with its reason, and code only
those tests reach shows as not covered. A name no test has leaves nothing out, so check the `Tests` row's count.

## Tables of cases and property tests

**Each case is a test of its own.** An rstest `#[case]`, a test-case row and each cell of a
`#[values]` matrix runs, covers and catches as the test libtest lists:
`rstest_tests::discounts::case_2_at_the_edge`, `rows::multiplies::test_case_1_one_by_one`,
`rstest_tests::multiplying_by_one_keeps_it::a_1_2::b_1_1`. The number in a name is the row's place,
so a row put in above another renames it. Name your cases, `#[case::at_the_edge(100, 10)]` or
`#[test_case(1, 1, 1 ; "one by one")]`, and a card says which row caught a mutant, or reached it and
didn't. The gate counts the tests the same way: taking a row away is taking a test away.

**A loop over rows is one test.** A `#[test]` that loops over a table of rows is one test to
mutastic, however many rows it has, and a card can't say which row failed. Put the row in the
assertion's message, `assert_eq!(subtract(a, b), difference, "subtract({a}, {b})")`, so the test's
own output does.

**Keep `--exact`.** Every command mutastic offers runs a test by its whole name with `--exact`.
Without it, `case_1` is a filter that also runs `case_10` and `case_11`.

**A property test draws the same cases every run.** A property draws its inputs at random, so
drawn afresh, a mutant only some inputs catch would be caught in one run and missed in the next,
and the flaky check would take a property that fails for a rare input for a flaky test. mutastic
sets `PROPTEST_RNG_SEED` to `0` for the tests it runs, unless you've set it yourself, so a proptest
property that fails for some cases fails in every run or in none. `run-started` records the seed in
`propertyTests`. To try other cases, set `PROPTEST_RNG_SEED` before you run mutastic; to see a
property fail as mutastic saw it, run its command with `PROPTEST_RNG_SEED=0` set. mutastic turns
proptest's saved failures off and doesn't copy `proptest-regressions/`: the cases you've saved
there aren't replayed in its runs, and nothing is written to your tree. A property passes a
function many values, so a card's `inputs seen` shows the smallest and largest few and how many,
and the test it suggests tries small numbers first.

**A card names the input that caught a mutant.** When a property catches a mutant, a card says
which input it failed on, ``caught by props::reverses_twice with `xs = [0]` ``, and the
`mutant-finished` event has it as `caughtInput`, as does `mutation.json`. mutastic reads it from
proptest's `minimal failing input:`, quickcheck's `Arguments: (…)` and bolero's `Input:`; arbtest
prints only a seed, so its catches name none. Every framework shrinks in every run: a test can
check what a failure shrank to, and with shrinking off such a test would fail whatever the code
does, so mutastic never turns it off, and turns proptastic's on. The input is the one your shrinking leaves, the
smallest proptest finds unless you set `PROPTEST_MAX_SHRINK_ITERS`, cut to 300 characters, in a
run of every mutant and with `run --only`, `verify` or `explain` alike. No run shrinks it again.
proptastic shrinks only to inputs that fail the same way, so the input can look large: an `a + b`
changed to `a * b` and caught through `attempt to multiply with overflow` names an input that
still overflows, such as `5, 3689348814741910323`, not `0, 0`, which fails the property's
assertion instead.

**proptastic is seeded and read the same way.** proptastic takes its seed and where it writes from
the environment, so mutastic sets both and you set nothing. It finds proptastic
in the package's `Cargo.lock`, whether the package depends on it or on a crate of its own that
wraps it, and gives every test process `PROPTASTIC_SEED`, the run's seed as proptastic reads seeds,
`0x0`, unless you've set it: yours, `0x` and hex digits, is passed on as it is, and one proptastic
can't read fails the tests with proptastic's own error. `PROPTASTIC_EVENTS`, `PROPTASTIC_REPLAY`
and `PROPTASTIC_CORPUS` are off for every test process, so nothing is written to your tree and two
runs of the same code draw the same inputs, and `PROPTASTIC_COLOR=never` keeps its report plain.
Every test process runs proptastic's `local` profile, whatever your shell or CI sets, so a nightly
profile, a budget or a looser certainty doesn't change which mutants are caught:
`PROPTASTIC_PROFILE=local`, with `PROPTASTIC_TRIES`, `PROPTASTIC_BUDGET` and `PROPTASTIC_CERTAINTY`
blank, which proptastic reads as unset, and `PROPTASTIC_SHRINK=true`. `PROPTASTIC_REDRAWS=0` skips
the check of which values mattered, which only adds to a failure's report. The card's input comes from the counterexample line
under proptastic's header for that test, or, when the value is wide, the stacked lines below it,
joined onto one.

**Some frameworks can't be seeded.** proptest reads `PROPTEST_RNG_SEED` from 1.7.0 on; an older
one seeds each test from the system and only warns about the variable, so `cargo update -p
proptest` to a later 1.x is what pins it. quickcheck seeds itself from the system in every run, with
no variable to set it, and arbtest's `ARBTEST_SEED` and bolero's `BOLERO_RANDOM_SEED` replay a
single case rather than seed the search, so mutastic leaves them as they are. A run of a package that uses
them ends with a note on stderr, `note: property tests in quickcheck run with their own seeds,
which mutastic can't set: …` (`proptest 1.6.0` for an old proptest), and `run-started`'s
`propertyTests` lists them as `unseeded`: a
mutant only a few of their inputs catch can be caught in one run and missed in the next. To keep
such a mutant's result steady, check its edge in a test of its own.

**A crash is not a check.** A `#[values]` matrix whose rows multiply by 0 catches `*` becoming `/`
by dividing by zero: the mutant counts as caught, with `panic: attempt to divide by zero`, though no
row checks a product. Leave 0 out of a matrix that isn't about it, as the cases fixture does.

## A kept id names another line, or nothing

A mutant's id comes from what it is and its place in its function, counted from the top among
identical changes, not from its line. So lines added or removed above it never move it. But when a
function has the same line more than once, four `i = i + 1;` say, deleting one of them moves the
ones below it up the count: each takes the ids of the one that was above it, and the last one's ids
are gone. An id kept in a script, a baseline or an ignore then names the next identical line, or
nothing, and `verify` says so for an id that's gone.

This is by design: an id that followed line numbers would change whenever anything above it moved.
After deleting one of several identical lines, run again to see their ids as they are now. See
[Mutant ids](concepts/ids.md#what-changes-an-id).

## Doc tests

Doc tests don't run under mutastic: it runs your test binaries, and rustdoc builds doc tests apart.
Code only a doc test calls shows as not covered. If that code matters, give it a unit test too.
