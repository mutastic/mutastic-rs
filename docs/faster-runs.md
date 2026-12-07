# Faster runs

A mutation run you wait on is one you stop running. Most of a run's time is your tests, run against
mutant after mutant, plus one build with every mutant in it. This page says what made runs faster
on real crates, what made no difference, and what to leave alone.

The figures come from runs of mutastic 1.5.0 on 7 December 2026, with Rust 1.99.1, on three crates
from crates.io: `semver` 1.0.28, `httparse` 1.10.1 and `winnow` 1.0.5. The machine was an AMD
Ryzen 9 9950X3D on Linux 6.18 under WSL2, with 16 of its 32 threads given to the run. Each is the
median of three runs. A cold run starts from no `target`; a warm one runs the same command again.
Your own figures will differ.

## More workers, where the mutants are the run

mutastic runs several mutants side by side. Where running them is most of the run, more workers
pay, if the machine has the cores:

```sh
mutastic run --workers=8
```

On `httparse`, 8 workers took the mutants from 75.7 s to 42.9 s, and the whole cold run from
147.6 s to 112.7 s, 24% faster. On `semver` with a file of property tests, a warm run went from
32.8 s to 19.1 s, 42% faster.

Where one mutant times out, more workers don't help: the run waits for that mutant's time limit,
which is never under 10 s. Plain `semver` ran no faster with 8 or 16 workers for that reason.

## Keep the build between runs

mutastic builds a copy of your package with every mutant in it, under `target/mutastic`, and a
later run reuses that build. On `semver`, a warm run took 10.8 s against 18.4 s cold. In CI, cache
`target/mutastic` along with the rest of `target`.

## sccache, for builds that start fresh

Where every run starts from a fresh checkout, as in CI, sccache with a shared cache saves most of
the build. With a warm cache, `semver`'s build took 2.7 s against 7.7 s, and the cold run 13.5 s
against 18.5 s.

sccache refuses incremental builds, so with sccache as the rustc wrapper mutastic builds the
mutants without them, and says so: see
[sccache as the compiler wrapper](troubleshooting.md#sccache-as-the-compiler-wrapper). On your own
machine, where the build is kept, leave sccache out: the warm build is already quick.

## Find the slow test

A slow test slows every mutant it reaches. In `httparse`, one test,
`tests::test_all_utf8_char_in_paths`, took 10.1 s where each of the other 362 took 52 ms or less.
It was most of the coverage pass, which runs every test once, and most of each run of the mutants
it reaches.

Speed it up if you can. If not, leave it out of quick runs, and keep it in the full one:

```sh
mutastic run --since=main --exclude-tests=tests::test_all_utf8_char_in_paths
```

A mutant only that test reaches or catches then shows as not covered or missed, so leave the test
in the run that counts.

## Memory is the build's

The copy with every mutant in it is one large crate for rustc. `winnow` peaked at 3.8 GB, in one
rustc. On a small CI runner, that's the limit to plan for, not the number of workers.

## What made no difference

- **mold.** rustc's own linker, rust-lld, is already the default on x86_64 Linux, and mold was a
  little slower.
- **Cranelift.** No faster than LLVM here, and it can change the score (below).
- **A shared `CARGO_TARGET_DIR`** or **a target triple in `CARGO_BUILD_TARGET`.** No faster.
- **Profile settings and `CARGO_INCREMENTAL`.** mutastic builds with its own profile, so they
  don't reach its build.

## Scores and the codegen backend

A crash near unsafe code may be undefined behaviour, so mutastic leaves it out of the score; see
[Unsafe code](concepts/unsafe.md). Undefined behaviour can do something different under another
codegen backend. With Cranelift building `semver`, four mutants in a module with unsafe code
failed a test where under LLVM they crashed, so they counted as caught, and the score moved. Build
with LLVM, the default, so scores compare from one run to the next.
