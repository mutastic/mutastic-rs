# Rust tools with mutastic (RV3)

Which common Rust build and test tools work with mutastic's Rust edition, what each costs or saves
on a run, and where not supporting one is the right choice. Run on 7 December 2026 with mutastic
1.5.0, the release build of `main` at a478286 (#298). The same soak for proptastic's Rust edition
is `spikes/rust-tools.md` in proptastic-rs.

## Machine and versions

- AMD Ryzen 9 9950X3D, 32 threads, 31 GB, Linux 6.18 under WSL2, ext4 home, `/tmp` a 16 GB tmpfs
  (so `TMPDIR` and `MUTASTIC_RS_TEST_SCRATCH` pointed at disk).
- Every measured run was pinned with `taskset -c 0-15` and `CARGO_BUILD_JOBS=16`: logical CPUs
  0–15 are physical cores 0–7 with both threads. Other agents built on CPUs 16–31, so the 1-minute
  load average ran from 5 to 30; the tables give its median. Pass/fail checks that needed no timing
  ran on 16–31 at `nice 19`.
- Each timing is the median of three runs with the lowest and highest beside it, unless `n` says
  otherwise. Peak memory is `/usr/bin/time -v`'s maximum resident set: the largest single
  process, a rustc in a cold run and mutastic itself in a warm one.
- Rust 1.99.1 (stable) for the crates, nightly 1.102.0 (3ef0c22cd) for Cranelift. sccache 0.19.0,
  mold 3.0.0, rustc's own rust-lld (LLD 23.1.5, the default linker on x86_64 Linux since 1.90),
  cargo-llvm-cov 0.9.1, cargo-mutants 27.1.0, Nix 2.35.3 with crane 5b11710 and rust-overlay
  3634862.

## What ran

`mutastic run --format=jsonl --threshold=0` on a fresh copy of each crate: **cold** with no
`target`, then **warm**, the same command again on the same copy, which reuses the build. The
phases' times come from the `phase-finished` events: build, coverage (every test once, recording
what it reaches) and mutants; ms/mutant is the mutants phase over the mutants that ran.

| Crate | Tag | Lines of Rust | Mutants | Tests | Why |
|---|---|---|---|---|---|
| `semver` | 1.0.28 | 3,125 | 514 (419 run) | 34 | the corpus's smallest, from the 23 Nov survey |
| `httparse` | v1.10.1 | 8,234 | 156 (110 run) | 363 | SIMD, a build script setting cfgs, many fast tests |
| `semver` with properties | 1.0.28 + RV1's `tests/properties.rs` | 3,252 | 514 (419 run) | 41 | the crate both mutation tools ran on |
| `winnow` | v1.0.5 | 48,700 (40,366 in `src`) | 1,322 (657–662 run) | 313 | the large one: well known, parser combinators under `toml` |

## Issues

- **#305: `RUSTC_WRAPPER=sccache mutastic run` fails before it builds.** mutastic sets
  `CARGO_INCREMENTAL=1` for its build (`MUTASTIC_INCREMENTAL`, 1 unless set), and sccache refuses
  any compile while it's set. `MUTASTIC_INCREMENTAL=0` works around it. Being fixed for 1.5.1.
- **#306: under `cargo llvm-cov show-env`, every test process leaves a `.profraw`** in the user's
  `target` (645 files, 12 MB on semver), and the copy is built instrumented for nothing. A later
  `cargo llvm-cov report` gives the same totals, so the coverage isn't skewed. Minor.
- **Not a bug: Cranelift moves four mutants from crashed to caught** (below). mutastic classifies
  each run as its rules say; the undefined behaviour itself differs by backend.

## Timings

