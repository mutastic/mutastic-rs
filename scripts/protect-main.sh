#!/bin/sh
# Main's branch protection, kept here so it can be read, reviewed and applied again, as
# proptastic-swift and proptastic-rs keep theirs:
#
#   scripts/protect-main.sh          # apply it (needs admin on the repo, through gh)
#   scripts/protect-main.sh --check  # say whether main is protected as below; exit 1 if not
#
# Every change reaches main through a pull request whose required checks passed, admins
# included, and main can't be force-pushed or deleted. The required checks are CI's tests on
# Linux, macOS and Windows, the build on the oldest toolchain (`msrv`), the dependency check
# (`deny`), the commit checks, and `mutants`, the Mutants workflow's job that passes only when
# every share of the change's mutants passed. The shares themselves, `mutants (<crate> <n>/<m>)`,
# aren't required: their names change with the change. Neither is the weekly Self run, which
# pull requests don't run. Each check is pinned to GitHub Actions (app 15368), so a status from
# anywhere else can't stand in for it. A job renamed in a workflow must be renamed here too, or
# no pull request can merge.
#
# The merge queue is a ruleset, not branch protection: applying this leaves it as it is, and
# --check says if main has none, as every required check must also run on `merge_group`.
set -eu
repo=${REPO:-mutastic/mutastic-rs}
actions=15368
checks='test (ubuntu-latest)
test (macos-latest)
windows
msrv
deny
mutants
messages
squash-title'

wanted=$(printf '%s\n' "$checks" | sort)

if [ "${1:-}" = --check ]; then
  live=$(gh api "repos/$repo/branches/main/protection" 2> /dev/null) || {
    echo "main isn't protected: run scripts/protect-main.sh"
    exit 1
  }
  have=$(printf '%s' "$live" | jq -r '.required_status_checks.checks[].context' | sort)
  apps=$(printf '%s' "$live" | jq -r '[.required_status_checks.checks[].app_id] | unique | join(" ")')
  admins=$(printf '%s' "$live" | jq -r '.enforce_admins.enabled')
  force=$(printf '%s' "$live" | jq -r '.allow_force_pushes.enabled')
  deletions=$(printf '%s' "$live" | jq -r '.allow_deletions.enabled')
  reviews=$(printf '%s' "$live" | jq -r '.required_pull_request_reviews != null')
  queue=$(gh api "repos/$repo/rules/branches/main" --jq '[.[].type] | index("merge_queue") != null')
  bad=0
  [ "$have" = "$wanted" ] || { printf 'required checks are:\n%s\nnot:\n%s\n' "$have" "$wanted"; bad=1; }
  [ "$apps" = "$actions" ] || { echo "checks come from app $apps, not GitHub Actions ($actions)"; bad=1; }
  [ "$admins" = true ] || { echo "admins aren't held to it"; bad=1; }
  [ "$force" = false ] || { echo "main can be force-pushed"; bad=1; }
  [ "$deletions" = false ] || { echo "main can be deleted"; bad=1; }
  [ "$reviews" = true ] || { echo "main takes pushes without a pull request"; bad=1; }
  [ "$queue" = true ] || { echo "main has no merge queue ruleset"; bad=1; }
  [ "$bad" = 0 ] && echo "main is protected as scripts/protect-main.sh says"
  exit "$bad"
fi

body=$(printf '%s\n' "$checks" | jq -R --argjson app "$actions" -s '{
  required_status_checks: {
    strict: false,
    checks: [split("\n")[] | select(length > 0) | {context: ., app_id: $app}]
  },
  enforce_admins: true,
  required_pull_request_reviews: {required_approving_review_count: 0},
  restrictions: null,
  allow_force_pushes: false,
  allow_deletions: false
}')
printf '%s' "$body" | gh api -X PUT "repos/$repo/branches/main/protection" --input - > /dev/null
echo "main on $repo now needs:"
printf '%s\n' "$checks" | sed 's/^/  /'
