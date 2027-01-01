# The build's verbs, one word each, the same in both editions (mutastic has the Java one): `just`
# lists them. A recipe is one line over cargo or a script, so the words outlive the tool beneath.

set minimum-version := "1.59.0"
set default-list
# A recipe's arguments reach its commands as "$@", each as it was typed: a glob or a space in one
# isn't split or expanded again.
set positional-arguments

# The mutastic that self-shard and self-merge run: self-build's, or CI's download of it.
self-bin := env('MUTASTIC_SELF_BIN', 'target/release/mutastic')

# Turns on the commit message hook
[group('setup')]
setup:
    git config core.hooksPath .githooks

# Says what this repository is, how to try it and where things are
[group('setup')]
start-here:
    @cat .github/start-here.txt

# Compiles mutastic
[group('build')]
build:
    cargo build --locked

# Runs mutastic from here, on fixtures/pricing unless a package is named: just run explain mb2f8ae57
[group('build')]
run *args:
    sh scripts/run.sh "$@"

# Times the mutastic command, scenario by scenario, or those the arguments pick: just bench since,
# or just bench --slow 40
[group('build')]
bench *args:
    cargo build --locked --release --bin mutastic
    MUTASTIC_BIN=target/release/mutastic python3 -I scripts/bench.py "$@"

# Installs the mutastic command built from here
[group('build')]
install:
    cargo install --locked --path crates/mutastic

# Formats the code
[group('check')]
fmt:
    cargo fmt --all

# Checks the format and every lint, as errors, without the tests
[group('check')]
lint: && clippy
    cargo fmt --all --check

# Lints every target, warnings as errors
[group('check')]
clippy:
    cargo clippy --all-targets --locked -- -D warnings

# Runs the tests, or those the arguments pick: just test --test docs
[group('check')]
test *args:
    cargo test --locked "$@"

# Runs the unit tier, every test but the end-to-end tier's, or those of it the arguments pick:
# just test-unit -p mutastic-core
[group('check')]
[script('bash')]
test-unit *args:
    set -euo pipefail
    mapfile -t names < <(cargo xtask tiers --skips)
    skips=()
    for name in "${names[@]}"; do skips+=(--skip "$name"); done
    cargo test --locked --workspace "$@" -- --skip e2e:: "${skips[@]}"

# Runs the end-to-end tier: tests/e2e and each `mod e2e`, the tests that run mutastic, cargo or
# git, or wait on the clock
[group('check')]
[script('bash')]
test-e2e *args:
    set -euo pipefail
    mapfile -t names < <(cargo xtask tiers --skips)
    cargo test --locked --workspace "$@" -- e2e:: "${names[@]}"

# Checks each test is in its tier: no unit test starts a process, opens a connection, waits on the
# clock or writes into the sources, and each end-to-end test does (xtask/src/tiers.rs)
[group('check')]
tiers:
    cargo xtask tiers

# Everything a pull request needs to pass: the format, the lints, the tiers and the tests
[group('check')]
check: lint tiers test doc docs-check

# (MUTASTIC_DOCS_COVERAGE makes the coverage page's test fail without cargo-llvm-cov, not skip.)

# What CI runs on a pull request: the checks, the oldest toolchain and the audit
[env('MUTASTIC_DOCS_COVERAGE', '1')]
[env('MUTASTIC_GITHUB', 'off')]
[group('check')]
ci: lint tiers && doc docs-check msrv audit
    cargo test --locked

# Builds on the oldest toolchain rust-version in Cargo.toml names
[group('check')]
msrv:
    cargo +"$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)" build --all-targets --locked

# Checks the dependencies' advisories, licences and sources with cargo-deny
[group('check')]
audit:
    @cargo deny --version > /dev/null 2>&1 || { echo "audit: cargo-deny isn't installed: brew install cargo-deny, or cargo install --locked cargo-deny" >&2; exit 2; }
    cargo deny check

# Fuzzes one target on nightly: just fuzz config -- -max_total_time=300
[env('ASAN_OPTIONS', 'detect_leaks=0')]
[group('unsafe')]
fuzz TARGET *args:
    @rustup run nightly rustc --version > /dev/null 2>&1 || { echo "fuzz: it needs Rust nightly: rustup toolchain install nightly" >&2; exit 2; }
    @cargo +nightly fuzz --version > /dev/null 2>&1 || { echo "fuzz: cargo-fuzz isn't installed: cargo install --locked cargo-fuzz" >&2; exit 2; }
    cargo +nightly fuzz run "$@"

# Runs the unsafe code's tests under a sanitizer, on nightly: just sanitize miri, or just sanitize
# address (AddressSanitizer, from a terminal). Each edition's `sanitize` names its own tools.
[group('unsafe')]
sanitize TOOL *args:
    @rustup run nightly rustc --version > /dev/null 2>&1 || { echo "sanitize: it needs Rust nightly: rustup toolchain install nightly" >&2; exit 2; }
    @[ "$1" != miri ] || cargo +nightly miri --version > /dev/null 2>&1 || { echo "sanitize: Miri isn't installed: rustup +nightly component add miri" >&2; exit 2; }
    case "$1" in \
      miri) shift; cargo +nightly miri test -p tastic-terminal --locked "$@" ;; \
      address) shift; RUSTFLAGS=-Zsanitizer=address cargo +nightly test -p tastic-terminal --locked --lib --target "$(rustc -vV | sed -n 's/^host: //p')" "$@" ;; \
      *) echo "sanitize: '$1' isn't a sanitizer here; try: just sanitize miri, or just sanitize address" >&2; exit 2 ;; \
    esac

