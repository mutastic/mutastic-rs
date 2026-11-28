#!/bin/sh
# Tests the preflight release-prepare.sh runs before anything builds (release-preflight.sh),
# against a stand-in for gh and a small repository made here: one world where nothing stops a
# release and, from it, one thing at a time that would. Needs git and jq; takes a second.
#
#   sh scripts/test-release-prepare.sh
set -u
cd "$(dirname "$0")/.." || exit 2
here=$PWD

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0
fail() {
  echo "test-release-prepare: $1" >&2
  [ ! -f "$tmp/out" ] || sed 's/^/    /' "$tmp/out" >&2
  failures=$((failures + 1))
}

# The stand-in for gh: gh api [-H <header>] <path>, from $FAKE_GH/<the path, others as _>.
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_GH.calls"
[ "${1:-}" = api ] || { echo "stand-in gh: only api is a read, not $*" | tee -a "$FAKE_GH.calls" >&2; exit 3; }
shift
path=
while [ "$#" -gt 0 ]; do
  case $1 in
    -H) shift 2 ;;
    -*) echo "stand-in gh: $1 isn't a read" | tee -a "$FAKE_GH.calls" >&2; exit 3 ;;
    *) path=$1 && shift ;;
  esac
done
key=$(printf '%s' "$path" | tr -c 'A-Za-z0-9.-' '_')
if [ -f "$FAKE_GH/$key" ]; then cat "$FAKE_GH/$key"; else echo "gh: Not Found (HTTP 404)" >&2; exit 1; fi
EOF
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH"
export FAKE_GH="$tmp/gh"
repo=mutastic/mutastic-rs
answer() {
  cat > "$FAKE_GH/$(printf '%s' "$1" | tr -c 'A-Za-z0-9.-' '_')"
}
forget() {
  rm -f "$FAKE_GH/$(printf '%s' "$1" | tr -c 'A-Za-z0-9.-' '_')"
}

# A repository with a release workflow that reads one secret in the release environment.
work=$tmp/repo
mkdir -p "$work/scripts" "$work/.github/workflows"
cp scripts/release-preflight.sh "$work/scripts/"
cd "$work" || exit 2
git init -q -b main . && git config user.email test@example.com && git config user.name test
cat > .github/workflows/release.yml << 'EOF'
jobs:
  build:
    steps:
      - env:
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
  publish:
    environment: release
    steps:
      - env:
          TOKEN: ${{ secrets.SCOOP_TOKEN }}
EOF
git add -A && git commit -q -m "chore: a release workflow"

# Nothing that stops a release, as GitHub has it.
world() {
  rm -rf "$FAKE_GH" "$FAKE_GH.calls"
  mkdir -p "$FAKE_GH"
  echo '{"name":"release","protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"login":"brian"}}]}],"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' \
    | answer "repos/$repo/environments/release"
  echo '{"branch_policies":[{"name":"v*","type":"tag"}]}' \
    | answer "repos/$repo/environments/release/deployment-branch-policies"
  echo '[{"id":7,"name":"release tags","target":"tag","enforcement":"active"}]' \
    | answer "repos/$repo/rulesets?per_page=100"
  echo '{"id":7,"name":"release tags","target":"tag","enforcement":"active","conditions":{"ref_name":{"include":["refs/tags/v*"]}},"rules":[{"type":"creation"},{"type":"update"},{"type":"deletion"}]}' \
    | answer "repos/$repo/rulesets/7"
  echo '{"secrets":[{"name":"SCOOP_TOKEN"}]}' | answer "repos/$repo/environments/release/secrets?per_page=100"
  echo '{"secrets":[]}' | answer "repos/$repo/actions/secrets?per_page=100"
}

# check <what> <exit status> [<grep -E pattern the output must have>...]
check() {
  what=$1
  expected=$2
  shift 2
  sh scripts/release-preflight.sh 1.5.0 > "$tmp/out" 2>&1
  status=$?
  [ "$status" -eq "$expected" ] || { fail "$what: exit $status, not $expected"; return; }
  for pattern in "$@"; do
    grep -Eq -- "$pattern" "$tmp/out" || { fail "$what: no line matches '$pattern'"; return; }
  done
  if grep -v '^api -H ' "$FAKE_GH.calls" | grep -q .; then
    fail "$what: called gh other than to read"
  fi
  [ -z "$(git status --porcelain)" ] || fail "$what: the tree changed"
}

world
check "nothing to put right" 0 '^release-preflight: nothing found that would stop 1\.5\.0$'

world
echo '{"name":"release","protection_rules":[{"type":"branch_policy"}],"deployment_branch_policy":{"custom_branch_policies":true}}' \
  | answer "repos/$repo/environments/release"
check "a release environment with no reviewer, 1.4.0's" 1 \
  '^  - the release environment has no required reviewer, so nothing would publish: add one under Settings, Environments, release: https://github.com/mutastic/mutastic-rs/settings/environments$'

world
echo '{"branch_policies":[{"name":"main","type":"branch"}]}' \
  | answer "repos/$repo/environments/release/deployment-branch-policies"
check "a release environment deploying from a branch" 1 \
  '^  - the release environment deploys from branch:main, not v\* tags alone'

world
forget "repos/$repo/environments/release"
check "no release environment" 1 "^  - there's no release environment: make it"

world
echo '[{"id":1,"name":"Merge queue","target":"branch","enforcement":"active"}]' | answer "repos/$repo/rulesets?per_page=100"
check "no tag ruleset" 1 "^  - there's no release tags ruleset: a tag ruleset named release tags on v\*"

world
echo '{"id":7,"name":"release tags","target":"tag","enforcement":"disabled","conditions":{"ref_name":{"include":["refs/tags/*"]}},"rules":[{"type":"creation"},{"type":"update"},{"type":"deletion"}]}' \
  | answer "repos/$repo/rulesets/7"
check "a tag ruleset disabled, on other tags" 1 \
  '^release-preflight: the release tags ruleset is disabled' \
  '^  - the release tags ruleset doesn.t cover refs/tags/v\*'

world
echo '{"secrets":[]}' | answer "repos/$repo/environments/release/secrets?per_page=100"
check "a secret missing" 1 \
  '^  - the release environment has no secret SCOOP_TOKEN, which its jobs read: gh secret set SCOOP_TOKEN --env release --repo mutastic/mutastic-rs'
if grep -q GITHUB_TOKEN "$tmp/out"; then fail "a secret missing: asks for GITHUB_TOKEN"; fi

cd "$here" || exit 2
if [ "$failures" -gt 0 ]; then
  echo "test-release-prepare: $failures failed" >&2
  exit 1
fi
echo "test-release-prepare: every case passed"
