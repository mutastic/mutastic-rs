#!/bin/sh
# Tests scripts/scoop-manifest.sh on a release's SHA256SUMS as the release workflow writes it: each
# Windows zip by os and architecture, beside its old name by Rust's target for 1.5.0, takes its own
# hash, url and directory; a SHA256SUMS without one is refused. Needs jq.
#
#   sh scripts/test-scoop-manifest.sh
set -u
cd "$(dirname "$0")/.." || exit 2
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0
fail() {
  echo "test-scoop-manifest: $1" >&2
  failures=$((failures + 1))
}
hash() {
  printf "%064d" "$1"
}

{
  printf '%s  mutastic-1.5.0-windows-x86_64.zip\n' "$(hash 1)"
  printf '%s *mutastic-1.5.0-windows-arm64.zip\n' "$(hash 2)"
  printf '%s  mutastic-1.5.0-x86_64-pc-windows-msvc.zip\n' "$(hash 3)"
  printf '%s  mutastic-1.5.0-macos-arm64.tar.gz\n' "$(hash 4)"
} > "$tmp/SHA256SUMS"
if ! sh scripts/scoop-manifest.sh 1.5.0 "$tmp/SHA256SUMS" > "$tmp/manifest.json" 2> "$tmp/err"; then
  fail "it refused a SHA256SUMS with both Windows zips: $(cat "$tmp/err")"
else
  base=https://github.com/mutastic/mutastic-rs/releases/download/v1.5.0
  for check in \
    ".version == \"1.5.0\"" \
    ".architecture[\"64bit\"].url == \"$base/mutastic-1.5.0-windows-x86_64.zip\"" \
    ".architecture[\"64bit\"].hash == \"$(hash 1)\"" \
    ".architecture[\"64bit\"].extract_dir == \"mutastic-1.5.0-windows-x86_64\"" \
    ".architecture.arm64.url == \"$base/mutastic-1.5.0-windows-arm64.zip\"" \
    ".architecture.arm64.hash == \"$(hash 2)\"" \
    ".architecture.arm64.extract_dir == \"mutastic-1.5.0-windows-arm64\"" \
    ".autoupdate.architecture.arm64.url | endswith(\"/mutastic-\$version-windows-arm64.zip\")"; do
    jq -e "$check" "$tmp/manifest.json" > /dev/null || fail "the manifest doesn't hold: $check"
  done
fi

grep -v windows-arm64 "$tmp/SHA256SUMS" > "$tmp/without"
if sh scripts/scoop-manifest.sh 1.5.0 "$tmp/without" > /dev/null 2> "$tmp/err"; then
  fail "it wrote a manifest from a SHA256SUMS without the Arm64 zip"
elif ! grep -q 'SHA256SUMS lists no mutastic-1.5.0-windows-arm64.zip' "$tmp/err"; then
  fail "a SHA256SUMS without the Arm64 zip wasn't refused by name: $(cat "$tmp/err")"
fi

if [ "$failures" -eq 0 ]; then
  echo "test-scoop-manifest: every case passed"
fi
[ "$failures" -eq 0 ]