# Checks this edition against the editions' contract at its newest pin
[group('contract')]
contract:
    cargo test --locked --test contract
    cargo test --locked --test e2e -- e2e::contract::

# Pins the contract at a mutastic commit or branch, main by default, for this pull request
[group('contract')]
pin-contract SLUG *REF:
    sh scripts/pin-contract.sh "$@"

# Vendors the HTML report's page from a mutastic commit
[group('contract')]
pin-report-page COMMIT:
    sh scripts/pin-report-page.sh "$@"

# Builds the crates' API reference, as docs.rs does, every warning an error: a broken link fails
[env('RUSTDOCFLAGS', '-D warnings')]
[group('docs')]
doc:
    cargo doc --workspace --no-deps --locked

# Checks the README, CONTRIBUTING, the changelog and the repository's files against the contract
[group('docs')]
docs-check:
    sh scripts/docs-check.sh

# Writes the docs' copies of what mutastic prints and takes again, then each page's copy of them
# and the crate's copy of the operator pages: read the diff
[env('MUTASTIC_DOCS_WRITE', '1')]
[group('docs')]
docs-output:
    cargo test --locked --test docs --test operator_pages
    cargo test --locked --test e2e -- e2e::docs::
    cargo test --locked --test docs --test operator_pages

# Writes the kept ids again, after a new operator or shape: lines are only added
[env('MUTASTIC_IDS_WRITE', '1')]
[group('docs')]
ids:
    cargo test --locked --test ids

# Prints the next release's changelog section, as it would read
[group('merge')]
changelog-preview *args:
    sh scripts/changelog.sh preview "$@"

# Checks the changelog's entries, and that only a release edits CHANGELOG.md
[group('merge')]
changelog-check *args:
    sh scripts/changelog.sh check "$@"

# Merges a pull request through the merge queue: just merge 59 body.txt [--wait]
[group('merge')]
merge N *body:
    sh .githooks/merge-pr "$@"

# The release, in RELEASING.md's order. Agents may run release-status, release-prepare,
# release-check, release-verify and candidate; release is Brian's. [confirm] only asks: `--yes`
# skips it, so the `release` environment's approval in CI is what stands between a tag and a
# published release.

# Runs the release candidate, the native mutastic from here over a share of every fixture: just candidate --of=8
[group('release')]
candidate *args:
    bash scripts/candidate-run.sh "$@"

# Says, from GitHub, which of the release's gates in both editions are ready: just release-status 1.5.0
[group('release')]
release-status VERSION:
    sh scripts/release-status.sh "$@"

# The release commit and its pull request: just release-prepare 1.4.0, or --refresh 1.4.0
[group('release')]
release-prepare +ARGS:
    sh scripts/release-prepare.sh "$@"

# Checks what a release needs, all at once, writing nothing tracked: just release-check 1.4.0
[group('release')]
release-check VERSION:
    sh scripts/release-check.sh "$@"

# Brian's: tags main's release commit vVERSION and pushes the tag, which builds the draft release
[confirm("Push the tag vVERSION on main's release commit? release.yml then builds the draft release, waiting on the release environment's approval")]
[group('release')]
release VERSION:
    sh scripts/release-tag.sh "$@"

# Checks a release as a person gets it, on Linux, macOS and Windows: just release-verify 1.4.0
[group('release')]
release-verify VERSION:
    gh workflow run release-verify.yml -f version="$1"

# CI's jobs that `just ci` doesn't cover, so a job can be run here as CI runs it.

# Builds the release mutastic that self-shard and self-merge run on mutastic
[group('ci')]
self-build:
    cargo build --release --locked --bin mutastic

# Runs a share of mutastic's mutants on itself, no threshold: just self-shard 1/28
[group('ci')]
self-shard SHARE:
    {{ self-bin }} run crates/mutastic --shard="$1" --workers=2 --threshold=0 --format=concise --progress=counter

# Puts the shares in DIR together as mutastic's whole run on itself
[group('ci')]
self-merge DIR:
    {{ self-bin }} run crates/mutastic --from-shards="$1" --threshold=0 --format=concise

# Runs mutastic on the terminal crate, whole, no threshold
[group('ci')]
self-terminal:
    {{ self-bin }} run crates/tastic-terminal --workers=2 --threshold=0 --format=concise --progress=counter

# Runs the proptastic test against proptastic itself, its crate at DIR, as CI runs it at a pinned
# commit: just proptastic ../proptastic-rs/crates/proptastic
[group('ci')]
proptastic DIR:
    MUTASTIC_PROPTASTIC="$(cd "$1" && pwd)" cargo test --locked -p cargo-mutastic --test e2e e2e::proptastic::the_library_itself

# Runs a crate of corpus/corpus.yaml as the nightly does, in CI; here, only a file:// fixture's entry
[group('ci')]
corpus *args:
    MUTASTIC_BIN="{{ self-bin }}" bash scripts/corpus-run.sh "$@"

# Checks the justfile's format, that its verbs are those .github/just-verbs.txt lists, and that
# `just start-here` names only verbs and paths that are here
[group('ci')]
[script('bash')]
justfile-check:
    set -euo pipefail
    just="{{ just_executable() }}"
    "$just" --justfile justfile --fmt --check
    if ! "$just" --justfile justfile --summary | tr ' ' '\n' | diff -u .github/just-verbs.txt -; then
      echo "The verbs aren't those .github/just-verbs.txt lists (-), but the justfile's (+)." >&2
      echo "People and agents type them: keep a verb, or say it's gone in the list and the docs." >&2
      exit 1
    fi
    sh scripts/start-here-check.sh "$just"