Wall time is the whole `mutastic run`; the phases are mutastic's own. Load is the median 1-minute
load average at the start of each run (the machine's other half was busy throughout).

### semver 1.0.28 (514 mutants, 419 run)

| Configuration | Cold wall s | Cold build s | Warm wall s | Mutants s | ms/mutant | Peak MB (cold) | Load | Score |
|---|---|---|---|---|---|---|---|---|
| default (4 workers) | 18.4 (18.2–19.0) | 7.6 (7.4–8.2) | 10.8 (10.8–10.9) | 10.4 | 25 | 416 | 8 | 85.4 |
| `--workers=8` | 19.1 (18.2–19.6) | 8.5 (7.6–9.0) | 10.7 (10.7–10.8) | 10.3 | 24 | 416 | 8 | 85.4 |
| `--workers=16` | 19.3 (19.3–20.1) | 8.8 (8.7–9.5) | 10.6 (10.6–10.6) | 10.2 | 24 | 415 | 9 | 85.4 |
| mold by `RUSTFLAGS` | 19.7 (19.1–25.2) | 8.9 (8.3–14.3) | 10.9 (10.9–10.9) | 10.4 | 25 | 420 | 10 | 85.4 |
| mold by `.cargo/config.toml` | 20.5 (20.1–22.0) | 9.7 (9.3–11.1) | 10.9 (10.9–11.1) | 10.5 | 25 | 416 | 11 | 85.4 |
| `MUTASTIC_INCREMENTAL=0` | 18.5 (18.4–18.7) | 7.7 (7.6–7.9) | 10.9 (10.8–10.9) | 10.4 | 25 | 416 | 23, noisy | 85.4 |
| sccache, empty cache (`MUTASTIC_INCREMENTAL=0`) | 20.2 (19.6–21.2) | 9.4 (8.9–10.3) | 10.9 (10.8–11.0) | 10.4 | 25 | 272 | 10 | 85.4 |
| sccache, warm cache (`MUTASTIC_INCREMENTAL=0`) | **13.5** (13.5–13.6) | **2.7** (2.7–2.8) | 10.8 (10.8–10.8) | 10.4 | 25 | 271 | 7 | 85.4 |
| sccache, default incremental | **fails** (#305) | | | | | | | |
| `CARGO_TARGET_DIR` | 22.7 (22.5–22.9) | 11.7 (11.4–12.0) | 11.3 (11.0–11.5) | 10.5 | 25 | 415 | 18, noisy | 85.4 |
| `CARGO_BUILD_TARGET` (host), n=1 | 22.7 | 11.6 | 11.0 | 10.6 | 25 | 415 | 21, noisy | 85.4 |
| Cranelift for the crate, LLVM for deps (nightly), n=1 | 22.9 | 11.8 | 11.4 | 10.6 | 25 | 423 | 21, noisy | **85.5** |

Cache hit rates: an empty cache, 0 of 78 cacheable compiles (111 requests, 32 not cacheable: the
crate's own, a build script, the link); a warm one, 78 of 78.

The mutants phase is 10.2–10.6 s in every row because one mutant times out, and a time limit is
never under 10 s (`limits::FLOOR`): the other 418 mutants take 4.2 s of test time between them.
So on semver the workers can't help: the run waits on the one timeout.

### httparse v1.10.1 (156 mutants, 110 run, 363 tests)

| Configuration | Cold wall s | Build s | Coverage s | Mutants s | Warm wall s | ms/mutant | Peak MB | Load | Score |
|---|---|---|---|---|---|---|---|---|---|
| default (4 workers) | 147.6 (119.0–151.9) | 10.2 | 48.0 (39.3–49.8) | 75.7 (60.8–78.5) | 130.3 (117.9–132.0) | 688 | 401 | 12 | 51.8 |
| `--workers=8` | **112.7** (110.0–115.2) | 9.7 | 47.6 (44.0–51.5) | **42.9** (40.5–44.7) | **104.2** (98.2–104.6) | 390 | 401 | 12 | 51.8 |
| mold by `RUSTFLAGS` | 139.3 (137.7–149.3) | 10.1 | 47.0 | 75.1 | 126.2 | 682 | 401 | 9 | 51.8 |

One test, `tests::test_all_utf8_char_in_paths`, takes 10.1 s alone where the other 362 take 52 ms
or less (nextest): it is most of the coverage pass, which runs every test once with the sites
recording, and it covers many of the mutants, so it is most of each of their runs too.

### semver with properties (RV1's `tests/properties.rs`, the planted failure ignored)

| Tool | Runs | Wall s | Build | Tests | Mutants | Caught | Missed | Timed out | Not run | Kill rate |
|---|---|---|---|---|---|---|---|---|---|---|
| mutastic, 4 workers, cold | 3 | 44.9 (41.5–44.9) | 10.7 s once | coverage 1.6 s, mutants 30.6 s | 514 | 361 | 45 + 16 not covered | 2 | 79 skipped as equivalent, 11 crashes near unsafe code (out of the score) | 85.6% |
| mutastic, 4 workers, warm | 3 | 32.8 (32.1–34.7) | 0.1 s | 30.9 s | | | | | | 85.6% |
| mutastic, 8 workers | 1 cold, 1 warm | 29.8, 19.1 | 10.2 s | 17.9 s | | | | | | 85.6% |
| cargo-mutants, `--jobs 4` | 3 | 167.9 (165.9–177.3) | 246–265 s summed over mutants | 368–393 s summed | 365 | 266 | 61 | 6 | 32 unviable | 81.7% |
| cargo-mutants, `--jobs 8` | 1 | 130.5 | 481 s summed | 462 s summed | 365 | 266 | 61 | 6 | 32 unviable | 81.7% |

Kill rate is caught (timeouts counted caught) over all mutants that ran, a mutant no test reaches
counted as missed; the two tools make different mutants (mutastic 514, cargo-mutants 365), so the
rates measure different sets, and only the time is like for like. Per mutant: mutastic 73 ms
(warm, 4 workers) against cargo-mutants' 460 ms of wall time each (167.9 s over 365), most of it a
build per mutant. Peak memory: mutastic 501 MB (a rustc, cold) and 31 MB warm; cargo-mutants 570
MB. Between mutastic's runs one mutant moved between caught and timed out (360 or 361 caught): a
property draws from a seed per run, so a mutant only a rare draw reaches can go either way.

### winnow v1.0.5 (1322 mutants, 657–662 run, 313 tests)

| Configuration | Cold wall s | Cold build s | Warm wall s | Warm build s | Mutants s | ms/mutant | Peak MB | Load | Score |
|---|---|---|---|---|---|---|---|---|---|
| default (4 workers) | 33.8 (31.4–33.9) | 21.0 (18.7–21.1) | 18.0 (17.4–27.6) | 4.8 (4.8–5.2) | 11.7 (11.6–11.8) | 18 | 3,882 | 10 | 41.4–41.8 |
| `--workers=8` | 31.8 (31.6–32.6) | 20.2 (20.0–21.0) | 15.6 (15.6–15.8) | 4.1 (4.0–4.2) | 10.7 (10.7–10.7) | 16 | 3,826 | 13 | 41.5–41.8 |

The build is five rounds every time, warm too: 75 mutants don't compile and are withdrawn, and a
warm run finds and withdraws them again (4.8 s). Peak memory is rustc on the copy with every
mutant in it, 3.8 GB. The mutants phase is
again two 10 s floors (4 mutants time out), so more workers save only a second. 515 or 520 mutants
are not covered depending on the run, and the score moves with it: winnow's proptest properties
draw from their own seeds, which mutastic says on every run. (Its low score is the survey's: most
of winnow's behaviour is checked by doctests, which mutastic doesn't run.)

## Pass or fail

| Tool | Result | Notes |
|---|---|---|
| sccache (`RUSTC_WRAPPER=sccache`) | **fail** (#305) | `mutastic run` stops before building: sccache refuses `CARGO_INCREMENTAL=1`, which mutastic sets for its build. `MUTASTIC_INCREMENTAL=0` works around it |
| sccache with `MUTASTIC_INCREMENTAL=0` | pass | sccache wraps mutastic's `RUSTC_WORKSPACE_WRAPPER`; same score |
| mold, by `RUSTFLAGS` or `[target.…] rustflags` | pass | mutastic adds its flags through the workspace wrapper, so the user's `RUSTFLAGS` stay theirs |
| system lld, GNU ld | not run on mutastic | rustc's rust-lld is the default; proptastic's table has the three linkers |
| `CARGO_TARGET_DIR` (one shared directory) | pass | the build and the reports go to `$CARGO_TARGET_DIR/mutastic` |
| `CARGO_BUILD_TARGET` (the host's triple) | pass | |
| `mutastic run -- --target <triple>` | refused, by design | "--target can't be passed to Cargo: mutastic runs the tests itself: CARGO_BUILD_TARGET chooses the target" |
| `CARGO_BUILD_TARGET=aarch64-unknown-linux-gnu` (no cross linker) | fails in the build, as cargo would | cross: see Unsupported |
| Cranelift, dependencies on LLVM | pass, different score | see below |
| `-D warnings` in `RUSTFLAGS`, `[lints]` denying warnings, `missing_docs`, `unreachable_pub`, `unused_results`, clippy pedantic, and `#![forbid(unsafe_code)]` | pass | the switches mutastic writes into the copy trip none of them |
| cargo-llvm-cov `show-env` in the environment | pass, messy (#306) | each test process mutastic starts writes a `.profraw` into the user's `target`: 645 files, 12 MB on semver; a later `cargo llvm-cov report` is unchanged |
| Nix crane, building mutastic | pass | `cargo-mutastic` builds; mutastic-core's unit tests need `git` in `nativeCheckInputs` (`gate::tests` runs it); the crane-built binary gives the same score on semver |
| profile through `CARGO_PROFILE_DEV_*` (`debug=0`) | no effect to measure | mutastic builds with its own `mutastic` profile |
| `CARGO_INCREMENTAL=0` | no effect | mutastic sets `CARGO_INCREMENTAL` from `MUTASTIC_INCREMENTAL` |
| cargo-hack, miri, cross, nextest, rust-analyzer | not applicable | see Unsupported |

**Cranelift.** With `codegen-backend = "cranelift"` for the crate and `"llvm"` for its
dependencies (all-Cranelift can't build `serde_json`'s float formatting, see proptastic's
report), semver ran to the end with 365 caught against LLVM's 361: four mutants in
`src/identifier.rs`, a module with unsafe code, crash under LLVM (SIGSEGV, SIGABRT), which
mutastic keeps out of the score as possibly undefined behaviour, and fail a test under Cranelift,
which counts as caught. Undefined behaviour is free to differ between backends, and mutastic
treats each run's outcome as it should; but a score is then a property of the backend as well as
the tests, and `run-finished` names only `rustc` and its version. Build with LLVM, the default, for
scores that compare; it's no faster here (build 11.8 s against 12.3 s).

## Unsupported, by choice

- **cross, and any target the host can't run.** mutastic runs the test binaries itself, in
  processes it times and reads, so it refuses `-- --target` and takes `CARGO_BUILD_TARGET`
  instead; a foreign triple then needs that target's linker and a way to run its binaries.
  Run mutastic inside the target's environment (a container or a machine of that kind) instead.
- **nextest.** mutastic lists and runs each test binary's tests itself, one process a test, so
  `.config/nextest.toml` (retries, slow-test timeouts, groups) doesn't apply. A test that needs
  nextest's process isolation already has it.
- **cargo-hack.** mutastic builds one feature set per run; features go after `--`
  (`mutastic run -- --all-features`). A powerset is one run per set, by hand.
- **miri.** Mutants near unsafe code are left alone by default, and a crash near one is out of
  the score; running each mutant's tests under miri would cost orders of magnitude (miri took
  11.6 s for a property that runs in 2 ms, in proptastic's report) for the few mutants it would
  decide.
- **rust-analyzer.** mutastic reads sources with rust-analyzer's parser crates and needs no
  language server; nothing to check.
- **Cranelift.** It runs, but a score then depends on the backend (above), and it's no faster.
  Build with LLVM.
- **Profile settings through cargo.** mutastic builds with its own `mutastic` profile (overflow
  checks and debug assertions on), so `CARGO_PROFILE_DEV_*` and `CARGO_INCREMENTAL` don't reach
  it; `MUTASTIC_INCREMENTAL` is the one knob, and it matters only for sccache.
- **Bazel and Buck2.** mutastic drives cargo; they weren't tried, for the reason in proptastic's
  report. Building mutastic itself without cargo works with crane.

## Faster runs

1. **More workers where the mutants phase is the run.** httparse: `--workers=8` took the mutants
   phase from 75.7 s to 42.9 s and the cold run from 147.6 s to 112.7 s (−24%); semver with
   properties: 30.6 s to 17.9 s, the warm run 32.8 s to 19.1 s (−42%). The default is half the
   cores, at most 4; on a machine with cores to spare, say so. Where one mutant times out (semver)
   workers change nothing: the run waits out the 10 s floor; winnow, with four timeouts, saved a
   second (warm 18.0 s to 15.6 s).
2. **Keep the build between runs.** A warm run reuses the copy and its build: semver 18.4 s cold
   against 10.8 s warm, semver with properties 44.9 s against 32.8 s, httparse 147.6 s against
   130.3 s. In CI, cache `target/mutastic` as well as `target`.
3. **sccache, with `MUTASTIC_INCREMENTAL=0`, for fresh checkouts.** With a warm cache the build
   took 2.7 s against 7.7 s, and the cold run 13.5 s against 18.5 s; an empty cache cost 1.7 s
   more. Until #305 is fixed it needs `MUTASTIC_INCREMENTAL=0`, without which mutastic doesn't
   build at all.
4. **Find the slow test.** One 10 s test in httparse is most of its 48 s coverage pass and of the
   mutants it covers (690 ms a mutant against 25 ms on semver). Speed it up, or leave it out of a
   quick run with `--exclude-tests=tests::test_all_utf8_char_in_paths` and run it in a full one.
5. **What didn't help:** mold (semver build 8.9–9.7 s against 7.6 s; rust-lld, the default, already
   links fast), more than 8 workers (16 on semver: no change), Cranelift (an 11.8 s build
   against 11.6 s for the host triple in the same busy window), `CARGO_TARGET_DIR` and a target
   triple (no change beyond noise).
6. **Memory is the build's.** The copy with every mutant in it is one big crate to rustc: winnow
   peaked at 3.8 GB in one rustc process. On a small CI runner, that, not the workers, is the
   limit.
7. **Against cargo-mutants** on the same crate and tests: 32.8 s warm and 44.9 s cold for mutastic
   at 4 workers against 167.9 s at 4 jobs (130.5 s at 8), because mutastic builds every mutant in
   one build and switches them at run time, where cargo-mutants builds once a mutant.
