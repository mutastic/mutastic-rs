#!/bin/sh
# Tests scripts/release-status.sh against a stand-in for gh that answers `gh api <path>` from
# files, one world where every gate is ready and, from it, one gate at a time waiting or failing.
# The stand-in refuses anything but a read, so the test also holds the script to reading only.
# mutastic and mutastic-rs keep this file the same, as they do the script. Needs jq and node.
#
#   sh scripts/test-release-status.sh
set -u
cd "$(dirname "$0")/.." || exit 2

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'EOF'
#!/bin/sh
# gh api [-H <header>] <path>, answered from $FAKE_GH/<the path, each other character as _>.
printf '%s\n' "$*" >> "$FAKE_GH.calls"
if [ "${1:-}" != api ]; then
  echo "stand-in gh: only api is a read, not $*" | tee -a "$FAKE_GH.calls" >&2
  exit 3
fi
shift
path=
while [ "$#" -gt 0 ]; do
  case $1 in
    -H) shift 2 ;;
    -*)
      echo "stand-in gh: $1 isn't a read" | tee -a "$FAKE_GH.calls" >&2
      exit 3
      ;;
    *) path=$1 && shift ;;
  esac
done
key=$(printf '%s' "$path" | tr -c 'A-Za-z0-9.-' '_')
if [ -f "$FAKE_GH/$key" ]; then
  cat "$FAKE_GH/$key"
else
  echo "gh: Not Found (HTTP 404)" >&2
  exit 1
fi
EOF
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH"
export FAKE_GH="$tmp/gh"
export MUTASTIC_STATUS_MONTH=2026-12

java=mutastic/mutastic
rust=mutastic/mutastic-rs
head_java=1111111111111111111111111111111111111111
head_rust=2222222222222222222222222222222222222222
main_sha=3333333333333333333333333333333333333333

# answer <path>: what the stand-in says to it, from stdin.
answer() {
  cat > "$FAKE_GH/$(printf '%s' "$1" | tr -c 'A-Za-z0-9.-' '_')"
}
# forget <path>: the stand-in says 404 to it.
forget() {
  rm -f "$FAKE_GH/$(printf '%s' "$1" | tr -c 'A-Za-z0-9.-' '_')"
}
# run_json <id> <conclusion> <sha> [<title>] [<status>]
run_json() {
  printf '{"id":%s,"status":"%s","conclusion":%s,"head_sha":"%s","head_branch":"main","display_title":"%s","created_at":"2026-12-07T03:17:00Z","html_url":"https://github.com/runs/%s"}' \
    "$1" "${5:-completed}" "$( [ "$2" = null ] && echo null || echo "\"$2\"")" "$3" "${4:-}" "$1"
}
runs() {
  printf '{"workflow_runs":[%s]}' "$1"
}

