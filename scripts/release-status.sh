#!/bin/sh
# Every gate a release waits on, across both editions, in one view: one line a gate, ready,
# waiting or failing, with the run or the link to act on. `just release-status X.Y.Z` runs it,
# the same verb in mutastic and mutastic-rs, which keep this file the same.
#
#   scripts/release-status.sh X.Y.Z
#
# - the Java edition's Nightly, on main;
# - both editions' corpus on main, and the Java edition's on the candidate (corpus.yml run with
#   version vX.Y.Z-rc1, or on release-X.Y.Z);
# - both candidates (candidate-run.yml on release-X.Y.Z), on the release branch's head;
# - release-check in each repository: the release pull request's checks, which run it;
# - each repository's `stage` and `release` environments: the release's required reviewer, and
#   deployments only from v* tags;
# - each repository's `release tags` ruleset, and whether it's enforced;
# - Central's month: its Usage Center needs a sign-in, so this counts the Java releases published
#   this month and links it;
# - the editions' contract, for each edition: its release rule (docs/scripts/contract.mjs release,
#   from mutastic main), and the pending entries planned for X.Y.Z.
#
# It reads only, through `gh api` (GETs), and never dispatches, approves or changes anything. It
# exits 0 when every gate is ready, 1 when one waits or fails, 2 on a usage mistake. Needs gh,
# signed in, jq and node.
set -u
usage() {
  sed -n '6s/^# *//p' "$0" >&2
  exit 2
}
[ "$#" -eq 1 ] || usage
version=$1
if ! printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+'; then
  echo "release-status: '$version' isn't a version, X.Y.Z" >&2
  exit 2
fi
for tool in gh jq; do
  command -v "$tool" > /dev/null || { echo "release-status: $tool isn't on the PATH" >&2; exit 2; }
done

java=mutastic/mutastic
rust=mutastic/mutastic-rs
branch=release-$version
# The month Central counts in, UTC; MUTASTIC_STATUS_MONTH (YYYY-MM) sets it, for tests.
month=${MUTASTIC_STATUS_MONTH:-$(date -u +%Y-%m)}
usage_center=https://central.sonatype.com/publishing/usage
case $version in
  *.0) rust_commit=" <the Rust release commit>" ;;
  *) rust_commit= ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
blocked=0
gates=0

# line <ready|waiting|failing> <gate> <what, with its run or link>
line() {
  gates=$((gates + 1))
  [ "$1" = ready ] || blocked=$((blocked + 1))
  printf '%-8s %-30s %s\n' "$1" "$2" "$3"
}

# get <path> <file>: GitHub's answer, read only. On a failure the file holds what gh said.
get() {
  gh api -H 'Accept: application/vnd.github+json' "$1" > "$2" 2> "$tmp/err" || {
    cat "$tmp/err" > "$2"
    return 1
  }
}

# unread <file>: what gh said when a get failed, on one line.
unread() {
  tr '\n' ' ' < "$1" | sed 's/ *$//'
}

# Short forms of a run, for its line: "run <id> on <sha7>, <YYYY-MM-DD>: <url>".
run_jq='"run \(.id) on \(.head_sha[0:7]), \(.created_at[0:10]): \(.html_url)"'
decided_jq='[.[] | select(.status == "completed" and (.conclusion | IN("success", "failure", "timed_out")))][0] // empty'

# runs <gate> <file of runs> <what to run when there's none> [<repo>]: the newest run that
# finished green or red says the state; one still going or cancelled waits. With a repository,
# the runs are main's, and the line says how far main has moved since.
runs() {
  gate=$1
  file=$2
  hint=$3
  decided=$(jq -r "$decided_jq"' | .conclusion + " " + '"$run_jq" "$file")
  newest=$(jq -r '.[0] // empty | .status + " " + (.conclusion // "-") + " " + '"$run_jq" "$file")
  note=
  case $newest in
    "completed cancelled"*) [ -z "$decided" ] || note=" (the newest, run $(jq -r '.[0].id' "$file"), was cancelled)" ;;
    completed*) ;;
    ?*) note=" (another is ${newest%% *}: ${newest##*: })" ;;
  esac
  if [ -n "$decided" ] && [ -n "${4:-}" ]; then
    sha=$(jq -r "$decided_jq | .head_sha" "$file")
    if get "repos/$4/compare/$sha...main" "$tmp/compare"; then
      ahead=$(jq -r .ahead_by "$tmp/compare")
      [ "$ahead" = 0 ] || note="$note; main is $ahead commits on"
    fi
  fi
  case $decided in
    success*) line ready "$gate" "green, ${decided#success }$note" ;;
    failure* | timed_out*) line failing "$gate" "red, ${decided#* }$note" ;;
    *)
      if [ -z "$newest" ]; then
        line waiting "$gate" "no run yet: $hint"
      elif [ "${newest%% *}" != completed ]; then
        line waiting "$gate" "running, ${newest#* * }"
      else
        line waiting "$gate" "${newest#* }; none finished green or red: $hint"
      fi
      ;;
  esac
}

