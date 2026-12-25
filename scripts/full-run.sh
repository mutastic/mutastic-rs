#!/bin/sh
# Stops a release whose commit hasn't passed on every system. Pull requests run on no Mac, so
# before a tag each workflow named must have a run by hand, or the nightly's, that passed on the
# release's exact commit. It reads only GitHub's list of runs, and needs gh and GITHUB_REPOSITORY.
#
#   scripts/full-run.sh <commit> <workflow>...   # scripts/full-run.sh "$GITHUB_SHA" ci.yml
set -eu
commit=$1
shift
missing=0
for workflow in "$@"; do
  url=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$workflow/runs?head_sha=$commit&status=success" \
    --jq '[.workflow_runs[] | select(.event == "workflow_dispatch" or .event == "schedule")][0].html_url // ""')
  if [ -n "$url" ]; then
    echo "$workflow passed on every system: $url"
  else
    echo "$workflow has no full run that passed on $commit. Run it on that commit:" >&2
    echo "  gh workflow run $workflow --ref <a branch at the commit, main if it still is>" >&2
    missing=1
  fi
done
[ "$missing" -eq 0 ] || echo "Once each has passed, rerun this job." >&2
exit "$missing"