# Every gate ready.
world() {
  rm -rf "$FAKE_GH" "$FAKE_GH.calls"
  mkdir -p "$FAKE_GH"
  runs "$(run_json 11 success "$main_sha" Nightly)" | answer "repos/$java/actions/workflows/nightly.yml/runs?branch=main&per_page=20"
  runs "$(run_json 12 success "$main_sha" Corpus)" | answer "repos/$java/actions/workflows/corpus.yml/runs?branch=main&per_page=30"
  runs "$(run_json 13 success "$main_sha" Corpus)" | answer "repos/$rust/actions/workflows/corpus.yml/runs?branch=main&per_page=30"
  echo '{"ahead_by":0}' | answer "repos/$java/compare/$main_sha...main"
  echo '{"ahead_by":0}' | answer "repos/$rust/compare/$main_sha...main"
  runs "$(run_json 14 success "$head_java" "Corpus on v1.5.0-rc1"),$(run_json 15 failure "$main_sha" "Corpus on 1.4.1")" \
    | answer "repos/$java/actions/workflows/corpus.yml/runs?event=workflow_dispatch&per_page=50"
  runs "$(run_json 16 success "$head_java" "Candidate run")" \
    | answer "repos/$java/actions/workflows/candidate-run.yml/runs?branch=release-1.5.0&per_page=20"
  runs "$(run_json 17 success "$head_rust" "Candidate run")" \
    | answer "repos/$rust/actions/workflows/candidate-run.yml/runs?branch=release-1.5.0&per_page=20"
  for pr in "$java 30 $head_java" "$rust 20 $head_rust"; do
    # shellcheck disable=SC2086 # three words
    set -- $pr
    printf '[{"number":%s,"state":"open","merged_at":null,"draft":false,"html_url":"https://github.com/%s/pull/%s","head":{"sha":"%s"}}]' "$2" "$1" "$2" "$3" \
      | answer "repos/$1/pulls?state=all&head=mutastic:release-1.5.0&per_page=5"
    echo '{"check_runs":[{"name":"build","status":"completed","conclusion":"success"},{"name":"windows","status":"completed","conclusion":"skipped"}]}' \
      | answer "repos/$1/commits/$3/check-runs?per_page=100"
  done
  reviewer='{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"login":"brian"}}]}'
  custom='"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}'
  for target in "$java stage" "$java release" "$rust release"; do
    repo=${target% *}
    environment=${target#* }
    rules='{"type":"branch_policy"}'
    [ "$environment" = release ] && rules="$reviewer,$rules"
    printf '{"name":"%s","protection_rules":[%s],%s}' "$environment" "$rules" "$custom" \
      | answer "repos/$repo/environments/$environment"
    echo '{"branch_policies":[{"name":"v*","type":"tag"}]}' \
      | answer "repos/$repo/environments/$environment/deployment-branch-policies"
  done
  for repo in "$java" "$rust"; do
    echo '[{"id":1,"name":"Merge queue","target":"branch","enforcement":"active"},{"id":7,"name":"release tags","target":"tag","enforcement":"active"}]' \
      | answer "repos/$repo/rulesets?per_page=100"
    echo '{"id":7,"name":"release tags","target":"tag","enforcement":"active","conditions":{"ref_name":{"include":["refs/tags/v*"],"exclude":[]}},"rules":[{"type":"deletion"},{"type":"creation"},{"type":"update"}]}' \
      | answer "repos/$repo/rulesets/7"
  done
  echo '[{"tag_name":"v1.4.1","draft":false,"prerelease":false,"published_at":"2026-11-26T19:00:00Z"},{"tag_name":"v1.5.0-rc1","draft":false,"prerelease":true,"published_at":"2026-12-07T10:00:00Z"}]' \
    | answer "repos/$java/releases?per_page=30"
  # A stand-in for the contract's tool: each edition's problems are the contract's "stub" entry.
  cat << 'EOF' | answer "repos/$java/contents/docs/scripts/contract.mjs?ref=main"
import { readFileSync } from 'node:fs';
const [command, edition, , , file] = process.argv.slice(2);
const found = command === 'release' ? JSON.parse(readFileSync(file, 'utf8')).stub?.[edition] ?? [] : ['not release'];
if (found.length) {
  console.error(`contract: ${found.length} to fix:\n  - ${found.join('\n  - ')}`);
  process.exitCode = 1;
} else console.log(`contract: ${edition} has no pending entry it hasn't registered`);
EOF
  echo '{"differences":[{"id":"N1","editions":{"rust":{"kind":"pending","issue":"rs#9","target":"1.6.0"}}},{"id":"N2"}],"stub":{}}' \
    | answer "repos/$java/contents/docs/public/contract/v1.json?ref=main"
}

failures=0
fail() {
  echo "test-release-status: $1" >&2
  sed 's/^/    /' "$tmp/out" >&2
  failures=$((failures + 1))
}

# check <what> <exit status> <grep -E pattern the output must have>...
check() {
  what=$1
  expected=$2
  shift 2
  sh scripts/release-status.sh 1.5.0 > "$tmp/out" 2>&1
  status=$?
  [ "$status" -eq "$expected" ] || { fail "$what: exit $status, not $expected"; return; }
  for pattern in "$@"; do
    grep -Eq -- "$pattern" "$tmp/out" || { fail "$what: no line matches '$pattern'"; return; }
  done
  if grep -v '^api -H ' "$FAKE_GH.calls" | grep -q .; then
    fail "$what: called gh other than to read: $(grep -v '^api -H ' "$FAKE_GH.calls" | head -n 1)"
  fi
}

world
check "every gate ready" 0 '^release-status: 1\.5\.0 is ready, all 16 gates$' \
  '^ready +Nightly +green, run 11 on 3333333, 2026-12-07: https://github.com/runs/11$' \
  '^ready +corpus on the candidate, Java +green, run 14 ' \
  '^ready +release-check, Rust +#20 is green, 2 checks' \
  '^ready +stage environment, Java +no reviewer, as it stages before the approval; v\* tags only$' \
  '^ready +release environment, Rust +reviewer brian, v\* tags only$' \
  '^ready +release tags ruleset, Java +active on v\* tags$' \
  "^ready +Central's month +no Java release yet in Dec 2026" \
  '^ready +contract, Rust +nothing pending for 1\.5\.0'

world
runs "$(run_json 21 null "$main_sha" Nightly in_progress),$(run_json 11 failure "$main_sha" Nightly)" \
  | answer "repos/$java/actions/workflows/nightly.yml/runs?branch=main&per_page=20"
echo '{"ahead_by":4}' | answer "repos/$java/compare/$main_sha...main"
check "a red Nightly, another running" 1 \
  '^failing +Nightly +red, run 11 on 3333333, 2026-12-07: https://github.com/runs/11 \(another is in_progress: https://github.com/runs/21\); main is 4 commits on$' \
  '^release-status: 1\.5\.0 waits on 1 of 16 gates$'

world
runs "$(run_json 22 cancelled "$main_sha" Corpus)" | answer "repos/$rust/actions/workflows/corpus.yml/runs?branch=main&per_page=30"
check "a cancelled corpus" 1 "^waiting +corpus, Rust +cancelled run 22 .*; none finished green or red: gh workflow run corpus.yml -R $rust$"

world
runs "$(run_json 15 success "$main_sha" "Corpus on 1.4.1")" \
  | answer "repos/$java/actions/workflows/corpus.yml/runs?event=workflow_dispatch&per_page=50"
check "no corpus on the candidate" 1 \
  "^waiting +corpus on the candidate, Java +no run yet: gh workflow run corpus.yml -R $java -f version=v1\.5\.0-rc1, or --ref release-1\.5\.0$"

world
runs "$(run_json 16 success "$main_sha" "Candidate run")" \
  | answer "repos/$java/actions/workflows/candidate-run.yml/runs?branch=release-1.5.0&per_page=20"
check "a candidate on a head the branch has left" 1 \
  "^waiting +candidate, Java +ran on 3333333, and release-1\.5\.0 has moved to 1111111: gh workflow run candidate-run.yml -R $java --ref release-1\.5\.0$"

world
echo '[]' | answer "repos/$java/pulls?state=all&head=mutastic:release-1.5.0&per_page=5"
echo '{"workflow_runs":[]}' | answer "repos/$java/actions/workflows/candidate-run.yml/runs?branch=release-1.5.0&per_page=20"
check "no release pull request" 1 \
  '^waiting +release-check, Java +no release pull request yet, from release-1\.5\.0: just release-prepare 1\.5\.0 <the Rust release commit>$' \
  "^waiting +candidate, Java +no run yet: gh workflow run candidate-run.yml -R $java --ref release-1\.5\.0$"

world
echo '{"check_runs":[{"name":"build","status":"completed","conclusion":"failure"},{"name":"cli","status":"in_progress","conclusion":null}]}' \
  | answer "repos/$rust/commits/$head_rust/check-runs?per_page=100"
check "a release pull request's check failed" 1 \
  "^failing +release-check, Rust +#20's checks failed: build: https://github.com/$rust/pull/20$"

world
printf '[{"number":30,"state":"closed","merged_at":"2026-12-07T12:00:00Z","draft":false,"html_url":"https://github.com/%s/pull/30","head":{"sha":"%s"}}]' "$java" "$head_java" \
  | answer "repos/$java/pulls?state=all&head=mutastic:release-1.5.0&per_page=5"
forget "repos/$java/commits/$head_java/check-runs?per_page=100"
check "a merged release pull request" 0 '^ready +release-check, Java +#30 merged'

world
printf '{"name":"release","protection_rules":[{"type":"branch_policy"}],"deployment_branch_policy":{"custom_branch_policies":true}}' \
  | answer "repos/$rust/environments/release"
check "a release environment without a reviewer" 1 \
  '^failing +release environment, Rust +no required reviewer, so its publish refuses: add one: https://github.com/mutastic/mutastic-rs/settings/environments$'

world
forget "repos/$java/environments/stage"
echo '{"branch_policies":[{"name":"v*","type":"tag"},{"name":"main","type":"branch"}]}' \
  | answer "repos/$java/environments/release/deployment-branch-policies"
check "an environment missing, another on a branch too" 1 \
  '^failing +stage environment, Java +there.s none: make it' \
  '^failing +release environment, Java +deploys from tag:v\*, branch:main, not v\* tags alone'

world
sed 's/"enforcement":"active","conditions"/"enforcement":"disabled","conditions"/' "$FAKE_GH/repos_mutastic_mutastic_rulesets_7" > "$tmp/ruleset"
answer "repos/$java/rulesets/7" < "$tmp/ruleset"
echo '[{"id":1,"name":"Merge queue","target":"branch","enforcement":"active"}]' | answer "repos/$rust/rulesets?per_page=100"
check "a ruleset disabled, another missing" 1 \
  '^waiting +release tags ruleset, Java +enforcement is disabled: set it to Active: https://github.com/mutastic/mutastic/settings/rules/7$' \
  '^failing +release tags ruleset, Rust +there.s none'

world
echo '[{"tag_name":"v1.5.1","draft":false,"prerelease":false,"published_at":"2026-12-09T10:00:00Z"},{"tag_name":"v1.5.0","draft":false,"prerelease":false,"published_at":"2026-12-08T10:00:00Z"}]' \
  | answer "repos/$java/releases?per_page=30"
check "two releases this month" 1 \
  "^waiting +Central's month +2 Java releases in Dec 2026 already, the latest v1\.5\.1, about 244 files each; its usage needs a sign-in: read it before another: https://central\.sonatype\.com/publishing/usage$"

world
echo '{"differences":[{"id":"C1","editions":{"rust":{"kind":"pending","issue":"rs#196","target":"1.5.0"}}},{"id":"C2","editions":{"rust":{"kind":"pending","issue":"rs#196","target":"1.5.0"}}}],"stub":{"java":["N9 is pending for java and isn'"'"'t registered"]}}' \
  | answer "repos/$java/contents/docs/public/contract/v1.json?ref=main"
check "the contract: pending for this release, and a rule broken" 1 \
  '^waiting +contract, Rust +pending, planned for 1\.5\.0: C1, C2 \(rs#196\): finish them, or move their target$' \
  "^failing +contract, Java +the release rule fails, 1 to fix: N9 is pending for java and isn't registered$"

world
forget "repos/$java/contents/docs/scripts/contract.mjs?ref=main"
check "the contract's tool unread" 1 "^failing +contract +couldn't read docs/scripts/contract\.mjs from $java main"

world
sh scripts/release-status.sh 1.5 > "$tmp/out" 2>&1
[ $? -eq 2 ] || fail "a version that isn't X.Y.Z: not a usage mistake"

if [ "$failures" -gt 0 ]; then
  echo "test-release-status: $failures failed" >&2
  exit 1
fi
echo "test-release-status: every case passed"
