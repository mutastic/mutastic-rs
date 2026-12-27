# Releasing mutastic for Rust

A release is a version tag, `v<version>`, matching the version in `Cargo.toml`. The release
workflow (`.github/workflows/release.yml`) builds the native `mutastic` for each target from it,
drafts the release, with notes written for it ([Release notes](#release-notes)) and a summary
for its approver, and publishes it once they approve; the same
approved job then publishes the crates to crates.io ([crates.io](#cratesio)).

From 1.0.0 the Rust and Java editions release each **minor** version together, **Java published
first, then Rust tagged**: the native `mutastic X.Y.z` runs the newest Java edition `X.Y.*`, and a
Rust `X.Y.0` without its Java `X.Y.0` would find nothing to fetch. The release workflow checks:
before it builds anything, its `java` job looks in the Java releases' feed for an `X.Y.*` with its
CLI attached (`scripts/java-paired.sh`), and without one fails within a minute, saying to tag the
Rust edition after it's published. It runs the Java sample of that release, too. A **patch** may ship alone, in
either edition: a Rust `X.Y.1` keeps running the newest Java `X.Y.*`, and a Java `X.Y.1` reaches
everyone on Rust `X.Y.*` within a day, as `mutastic` looks up the Java releases at most once a
day.

## The release train

From 1.4.0, a minor release leaves every second Tuesday, every edition together for `X.Y.0`: the
Java edition first, then this one, as above, then the Swift edition's, whose
[RELEASING.md](https://github.com/mutastic/mutastic-swift/blob/main/RELEASING.md) has its own steps
and gates. The Java edition's
[RELEASING.md](https://github.com/mutastic/mutastic/blob/main/RELEASING.md#the-release-train) has
this same section, and the gates below are the Java and Rust editions'. Tuesday is a proposal: the
day is Brian's to change. A change that misses a train waits for the next one.

- **The cut-off.** A train takes the `changes/` entries merged by the day before it.
- **The gates.** It leaves only when both editions' nightly corpus (`corpus.yml`) is green, and the
  Java edition's run on the candidate too; `scripts/release-check.sh X.Y.0` passes in both editions
  ([Each release](#each-release)); and the candidate run passes (`candidate-run.yml`,
  [Before tagging](#before-tagging)).
- **A release candidate,** `vX.Y.0-rc1`, is a GitHub pre-release only, never a Central release:
  each one costs about 244 files of Central's monthly budget. The native `mutastic` already skips
  `-rc` tags, as they aren't plain versions ([A bad Java patch](#a-bad-java-patch)), so nobody is
  moved onto one. Here its tag starts no release workflow, which takes only `vX.Y.Z` tags, and
  `release-verify.yml` skips a pre-release.
- **Patches,** between trains, only for a regression or a security fix, never a feature.
- **Central's budget.** This edition has nothing on Central, but its `X.Y.0` waits on the Java
  edition's. Before a second release in a month, check the
  [Usage Center](https://central.sonatype.com/publishing/usage). Before an urgent release that
  would go over a limit, write to central-support first.
- **Who decides.** Brian decides a patch. Agents never cut a release on their own: when asked,
  they prepare the release commit.

## The release, in order

Each step is a recipe in `just --list`'s `release` group. **Brian's** publishes, so only Brian runs
it; an agent may run the rest. The sections below say what each does.

`just release-status X.Y.Z`, at any step, says which gates are ready in the Java and Rust editions,
as GitHub has them: the Java edition's Nightly, both corpora and the Java one's on the candidate,
both candidates, each release pull request's checks, the environments and tag rulesets, Central's
month and the contract's pending entries. One line a gate, ready, waiting or failing, with its run
or link; it exits non-zero while one isn't ready. It only reads, through `gh`, and the Java
repository keeps the same script.

1. `just release-prepare X.Y.Z`, from `main`: the release commit on `release-X.Y.Z` and its pull
   request, `chore(release): version X.Y.Z`. It first refuses on what would stop the release at
   its end, after the builds (`scripts/release-preflight.sh`, [Each release](#each-release), step
   6). Read the section and the diff. Should `main` move before it merges, `just release-prepare
   --refresh X.Y.Z`, on the branch, merges `main` in, keeping what was edited by hand, gathers the
   section again with `main`'s new entries, writes again what the release commit writes from the
   tree, and pushes: the pull request stays open, and nothing is force-pushed. A section edited by
   hand, or a conflict, stops it, saying so.
2. `just release-check X.Y.Z` on that branch: ready, or a list of what isn't.
3. `just candidate`: the native `mutastic` from the release commit over every fixture, then the
   corpus (`gh workflow run corpus.yml --ref release-X.Y.Z`). Then merge the pull request
   (`just merge`).
4. For `X.Y.0`: in the Java repository, `just release-prepare X.Y.0 <this release commit>` moves
   its docs' pin here, and the Java `X.Y.0` is published with its CLI (its `RELEASING.md`).
5. The full run, on the merged release commit: pull requests run on no Mac, so run every system by
   hand, `gh workflow run ci.yml --ref main`. The release workflow stops at once unless it passed on
   the commit that was tagged (`scripts/full-run.sh`).
6. **Brian's:** `just release X.Y.Z`, which tags `main`'s release commit and pushes the tag.
7. **Brian's:** read the draft release and the run's summary, then approve the `publish` job
   (*Review deployments*): it publishes the draft once it has checked the paired Java release.

`release-verify.yml` then checks the release by itself; `just release-verify X.Y.Z` runs it again.

`just release` asks before it runs (`[confirm]`), but that isn't a safety boundary: `just --yes` or
`JUST_YES` skips the question, and an agent's permission rules match only a command's text. What
stands between a tag and a published release is the `release` environment's required reviewer:
the `publish` job, which undrafts the release, runs only once approved, and refuses while the
environment has no reviewer.

## Each release

The release commit's pull request, then the tag, then the summary to read, one approval, and
`release-verify.yml` to check. In full:

1. **Check the promises** ([Compatibility](docs/reference/compatibility.md)). The tests already fail
   on a moved mutant id (`tests/ids.rs`), on an event the schema doesn't describe (the schema is
   pinned in `crates/mutastic/tests/schema/`), and, from 1.0.0, on a command, option, variable, exit
   status, `mutastic.yaml` or rules file the last 1.0+ release took and this one doesn't
   (`tests/compat.rs`). `scripts/release-check.sh X.Y.Z` checks what a release needs beyond that,
   all at once, and lists what's wrong: the changelog's rules, the release notes, the version, the
   contract's pins and the ids. It writes nothing tracked and publishes nothing, so run it as often
   as you like; CI runs it on the release pull request too, the part that needs no build in Commits
   and the ids in CI. What it can't judge is left to you:
   - **Scores.** Read the *Scoring changes* and *Score corrections* that
     `scripts/changelog.sh preview` prints, the entries waiting in `changes/`. A patch release
     (`X.Y.Z+1`) may have score corrections, which only drop mutants that could never run, such as
     code the build never compiles counted by mistake: read each, and hold the patch back if one
     could lower a score, add a mutant or fail a run that passed. It has no scoring changes:
     anything else that moves a score (an operator into or out of the default set, a filter that
     skips more or less, a change to timeouts, mutants newly found) waits for a minor release. A
     minor release's changelog says which scores move, and how. `release-check` fails a patch with
     a scoring change, and a release with no entries at all.
   - **Ids.** When `release-check` says `MUTASTIC_IDS_WRITE=1 cargo test --test ids` changed
     `tests/ids/ids.tsv`, only by lines added for an operator new since the last release, commit
     it, so its ids are held from this release on.
   - **The Java edition.** From 1.0.0, for a minor release (`X.Y.0`), the Java edition's `X.Y.0`
     is ready to publish after this one's release commit (the Java repository's `RELEASING.md`).
     A patch needs nothing from it.
   - **The contract's pins.** `scripts/pin-contract.sh prune` deletes all but the newest
     ([contract/README.md](contract/README.md)); `release-check` fails until it's run.
2. **The release commit,** `chore(release): version X.Y.Z`, in a pull request: the version in
   `Cargo.toml` (and `Cargo.lock`), the changelog's section for it, and the docs' kept outputs
   that print the version, written again with `just docs-output`.
   Each entry since the last release is a file in `changes/`
   ([changes/README.md](changes/README.md)), so pull requests don't conflict over `CHANGELOG.md`.
   Read them as one section, then gather them into `CHANGELOG.md` as `## X.Y.Z (YYYY-MM-DD)`,
   dated today, which deletes the files:
   ```sh
   scripts/changelog.sh preview X.Y.Z   # prints the section, writes nothing
   $EDITOR release-notes/X.Y.Z.md       # the release notes, from it (Release notes, below)
   scripts/changelog.sh release X.Y.Z   # writes it below Unreleased, deletes the entries
   ```
   The release notes go in the same commit.
   Edit the section if it needs it, a paragraph above a section's entries or one at the top. Only
   a commit with the `release` scope may edit `CHANGELOG.md`. From 1.0.0, keep what this release
   takes, so the next is held to it:
   ```sh
   MUTASTIC_RELEASED_WRITE=1 cargo test --test compat   # writes crates/mutastic/tests/released/X.Y.Z
   ```
   Before 1.0.0 skip that: anything may change, and there's nothing to hold the next to. Then check
   the commit: `scripts/release-check.sh X.Y.Z` says it's ready, or lists what isn't. Once the notes
   are written, `just release-prepare X.Y.Z` (`scripts/release-prepare.sh`) does the rest of this
   step, refusing without them, with the pruning of step 1, on a branch, checks it with
   `release-check --no-build` and opens the pull request; `--dry-run` does it all here and stops
   before the push.
3. **Move the docs site's pin** (`docs/rust-edition.json` in the Java repository) to the release
   commit, with `main` green: in the Java repository, `scripts/docs-pin-rust.sh <release commit>`
   sets it and stamps the shared pages whose Rust sources changed (its `RELEASING.md` says what to
   read before committing). The docs a Java tag deploys keep the pin as it is at that tag, so for
   `X.Y.0` the pin moves before the Java edition's `vX.Y.0` is tagged, and names this commit, as
   its tag doesn't exist yet. For a Rust patch alone, the pin reaches docs.mutastic.io with the
   next Java release.
4. **The tag.** For `X.Y.0`, wait for the Java edition's `vX.Y.0` to be published with its CLI
   attached. Then, with the release commit merged and `main` green, tag it and push the tag:
   ```sh
   git tag vX.Y.Z <release commit> && git push origin vX.Y.Z
   ```
   `just release X.Y.Z`, Brian's, does that (`scripts/release-tag.sh`): it finds the release
   commit on `main` by its subject, and for `X.Y.0` asks the Java releases' feed first, as the
   workflow's `java` job does. `--dry-run` on the script checks it all and tags nothing.
   Tagged too early, the workflow's `java` job fails within a minute and builds nothing: once the
   Java release is published, re-run the workflow.
5. **Read the summary.** The workflow builds and checks every target, drafts the release, and
   writes what its approver needs as the *draft* job's summary, in the run's page: the version and
   a link to the draft; each asset (each target's archive, `SHA256SUMS`, Scoop's `mutastic.json`
   and the SBOM) with its size and the digest GitHub took; each one's attestation, checked
   ([Checking a download](#checking-a-download)); the notes, `release-notes/X.Y.Z.md` and a link
   to the release's section of `CHANGELOG.md` (`scripts/changelog.sh notes X.Y.Z`); and the Java
   edition it pairs with.
   `.github/release-summary.sh` writes it from the draft as it is on GitHub, so it's the
   workflow's account, not a person's or an agent's. A tag whose commit has no section in
   `CHANGELOG.md`, or no release notes, fails within a minute, before anything is built.
6. **Approve once.** The *publish* job waits in the `release` environment: approve it (*Review
   deployments*). It checks again that the Java edition `X.Y.*` is published with its CLI
   (`scripts/java-paired.sh`), and refuses, saying so, if it isn't; then it publishes the draft as
   the latest release and starts `release-verify.yml` on it (`.github/release-publish.sh`); then
   it publishes the crates to crates.io ([crates.io](#cratesio)). It
   refuses, too, while the environment has no required reviewer, so nothing is published that
   nobody approved: give `release` one, with its deployments limited to `v*` tags (*Settings*,
   *Environments*), and re-run the job. Rejected or refused, the release stays a draft, which
   nobody installs: re-run the job once it can pass, or delete the draft and release the next
   patch. Never tag the same version again.

   A `v*` tag starts the release, so only Brian should be able to push one: a tag ruleset named
   `release tags` on `v*`, restricting creating, updating and deleting them, with Brian able to
   bypass it, and its enforcement *Active* (*Settings*, *Rules*, *Rulesets*). Before anything
   builds, `release-prepare` runs `scripts/release-preflight.sh X.Y.Z`, which refuses while
   `release` has no required reviewer or deploys from anything but `v*` tags, while there's no
   such ruleset, or while a secret the release workflow reads is missing, by name
   (`CARGO_REGISTRY_TOKEN`, in `release`); while the ruleset isn't enforced it says so, and goes
   on. `scripts/test-release-prepare.sh`
   tests it against a stand-in for `gh`.
7. **Check `release-verify.yml`** ([After a release](#after-a-release)).

## Release notes

The changelog is the complete record: every change, said plainly and exactly. The release notes are
what a developer reads on the release's page: the few changes they'll feel, said warmly. So they're
written for each release, as `release-notes/X.Y.Z.md` in the release commit, and the release
publishes that file, never the changelog's section. `scripts/changelog.sh notes X.Y.Z` prints them,
with a link to the changelog's section after, and fails when the file is missing, has no item, or
names a pull request, an issue or a decision by number; `scripts/changelog.sh check` holds every
file in `release-notes/` to the same.

Write them from the changelog's section (`scripts/changelog.sh preview X.Y.Z`), for someone who
uses mutastic and has never seen this repository:

- **Benefit first, for something new.** Say what the reader can now do, not how it works, and vary
  the voice: "Now you can …", "Meet …", "Your failing test now …".
- **Before and after, for a fix.** "Previously …; now …".
- **Only shipped bugs.** A fix is in the notes only if its bug was in a release someone could
  install. A bug made and fixed between two releases gets no line, so compare with the release
  before this one, not with `main` last week.
- **Curated, not complete.** The changes a reader will feel, the most felt first; the changelog has
  the rest. Leave out what only someone working on mutastic sees.
- **Plain words.** No file names, issue or pull request numbers, decision numbers, contract ids or
  card names. Name a type, setting or command where the reader needs it to use the change.
- **Warm and short.** Each item is a bold headline of a few words, then one or two sentences. An
  optional sentence above the items can say what the release is about.

The same change, in both registers:

Changelog, `changes/changes/every-test-flaky-is-a-red-baseline.md`:

```markdown
- **A run whose every test was left out as flaky says so, and names them.** A test that fails in
  the coverage pass and passes when run again on its own is left out as likely flaky. When that
  was every test, the run went on with none and said "Found no tests … write a #[test]". It now
  stops as a red baseline, exit 3, as the Java edition does, naming each test and what it failed
  with.
```

Release notes, `release-notes/X.Y.Z.md`:

```markdown
- **Flaky tests, named.** Previously, when every test was left out as flaky, a run carried on and
  told you to write a test; now it stops as a red baseline, exit 3, and names each test and how it
  failed.
```

## crates.io

Rust users install mutastic with Cargo: `cargo binstall cargo-mutastic` takes a release's
archive, `cargo install cargo-mutastic --locked` builds it. So the publish job, once the release
is published, publishes to crates.io (`.github/crates-publish.sh`), in the order crates.io needs
them:

| Crate | What it is |
|---|---|
| `tastic-output`, `tastic-terminal`, `tastic-cli`, `mutastic-core` | The workspace crates `cargo-mutastic` depends on: crates.io takes a dependency only from crates.io |
| `cargo-mutastic` | `crates/mutastic`: the `mutastic` and `cargo-mutastic` commands, and the `[package.metadata.binstall]` that finds a release's archive |
| `mutastic` | `pointer/`: a crate that says to install `cargo-mutastic`, at its own version |

Each depends on the others at the exact version (`[workspace.dependencies]`), which
`release-prepare` moves with the workspace's. A crate whose version crates.io has already is
skipped, so a re-run of the publish job, after crates.io failed, publishes the rest: re-running
finds the GitHub release published and goes straight on. The job packages and builds every crate
first, without the token, and uploads without building, so no dependency's build script runs
beside it; CI's `crates` job packages them on every pull request the same way (`sh
.github/crates-publish.sh --dry-run`). crates.io never takes a version twice: a bad one is yanked
(`cargo yank --version X.Y.Z cargo-mutastic`), which stops new lockfiles taking it, and fixed by
the next patch.

### The token, until trusted publishing

crates.io's trusted publishing, which gives the job a token for each run with no secret kept,
can only be set up on a crate that's been published once. Releases have published the crates since
1.5.1, so it can be set up now, as [below](#trusted-publishing). Until it is, a release publishes
with an API token in the `release` environment, `CARGO_REGISTRY_TOKEN`, which
`.github/secrets.yml` says where Bitwarden keeps. To make it, or replace one that has expired,
**Brian's**:

1. On crates.io (*Account Settings*, *API Tokens*), a token with the scopes `publish-new` and
   `publish-update`, limited to the crates above and proptastic's four, `proptastic-files`,
   `proptastic-probes`, `proptastic-macros` and `proptastic`, whose releases use the same token,
   with an expiry. Paste it into the Bitwarden item
   `crates.io.token`, folder `tastic.releases`, custom field `token`.
2. `gh-secrets-bw sync --repo mutastic/mutastic-rs`, which checks it's shaped as a crates.io token
   and sets it in `release`. There's no check workflow: crates.io has no read-only call a
   publish-scoped token can make.

### Trusted publishing

**Brian's**: on each crate's page on crates.io (*Settings*, *Trusted
Publishing*, *Add*, GitHub), all six, owner `mutastic`, repository `mutastic-rs`, workflow
`release.yml`, environment `release`. Then the publish job moves to `rust-lang/crates-io-auth-action`,
and the secret and the Bitwarden item's token go: delete the secret (`gh secret delete
CARGO_REGISTRY_TOKEN --env release --repo mutastic/mutastic-rs`), drop it from
`.github/secrets.yml`, and revoke the token on crates.io.

## Before tagging

Run the candidate: the native `mutastic` built from the release commit, over a share of every
fixture's mutants (`scripts/candidate-run.sh`, a few minutes). It fails when a run crashes
(`internal`), can't run (`run-failed`), or finds the tests fail without any mutant, outside the
fixtures built to. Run it on the release's branch, or locally:
```sh
gh workflow run candidate-run.yml --ref <branch>
scripts/candidate-run.sh             # --of=N for a smaller share, or name fixtures to run
```
`just candidate` runs the script here, with the same arguments: the machine that prepared the
release commit checks it, and `gh workflow run` covers a branch from anywhere.
Don't tag a candidate that fails: its run's summary and artifact say which fixture, and how.

Then run the corpus on the release's branch, real crates each pinned to a commit
([CONTRIBUTING.md](CONTRIBUTING.md#the-corpus)), an hour or so: `gh workflow run corpus.yml --ref
<branch>`. Its summary compares each crate with the last good nightly; don't tag while a crate that
passed there fails.

## After a release

`release-verify.yml` checks the release as a person gets it, on Linux, macOS and Windows, on a
machine that never had mutastic: installed by the `install.sh` and `install.ps1` mutastic.io
serves and from Scoop's `mutastic.json`, each asset held to GitHub's record of it and to its
attestation, `mutastic --version` naming both editions, a run on `fixtures/pricing`, and the Java
edition it pairs with fetched and run on that release's `samples/pricing`. The publish job starts
it once the draft is published, as a draft published by hand does: look at it in *Actions*. To
check a release again:
```sh
gh workflow run release-verify.yml -f version=X.Y.Z   # just release-verify X.Y.Z; -f java=X.Y.Z
                                                      # for another Java edition
```
A failure's summary says what failed and where. Anyone who installed it has it, so fix forward:
card it, withdraw the release if it can't be used (below), and release `X.Y.Z+1`.

## Checking a download

`SHA256SUMS` is made beside the archives, so a file swapped along with it still matches. Each
asset of every release after 1.3.1 is also attested: GitHub's signed record that the release
workflow built it, at the release's tag. Check one with the GitHub CLI:
```sh
gh attestation verify mutastic-X.Y.Z-<target>.tar.gz --repo mutastic/mutastic-rs
```
`--signer-workflow mutastic/mutastic-rs/.github/workflows/release.yml --source-ref
refs/tags/vX.Y.Z` holds it to that workflow and tag, as `release-verify.yml` does, and
`--predicate-type https://cyclonedx.org/bom` checks the archive's SBOM attestation instead.

## Withdrawing a release

A release can't be taken back from anyone who has it: an archive downloaded stays downloaded. What
can be stopped is anyone else getting it, and the fix is the next patch, released as quickly as a
release can be. Do both: withdraw it, then release `X.Y.Z+1` with the fault fixed or reverted.

### A bad Rust release

1. **Make the GitHub release a draft again** (edit it, *Set as a draft*), so nothing finds it as
   the latest: `install.sh`, `install.ps1` and Scoop's `releases/latest/download/mutastic.json` all
   go back to the release before it. Keep the tag: deleting it breaks whatever pinned it with
   `MUTASTIC_NATIVE_VERSION`, and its archives are the evidence of what went out.
2. **Move the docs site's pin back** (`docs/rust-edition.json` in the Java repository) to the
   release before it, and rebuild the docs (`gh workflow run docs.yml --ref main -f release=true`
   there).
3. **Yank it on crates.io:** `cargo yank --version X.Y.Z cargo-mutastic`. `cargo install` and
   `cargo binstall` then take the release before it; without the yank, binstall finds no archive
   for a draft and builds the bad version from source. A lockfile that already names it keeps it.
   The libraries it depends on can stay: each `cargo-mutastic` names its own exactly.
4. Say so in the changelog's entry for the patch: which release was withdrawn, and why.

### A bad Java patch

Every native `mutastic X.Y.*` runs the newest Java `X.Y.*` it can find, and looks the releases up
at most once a day (`java.rs`, from GitHub's releases feed, which lists only published releases
and whose pre-release tags, `v1.2.3-rc1`, aren't plain versions and are skipped). So a Java patch
reaches everyone on that minor version within a day, and a bad one does too.

1. **Make the Java GitHub release a draft again,** so it leaves the feed: a native that hasn't
   fetched it yet won't. Maven Central can't withdraw a release, so the Gradle and Maven plugins
   keep finding it where a build names that version; the next patch supersedes it for anyone who
   follows the latest.
2. **Release the next Java patch** with the fault fixed or reverted. A native that already fetched
   the bad one keeps it in `~/.mutastic/mutastic-X.Y.Z` and runs it, as the newest kept, until a
   newer patch arrives: the next patch is what reaches them, within a day.
3. **Until it's out,** say in the release notes and the issue how to step back: set
   `MUTASTIC_VERSION` to the patch before, or delete `~/.mutastic/mutastic-X.Y.Z`.

Never tag a pre-release with a plain version (`v1.2.4` marked *pre-release*): the feed lists it,
and every native would fetch it as the newest patch. Give it a suffix, `v1.2.4-rc1`.
