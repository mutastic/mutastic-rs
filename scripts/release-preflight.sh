#!/bin/sh
# What has to hold before a release is prepared, checked before anything builds, so a release
# isn't refused at its end for something a minute could have found: release-prepare runs it
# first, and stops with what to put right. 1.4.0's publish was refused after a 40-minute build,
# as the `release` environment had no reviewer.
#
#   scripts/release-preflight.sh X.Y.Z
#
# - the `release` environment has a required reviewer, and deploys only from v* tags;
# - the `release tags` ruleset is there, on v*, restricting creating, moving and deleting a tag
#   (while it isn't enforced, it says so and goes on);
# - the secrets the release workflow reads are there, by name, in the environment of the job
#   that reads them, or the repository's: their values are never read. It reads none now.
#
# The Java edition's preflight also checks its samples built to be refused against its
# candidate's list, and its every-key mutastic.yaml; here the candidate refuses every refusal, as
# no fixture is built to be refused, and tests/released keeps the configured fixture's file.
#
# It reads GitHub through `gh api` (GETs) and this tree, and writes nothing.
set -u
usage() {
  sed -n '7s/^# *//p' "$0" >&2
  exit 2
}
[ "$#" -eq 1 ] || usage
version=$1
if ! printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+'; then
  echo "release-preflight: '$version' isn't a version, X.Y.Z" >&2
  exit 2
fi
cd "$(dirname "$0")/.." || exit 2

repo=mutastic/mutastic-rs
settings=https://github.com/$repo/settings
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
: > "$tmp/problems"

problem() {
  printf '%s\n' "$*" >> "$tmp/problems"
}

# get <path> <file>: GitHub's answer, read only. On a failure the file holds what gh said.
get() {
  gh api -H 'Accept: application/vnd.github+json' "$1" > "$2" 2> "$tmp/err" || {
    tr '\n' ' ' < "$tmp/err" > "$2"
    return 1
  }
}

for tool in gh jq git; do
  command -v "$tool" > /dev/null || { echo "release-preflight: $tool isn't on the PATH" >&2; exit 1; }
done

echo "release-preflight: the environments, the tag ruleset and the secrets, from GitHub"
# shellcheck disable=SC2043 # one environment here; the Java edition has two
for environment in release; do
  if ! get "repos/$repo/environments/$environment" "$tmp/environment"; then
    if grep -q 'HTTP 404' "$tmp/environment"; then
      problem "there's no $environment environment: make it, as RELEASING.md's Each release says: $settings/environments"
    else
      problem "couldn't read the $environment environment: $(cat "$tmp/environment")"
    fi
    continue
  fi
  reviewers=$(jq -r '[.protection_rules[]? | select(.type == "required_reviewers") | .reviewers[]?] | length' "$tmp/environment")
  if [ "$environment" = release ] && [ "$reviewers" -eq 0 ]; then
    problem "the release environment has no required reviewer, so nothing would publish: add one under Settings, Environments, release: $settings/environments"
  fi
  policies=
  if [ "$(jq -r '.deployment_branch_policy.custom_branch_policies // false' "$tmp/environment")" = true ]; then
    if get "repos/$repo/environments/$environment/deployment-branch-policies" "$tmp/policies"; then
      policies=$(jq -r '[.branch_policies[] | "\(.type // "branch"):\(.name)"] | join(", ")' "$tmp/policies")
    else
      problem "couldn't read the $environment environment's deployment policies: $(cat "$tmp/policies")"
      continue
    fi
  fi
  if [ "$policies" != "tag:v*" ]; then
    problem "the $environment environment deploys from ${policies:-any branch or tag}, not v* tags alone: give it the one tag policy v*: $settings/environments"
  fi
done

if get "repos/$repo/rulesets?per_page=100" "$tmp/rulesets"; then
  id=$(jq -r '[.[] | select(.name == "release tags" and .target == "tag")][0].id // empty' "$tmp/rulesets")
  if [ -z "$id" ]; then
    problem "there's no release tags ruleset: a tag ruleset named release tags on v*, restricting creations, updates and deletions, Brian able to bypass it (RELEASING.md, Each release): $settings/rules"
  elif get "repos/$repo/rulesets/$id" "$tmp/ruleset"; then
    if [ "$(jq -r '(.conditions.ref_name.include // []) | index("refs/tags/v*") != null' "$tmp/ruleset")" != true ]; then
      problem "the release tags ruleset doesn't cover refs/tags/v*: $settings/rules/$id"
    fi
    left=$(jq -r '[.rules[].type] as $have | ["creation", "update", "deletion"] - $have | join(", ")' "$tmp/ruleset")
    [ -z "$left" ] || problem "the release tags ruleset doesn't restrict $left: $settings/rules/$id"
    enforcement=$(jq -r .enforcement "$tmp/ruleset")
    if [ "$enforcement" != active ]; then
      echo "release-preflight: the release tags ruleset is $enforcement, so anyone who can push may push a v* tag; set it Active before the tag: $settings/rules/$id"
    fi
  else
    problem "couldn't read the release tags ruleset: $(cat "$tmp/ruleset")"
  fi
else
  problem "couldn't read the rulesets: $(cat "$tmp/rulesets")"
fi

# The secrets each job reads, by its environment ("-" for none): "<environment> <name>".
awk '
  /^  [A-Za-z0-9_-]+:[[:space:]]*$/ { environment = "-" }
  /^    environment:[[:space:]]*[A-Za-z0-9_-]+/ { environment = $2 }
  {
    rest = $0
    while (match(rest, /secrets\.[A-Za-z0-9_]+/)) {
      name = substr(rest, RSTART + 8, RLENGTH - 8)
      if (name != "GITHUB_TOKEN") print (environment == "" ? "-" : environment), name
      rest = substr(rest, RSTART + RLENGTH)
    }
  }
' .github/workflows/release.yml | sort -u > "$tmp/needed"
if get "repos/$repo/actions/secrets?per_page=100" "$tmp/repository"; then
  jq -r '.secrets[].name' "$tmp/repository" > "$tmp/have--"
else
  problem "couldn't read the repository's secrets: $(cat "$tmp/repository")"
  : > "$tmp/have--"
fi
# shellcheck disable=SC2013 # environment names are words
for environment in $(cut -d' ' -f1 "$tmp/needed" | sort -u | grep -vx -- -); do
  if get "repos/$repo/environments/$environment/secrets?per_page=100" "$tmp/secrets"; then
    jq -r '.secrets[].name' "$tmp/secrets" | cat - "$tmp/have--" > "$tmp/have-$environment"
  else
    grep -q 'HTTP 404' "$tmp/secrets" || problem "couldn't read the $environment environment's secrets: $(cat "$tmp/secrets")"
    cp "$tmp/have--" "$tmp/have-$environment"
  fi
done
while read -r environment name; do
  if ! grep -qxF "$name" "$tmp/have-$environment"; then
    if [ "$environment" = - ]; then
      problem "the repository has no secret $name, which the release's workflows read"
    else
      problem "the $environment environment has no secret $name, which its jobs read: gh secret set $name --env $environment --repo $repo (RELEASING.md)"
    fi
  fi
done < "$tmp/needed"

count=$(wc -l < "$tmp/problems" | tr -d ' ')
if [ "$count" -eq 0 ]; then
  echo "release-preflight: nothing found that would stop $version"
  exit 0
fi
echo "release-preflight: $count to put right before $version is prepared:" >&2
sed 's/^/  - /' "$tmp/problems" >&2
exit 1
