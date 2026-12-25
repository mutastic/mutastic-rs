#!/bin/sh
# Runs a full run's Mac jobs again when GitHub had no Mac to give them. GitHub cancels a job no
# runner takes within about 15 minutes, so on a busy night the full run ends without having tested
# a Mac. Only those jobs are run again: a job that failed, or that a person cancelled, is left as
# it is, and so is the whole run, as it needs reading. It needs gh, and GITHUB_REPOSITORY.
#
#   scripts/macs-again.sh [--dry-run] <run id>
set -eu
dry=
if [ "$1" = --dry-run ]; then
  dry=1
  shift
fi
run=$1
repo=repos/$GITHUB_REPOSITORY
# Each job that neither passed nor was skipped: its id, how it ended, and its name.
ended=$(gh api --paginate "$repo/actions/runs/$run/jobs?per_page=100" --jq '.jobs[]
  | select(.conclusion != "success" and .conclusion != "skipped")
  | [.id, .conclusion // .status, .name] | @tsv')
if [ -z "$ended" ]; then
  echo "Every job of run $run passed."
  exit 0
fi
tab=$(printf '\t')
while IFS=$tab read -r id how name; do
  if [ "$how" != cancelled ] || ! gh api "$repo/check-runs/$id/annotations" --jq '.[].message' |
    grep -q 'not acquired by Runner'; then
    echo "$name: $how, and not for want of a runner, so nothing is run again."
    exit 0
  fi
  echo "$name: no runner took it"
done <<EOF
$ended
EOF
if [ -n "$dry" ]; then
  echo "A dry run: it would run those again."
  exit 0
fi
gh run rerun "$run" --failed --repo "$GITHUB_REPOSITORY"
