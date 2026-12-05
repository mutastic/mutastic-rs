#!/bin/sh
# Publishes the release's crates to crates.io: `cargo-mutastic`, which installs `mutastic` and
# `cargo mutastic`, the four workspace crates it depends on, which crates.io must have first, and
# the `mutastic` pointer in pointer/. release.yml's publish job runs it once the GitHub release is
# published, with CARGO_REGISTRY_TOKEN from the `release` environment.
#
# Each crate whose version crates.io already has is skipped, not failed, so a re-run after one
# failed publishes only the rest, and the pointer, which keeps its own version, is published once.
# crates.io never takes a version twice, nor gives one back: a yank only stops new lockfiles taking
# it.
#
#   CARGO_REGISTRY_TOKEN=... sh .github/crates-publish.sh X.Y.Z
#   sh .github/crates-publish.sh --dry-run    # packages and builds every crate, uploads nothing
#
# --dry-run is the release job's first step, and CI's check that every crate still packages and
# builds from its package alone, as `cargo install` will build it: a file outside a crate's
# directory, or a dependency without a version, fails it here rather than at a release.
set -eu

# In the order crates.io needs them: each after those it depends on.
crates="tastic-output tastic-terminal tastic-cli mutastic-core cargo-mutastic"
agent="mutastic-rs release (https://github.com/mutastic/mutastic-rs)"

if [ "${1:-}" = --dry-run ]; then
  set --
  for crate in $crates; do set -- "$@" -p "$crate"; done
  cargo publish --dry-run --locked "$@"
  cargo publish --dry-run --locked --manifest-path pointer/Cargo.toml
  exit 0
fi

version=${1:?"usage: crates-publish.sh X.Y.Z | --dry-run"}
summary=${GITHUB_STEP_SUMMARY:-/dev/null}
note() {
  printf '%s\n' "$@"
  printf '%s\n' "$@" >> "$summary"
}

[ -n "${CARGO_REGISTRY_TOKEN:-}" ] || {
  echo "::error::the \`release\` environment has no CARGO_REGISTRY_TOKEN: gh-secrets-bw sync --repo mutastic/mutastic-rs sets it (RELEASING.md, crates.io)"
  exit 1
}

# Whether crates.io has NAME at VERSION: 200 it has, 404 it hasn't; anything else stops the run,
# rather than guess.
published() {
  code=$(curl -sS -o /dev/null -w '%{http_code}' --max-time 30 -A "$agent" \
    "https://crates.io/api/v1/crates/$1/$2") || code=none
  case $code in
    200) return 0 ;;
    404) return 1 ;;
    *)
      echo "::error::crates.io answered $code for $1 $2, so whether it's published isn't known: re-run the job"
      exit 1
      ;;
  esac
}

publish() { # NAME VERSION [cargo publish's arguments]
  name=$1 at=$2
  shift 2
  if published "$name" "$at"; then
    note "- ✓ $name $at is on crates.io already: skipped"
  else
    # Uploaded without building: the job's "Package the crates" built each one, without the token
    # (--dry-run), and a dependency's build script never runs beside it. cargo publish waits until
    # crates.io's index has the crate, so the next one finds it.
    cargo publish --locked --no-verify "$@"
    note "- ✓ $name $at published: https://crates.io/crates/$name/$at"
  fi
}

note "## crates.io" ""
for crate in $crates; do
  publish "$crate" "$version" -p "$crate"
done
pointer=$(sed -n 's/^version = "\(.*\)"/\1/p' pointer/Cargo.toml | head -n 1)
publish mutastic "$pointer" --manifest-path pointer/Cargo.toml
