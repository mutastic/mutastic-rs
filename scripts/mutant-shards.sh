#!/bin/sh
# The shares a change's mutants run in, a crate at a time, for the Mutants workflow's jobs on a pull
# request or a merge queue entry, as proptastic-rs counts its own:
#
#   sh scripts/mutant-shards.sh BASE    # e.g. origin/main
#
# It prints `shards=` and a JSON list of {crate, shard, shards}, for $GITHUB_OUTPUT, and a line a
# crate to stderr. A crate whose Rust files the change doesn't touch gets no share, so no job. One
# it touches gets a share for every 8 mutants on its changed lines, at least 1 and at most 6, so
# each ends inside its job's 30 minutes. Most of a share of crates/mutastic is fixed: it builds
# the crate, about 2 minutes, and runs its 476 tests once for coverage, 13 to 19 minutes, before
# its first mutant. Its mutants then take 30 to 45 s each with 2 workers, as many run to their
# timeout. On 21 Dec 2026 (#367, 47 mutants of report.rs), two shares of 22 and 25 were cut at
# 30 minutes and took 27m44s, four of 10 to 13 took 18m49s to 29m53s, and six of 5 to 9, at 8 a
# share, took 18m11s to 25m03s. A change with more than 48 mutants in a crate overfills its 6
# shares, and they may be cut at their time.
#
# The count only sizes the shares. What runs is still `mutastic run --since`, which finds the
# mutants itself, so a crate whose changed files hold none still gets its one share. mutastic's
# mutants command doesn't take --since, so the changed lines are read from git here as --since
# reads them: from the merge-base of HEAD and BASE to the working tree.
set -eu

base=$1
per=8
most=6
since=$(git merge-base HEAD "$base")
list=$(mktemp)
ranges=$(mktemp)
trap 'rm -f "$list" "$ranges"' EXIT

shards='[]'
for dir in crates/*/; do
  crate=${dir#crates/}
  crate=${crate%/}
  # Only Rust files hold mutants: a crate whose change is its manifest, its README or its
  # baseline has none to run.
  git diff --quiet "$since" -- "$dir*.rs" && continue
  # Each changed hunk's new lines, as path:first:last; a hunk that only removes lines has none.
  git diff -U0 --no-color --no-ext-diff --no-renames "$since" -- "$dir*.rs" | awk '
    /^\+\+\+ b\// { file = substr($2, 3) }
    /^@@/ {
      split($3, new, ",")
      first = substr(new[1], 2)
      count = (new[2] == "" ? 1 : new[2])
      if (count > 0) print file ":" first ":" first + count - 1
    }' > "$ranges"
  mutastic mutants "$dir" > "$list"
  # A mutant's path is the workspace's or the crate's: either is the end of git's.
  mutants=$(awk -F: '
    NR == FNR { file[NR] = $1; first[NR] = $2; last[NR] = $3; n = NR; next }
    $1 ~ /^m[0-9a-f]+ / {
      split($0, words, " ")
      split(words[2], at, ":")
      for (i = 1; i <= n; i++) {
        tail = substr(file[i], length(file[i]) - length(at[1]))
        if ((file[i] == at[1] || tail == "/" at[1]) &&
            at[2] + 0 >= first[i] && at[2] + 0 <= last[i]) { count++; break }
      }
    }
    END { print count + 0 }' "$ranges" "$list")
  count=$(((mutants + per - 1) / per))
  [ "$count" -lt 1 ] && count=1
  [ "$count" -gt "$most" ] && count=$most
  echo "$crate: $mutants mutants on its changed lines, in $count shares" >&2
  shards=$(printf '%s' "$shards" | jq -c --arg crate "$crate" --argjson count "$count" \
    '. + [range(1; $count + 1) | {crate: $crate, shard: ., shards: $count}]')
done
echo "shards=$shards"
