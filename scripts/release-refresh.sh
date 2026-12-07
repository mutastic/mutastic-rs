#!/bin/sh
# Brings a release commit's branch up to main once main has moved, without rewriting it, so its
# pull request stays open and nothing is force-pushed: `just release-prepare --refresh X.Y.Z`
# runs it. 1.4.0's release pull requests were closed and made again twice when main moved.
#
#   scripts/release-refresh.sh X.Y.Z
#
# On release-X.Y.Z, as GitHub has it, it merges main in (commit checks leave merges alone, and the
# pull request is squashed), so what was edited by hand on the branch stays; a conflict stops it,
# with the merge undone. Then it gathers X.Y.Z's section of CHANGELOG.md again, from the entries it
# was made from and those new on main, dated today, and does again what release-prepare wrote from
# the tree: Cargo.lock, the docs' kept outputs and the pages' version lines, what X.Y.Z takes in
# tests/released, and the newest contract pin alone. A section edited by hand since release-prepare
# wrote it isn't gathered again: it stops, saying so. It commits that as "chore(release): refresh
# X.Y.Z onto main", checks it with `release-check.sh --no-build` and pushes the branch, a fast
# forward.
set -eu
usage() {
  sed -n '6s/^# *//p' "$0" >&2
  exit 2
}
cd "$(dirname "$0")/.."
[ "$#" -eq 1 ] || usage
version=$1
printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || usage
branch=release-$version
refuse() {
  echo "release-refresh: $1" >&2
  exit 1
}

[ "$(git branch --show-current)" = "$branch" ] || refuse "switch to $branch first: git switch $branch"
[ -z "$(git status --porcelain)" ] || refuse "the tree has changes: commit or stash them first"
git fetch --quiet origin main "$branch"
[ "$(git rev-parse HEAD)" = "$(git rev-parse "origin/$branch")" ] ||
  refuse "$branch isn't as GitHub has it: git pull --ff-only, or push what's here first"
base=$(git merge-base HEAD origin/main)
if [ "$base" = "$(git rev-parse origin/main)" ]; then
  echo "release-refresh: $branch already has main, $(git rev-parse --short origin/main)"
  exit 0
fi

tmp=$(mktemp -d)
cleanup() {
  git worktree remove --force "$tmp/base" 2> /dev/null || true
  rm -rf "$tmp"
}
trap cleanup EXIT

# The section as release-prepare wrote it: from the entries at the branch's base, on its date.
heading=$(grep -m 1 "^## $version (" CHANGELOG.md) || refuse "CHANGELOG.md has no $version section: run release-prepare"
date=$(printf '%s\n' "$heading" | sed 's/^## [^(]*(\(.*\))$/\1/')
awk -v heading="$heading" '
  $0 == heading { inside = 1 }
  inside && /^## / && $0 != heading { exit }
  inside { print }
' CHANGELOG.md | awk '{ lines[NR] = $0 } END { n = NR; while (n > 0 && lines[n] == "") n--; for (i = 1; i <= n; i++) print lines[i] }' > "$tmp/section"
git worktree add --quiet --detach "$tmp/base" "$base"
(cd "$tmp/base" && sh scripts/changelog.sh preview "$version" "$date") > "$tmp/expected"
cmp -s "$tmp/section" "$tmp/expected" ||
  refuse "CHANGELOG.md's $version section was edited by hand since release-prepare wrote it, so it isn't gathered again: merge main in and add its new entries by hand"
gathered=$(git diff --name-only --diff-filter=D "$base" HEAD -- changes)

if ! git merge --quiet --no-edit origin/main > "$tmp/merge" 2>&1; then
  cat "$tmp/merge" >&2
  git merge --abort
  refuse "main doesn't merge into $branch without a conflict: put it right by hand"
fi

# The section again: the entries it was gathered from, back where they were, and main's new ones.
awk -v heading="$heading" '
  $0 == heading { skip = 1; next }
  skip && /^## / { skip = 0 }
  !skip { print }
' CHANGELOG.md > "$tmp/CHANGELOG.md"
cat "$tmp/CHANGELOG.md" > CHANGELOG.md
# shellcheck disable=SC2086 # one word a file
[ -z "$gathered" ] || git checkout --quiet "$base" -- $gathered
sh scripts/changelog.sh release "$version"

# What release-prepare wrote from the tree, written again from the tree main changed.
cargo update --quiet --workspace --offline
echo "release-refresh: the docs' kept outputs, with MUTASTIC_DOCS_WRITE=1 cargo test --test docs and e2e::docs::"
MUTASTIC_DOCS_WRITE=1 cargo test --quiet --locked --test docs
MUTASTIC_DOCS_WRITE=1 cargo test --quiet --locked --test e2e -- e2e::docs::
# shellcheck disable=SC2016 # $1 is perl's
git ls-files 'docs/*.md' | xargs perl -pi -e \
  's/^(mutastic|Rust edition) \d+\.\d+\.\d+(?=( · |, built in$|$))/$1 '"$version"'/'
major=${version%%.*}
if [ "$major" -ge 1 ]; then
  echo "release-refresh: what $version takes, with MUTASTIC_RELEASED_WRITE=1 cargo test --test compat"
  MUTASTIC_RELEASED_WRITE=1 cargo test --quiet --locked --test compat
fi
sh scripts/pin-contract.sh prune

git add -A
git commit --quiet -m "chore(release): refresh $version onto main" -m "Main merged in at $(git rev-parse --short origin/main), and $version's section gathered again
from its entries and main's new ones, with what the release commit
writes from the tree written again."
sh scripts/release-check.sh --no-build "$version" ||
  refuse "put right what release-check lists, on $branch, then push it yourself"
git push --quiet origin "$branch"
echo "release-refresh: $branch has main, $(git rev-parse --short origin/main), and is pushed"
