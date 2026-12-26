#!/bin/sh
# Checks this repository's docs against the editions' contract's docs requirements (decision 84):
# the files every edition has, the README's headings, links and output, CONTRIBUTING's headings,
# the latest release in CHANGELOG.md, and the doc comment lint and reference build. The check is
# the contract's shared tooling, docs/scripts/docs-check.mjs in mutastic, beside contract.mjs: this
# fetches it and the contract at the newest pin, as the contract tests read it, and runs it here.
# It fails on a requirement that doesn't hold and that the contract keeps no deviation for.
#
#   scripts/docs-check.sh
#
# The latest release is read from the tags, so a checkout needs them (CI fetches with depth 0).
# It needs node, jq and curl.
set -eu
cd "$(dirname "$0")/.."
for tool in node jq curl; do
  command -v "$tool" > /dev/null || {
    echo "docs-check: $tool isn't on the PATH, and the check needs it" >&2
    exit 1
  }
done
# The newest pin, as tests/contract/reading.rs reads it: the furthest along main, then the latest.
commit=$(jq -rs 'sort_by(.position, .date) | last | .commit' contract/pins/*.json)
raw=$(jq -r .raw contract/source.json)
tool=$(dirname "$(jq -r .tool contract/source.json)")/docs-check.mjs
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
curl --fail --silent --show-error --location --retry 3 "$raw/$commit/$(jq -r .path contract/source.json)" -o "$dir/contract.json"
curl --fail --silent --show-error --location --retry 3 "$raw/$commit/$tool" -o "$dir/docs-check.mjs"
node "$dir/docs-check.mjs" rust --contract "$dir/contract.json" --repo "$PWD"