# workflow_runs <repo> <workflow> <query> <file>: its runs, newest first, as a list.
workflow_runs() {
  get "repos/$1/actions/workflows/$2/runs?$3" "$tmp/answer" && jq '.workflow_runs' "$tmp/answer" > "$4"
}

echo "release-status: $version, both editions, as GitHub has them now"

# The Nightly, on main.
if workflow_runs "$java" nightly.yml "branch=main&per_page=20" "$tmp/runs"; then
  runs "Nightly" "$tmp/runs" "gh workflow run nightly.yml -R $java" "$java"
else
  line failing "Nightly" "couldn't read its runs: $(unread "$tmp/answer")"
fi

# The corpus on main: the nightly ones, not a run on another version.
for repo in "$java" "$rust"; do
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  if workflow_runs "$repo" corpus.yml "branch=main&per_page=30" "$tmp/all"; then
    jq '[.[] | select(.display_title == "Corpus")]' "$tmp/all" > "$tmp/runs"
    runs "corpus, $name" "$tmp/runs" "gh workflow run corpus.yml -R $repo" "$repo"
  else
    line failing "corpus, $name" "couldn't read its runs: $(unread "$tmp/answer")"
  fi
done

# The Java corpus on the candidate: named by corpus.yml's run-name, or run on the release branch.
if workflow_runs "$java" corpus.yml "event=workflow_dispatch&per_page=50" "$tmp/all"; then
  jq --arg version "$version" --arg branch "$branch" '[.[] | select(.head_branch == $branch
      or (.display_title | test("^Corpus on v?" + ($version | gsub("\\."; "\\.")) + "(-rc[0-9]+)?$")))]' \
    "$tmp/all" > "$tmp/runs"
  runs "corpus on the candidate, Java" "$tmp/runs" \
    "gh workflow run corpus.yml -R $java -f version=v$version-rc1, or --ref $branch"
else
  line failing "corpus on the candidate, Java" "couldn't read its runs: $(unread "$tmp/answer")"
fi

# Each repository's release pull request, newest first: its number, state and head, for the
# candidate and release-check. Saved as $tmp/pr-<Name>.
for repo in "$java" "$rust"; do
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  if get "repos/$repo/pulls?state=all&head=${repo%%/*}:$branch&per_page=5" "$tmp/answer"; then
    jq '.[0] // empty' "$tmp/answer" > "$tmp/pr-$name"
  else
    unread "$tmp/answer" > "$tmp/pr-$name-unread"
    : > "$tmp/pr-$name"
  fi
done

# The candidates, on the release branch, and on its head as the pull request has it now.
for repo in "$java" "$rust"; do
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  gate="candidate, $name"
  if ! workflow_runs "$repo" candidate-run.yml "branch=$branch&per_page=20" "$tmp/runs"; then
    line failing "$gate" "couldn't read its runs: $(unread "$tmp/answer")"
    continue
  fi
  head=$(jq -r '.head.sha // empty' "$tmp/pr-$name")
  ran=$(jq -r '[.[] | select(.status == "completed" and (.conclusion == "success" or .conclusion == "failure"))][0].head_sha // empty' "$tmp/runs")
  if [ -n "$head" ] && [ -n "$ran" ] && [ "$head" != "$ran" ]; then
    jq --arg head "$head" '[.[] | select(.head_sha == $head)]' "$tmp/runs" > "$tmp/on-head"
    if [ "$(jq length "$tmp/on-head")" -eq 0 ]; then
      line waiting "$gate" "ran on ${ran%"${ran#???????}"}, and $branch has moved to ${head%"${head#???????}"}: gh workflow run candidate-run.yml -R $repo --ref $branch"
      continue
    fi
    cp "$tmp/on-head" "$tmp/runs"
  fi
  runs "$gate" "$tmp/runs" "gh workflow run candidate-run.yml -R $repo --ref $branch"
done

# release-check, through the release pull request's checks, which run it.
for repo in "$java" "$rust"; do
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  gate="release-check, $name"
  prepare="just release-prepare $version"
  [ "$name" = Java ] && prepare="$prepare$rust_commit"
  if [ -f "$tmp/pr-$name-unread" ]; then
    line failing "$gate" "couldn't read its pull requests: $(cat "$tmp/pr-$name-unread")"
    continue
  fi
  if [ ! -s "$tmp/pr-$name" ]; then
    line waiting "$gate" "no release pull request yet, from $branch: $prepare"
    continue
  fi
  number=$(jq -r .number "$tmp/pr-$name")
  url=$(jq -r .html_url "$tmp/pr-$name")
  if [ "$(jq -r '.merged_at // empty' "$tmp/pr-$name")" != "" ]; then
    line ready "$gate" "#$number merged, the merge queue's run included: $url"
    continue
  fi
  if [ "$(jq -r .state "$tmp/pr-$name")" = closed ]; then
    line failing "$gate" "#$number was closed without merging: reopen it, or $prepare again: $url"
    continue
  fi
  sha=$(jq -r .head.sha "$tmp/pr-$name")
  if ! get "repos/$repo/commits/$sha/check-runs?per_page=100" "$tmp/answer"; then
    line failing "$gate" "couldn't read #$number's checks: $(unread "$tmp/answer")"
    continue
  fi
  red=$(jq -r '[.check_runs[] | select(.status == "completed" and (.conclusion | IN("success", "skipped", "neutral") | not)) | .name] | unique | join(", ")' "$tmp/answer")
  going=$(jq -r '[.check_runs[] | select(.status != "completed") | .name] | unique | join(", ")' "$tmp/answer")
  total=$(jq -r '.check_runs | length' "$tmp/answer")
  if [ -n "$red" ]; then
    line failing "$gate" "#$number's checks failed: $red: $url"
  elif [ -n "$going" ]; then
    line waiting "$gate" "#$number's checks are running: $going: $url"
  elif [ "$total" -eq 0 ]; then
    line waiting "$gate" "#$number has no checks yet: $url"
  elif [ "$(jq -r .draft "$tmp/pr-$name")" = true ]; then
    line waiting "$gate" "#$number is green but a draft: read the pages it stamped, then mark it ready: $url"
  else
    line ready "$gate" "#$number is green, $total checks: $url"
  fi
done

# The environments: `release` holds the publish behind its required reviewer; each deploys from
# v* tags only. The Java edition stages in `stage`, before the approval.
for target in "$java stage" "$java release" "$rust release"; do
  repo=${target% *}
  environment=${target#* }
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  gate="$environment environment, $name"
  settings="https://github.com/$repo/settings/environments"
  if ! get "repos/$repo/environments/$environment" "$tmp/answer"; then
    if grep -q 'HTTP 404' "$tmp/answer"; then
      line failing "$gate" "there's none: make it (RELEASING.md, Once): $settings"
    else
      line failing "$gate" "couldn't read it: $(unread "$tmp/answer")"
    fi
    continue
  fi
  reviewers=$(jq -r '[.protection_rules[]? | select(.type == "required_reviewers") | .reviewers[]?.reviewer | (.login // .slug // .name)] | join(", ")' "$tmp/answer")
  custom=$(jq -r '.deployment_branch_policy.custom_branch_policies // false' "$tmp/answer")
  policies=
  if [ "$custom" = true ]; then
    if get "repos/$repo/environments/$environment/deployment-branch-policies" "$tmp/policies"; then
      policies=$(jq -r '[.branch_policies[] | "\(.type // "branch"):\(.name)"] | join(", ")' "$tmp/policies")
    else
      line failing "$gate" "couldn't read its deployment policies: $(unread "$tmp/policies")"
      continue
    fi
  fi
  if [ "$environment" = release ] && [ -z "$reviewers" ]; then
    line failing "$gate" "no required reviewer, so its publish refuses: add one: $settings"
  elif [ "$policies" != "tag:v*" ]; then
    line failing "$gate" "deploys from ${policies:-any branch or tag}, not v* tags alone: $settings"
  elif [ -n "$reviewers" ]; then
    line ready "$gate" "reviewer $reviewers, v* tags only"
  else
    line ready "$gate" "no reviewer, as it stages before the approval; v* tags only"
  fi
done

# The `release tags` ruleset: only Brian creates, moves or deletes a v* tag.
for repo in "$java" "$rust"; do
  name=Java
  [ "$repo" = "$rust" ] && name=Rust
  gate="release tags ruleset, $name"
  settings="https://github.com/$repo/settings/rules"
  if ! get "repos/$repo/rulesets?per_page=100" "$tmp/answer"; then
    line failing "$gate" "couldn't read the rulesets: $(unread "$tmp/answer")"
    continue
  fi
  id=$(jq -r '[.[] | select(.name == "release tags" and .target == "tag")][0].id // empty' "$tmp/answer")
  if [ -z "$id" ]; then
    line failing "$gate" "there's none: a tag ruleset on v* (RELEASING.md, Once): $settings"
    continue
  fi
  if ! get "repos/$repo/rulesets/$id" "$tmp/ruleset"; then
    line failing "$gate" "couldn't read it: $(unread "$tmp/ruleset")"
    continue
  fi
  covers=$(jq -r '(.conditions.ref_name.include // []) | index("refs/tags/v*") != null' "$tmp/ruleset")
  rules=$(jq -r '[.rules[].type] as $have | ["creation", "update", "deletion"] - $have | join(", ")' "$tmp/ruleset")
  enforcement=$(jq -r .enforcement "$tmp/ruleset")
  if [ "$covers" != true ]; then
    line failing "$gate" "doesn't cover refs/tags/v*: $settings/$id"
  elif [ -n "$rules" ]; then
    line failing "$gate" "doesn't restrict $rules: $settings/$id"
  elif [ "$enforcement" != active ]; then
    line waiting "$gate" "enforcement is $enforcement: set it to Active: $settings/$id"
  else
    line ready "$gate" "active on v* tags"
  fi
done

# Central's month. Its usage is read only signed in, so the count is the Java releases published.
month_name=$(printf '%s\n' "$month" | awk -F- '{ split("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec", m, " "); print m[$2 + 0] " " $1 }')
if get "repos/$java/releases?per_page=30" "$tmp/answer"; then
  jq --arg month "$month" '[.[] | select(.draft == false and .prerelease == false
      and ((.published_at // "") | startswith($month)))] | sort_by(.published_at)' "$tmp/answer" > "$tmp/month"
  count=$(jq length "$tmp/month")
  latest=$(jq -r '.[-1].tag_name // empty' "$tmp/month")
  if [ "$count" -eq 0 ]; then
    line ready "Central's month" "no Java release yet in $month_name; its usage needs a sign-in, so isn't read: $usage_center"
  else
    releases="releases"
    [ "$count" -eq 1 ] && releases="release"
    line waiting "Central's month" "$count Java $releases in $month_name already, the latest $latest, about 244 files each; its usage needs a sign-in: read it before another: $usage_center"
  fi
else
  line failing "Central's month" "couldn't read the Java releases: $(unread "$tmp/answer"); usage: $usage_center"
fi

# The editions' contract, from mutastic main: the release rule, and what's planned for this one.
contract_ok=true
for path in docs/scripts/contract.mjs docs/public/contract/v1.json; do
  if ! gh api -H 'Accept: application/vnd.github.raw' "repos/$java/contents/$path?ref=main" \
    > "$tmp/$(basename "$path")" 2> "$tmp/err"; then
    contract_ok=false
    line failing "contract" "couldn't read $path from $java main: $(unread "$tmp/err")"
    break
  fi
done
if [ "$contract_ok" = true ] && ! command -v node > /dev/null; then
  contract_ok=false
  line failing "contract" "node isn't on the PATH, and the contract's release rule needs it"
fi
if [ "$contract_ok" = true ]; then
  for edition in java rust; do
    name=Java
    [ "$edition" = rust ] && name=Rust
    gate="contract, $name"
    if ! node "$tmp/contract.mjs" release "$edition" "$version" --contract "$tmp/v1.json" > "$tmp/rule" 2>&1; then
      found=$(sed -n 's/^  - //p' "$tmp/rule")
      first=$(printf '%s\n' "$found" | head -n 1)
      count=$(printf '%s\n' "$found" | grep -c . || true)
      line failing "$gate" "the release rule fails, $count to fix: ${first:-$(unread "$tmp/rule")}"
      continue
    fi
    planned=$(jq -r --arg edition "$edition" --arg version "$version" '
      [.differences[] | select(.editions[$edition]? | (.kind == "pending" and .target == $version))
        | {id, issue: .editions[$edition].issue}]
      | group_by(.issue) | map((map(.id) | join(", ")) + " (" + .[0].issue + ")") | join("; ")' "$tmp/v1.json")
    if [ -n "$planned" ]; then
      line waiting "$gate" "pending, planned for $version: $planned: finish them, or move their target"
    else
      line ready "$gate" "nothing pending for $version, and the release rule passes"
    fi
  done
fi

if [ "$blocked" -eq 0 ]; then
  echo "release-status: $version is ready, all $gates gates"
  exit 0
fi
echo "release-status: $version waits on $blocked of $gates gates"
exit 1
