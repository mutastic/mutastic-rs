#!/bin/sh
# Tests the scripts behind two recipes, in a repository of their own in a temporary directory:
# run.sh, the command and directory `just run` gives mutastic, and start-here-check.sh, what
# justfile-check holds `just start-here`'s text to. Run it after changing either:
# sh scripts/test-just.sh [just]
here=$(cd "$(dirname "$0")" && pwd) || exit 2
just=${1:-just}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0
cases=0

fail() {
  echo "FAIL: $1" >&2
  failures=$((failures + 1))
}

# The edition's own: how run.sh runs mutastic, and the sample it names.
sample=fixtures/pricing
manifest=Cargo.toml
mutastic() {
  sh scripts/run.sh "$@"
}
mkdir -p "$work/top/scripts" "$work/top/.github" "$work/top/$sample" "$work/top/other" \
  "$work/top/plain"
cp "$here/run.sh" "$here/start-here-check.sh" "$work/top/scripts/"
touch "$work/top/$sample/$manifest" "$work/top/other/$manifest"
# A stand-in for mutastic, and for cargo: it prints the words it was given after any --.
cat > "$work/mutastic" <<'EOF'
#!/bin/sh
if [ "$1" = run ] && [ "${2:-}" = --locked ]; then
  while [ "$1" != -- ]; do shift; done
  shift
fi
echo "$*"
EOF
chmod +x "$work/mutastic"
mkdir "$work/path"
cp "$work/mutastic" "$work/path/cargo"
PATH="$work/path:$PATH"
cd "$work/top" || exit 2

# runs <expected> <arguments...>: just run's arguments give mutastic the expected words.
runs() {
  cases=$((cases + 1))
  expected=$1
  shift
  actual=$(mutastic "$@")
  if [ "$actual" != "$expected" ]; then
    fail "just run $* ran \`mutastic $actual\`, not \`mutastic $expected\`"
  fi
}
runs "run $sample"
runs "run $sample" run
runs "explain m86f9a31d $sample" explain m86f9a31d
runs "gate open $sample" gate open
runs "mutants $sample" mutants
runs "ignore m86f9a31d --reason=why $sample" ignore m86f9a31d --reason=why
runs "run --operators=stronger $sample" --operators=stronger
runs "run --help $sample" --help
runs "run help $sample" help
runs "run other" other
runs "run other --threshold=70" run other --threshold=70
runs "verify m86f9a31d other" verify m86f9a31d other
runs "run plain $sample" plain
runs "run --since=main $sample -- -x y" --since=main -- -x y
runs "run $sample -- other" -- other

# The start-here check, on a justfile with two verbs.
git init -q . && git config user.email test@example.com && git config user.name test
cat > justfile <<'EOF'
# Sets up
setup:
    true

# Prints where to start
start-here:
    cat .github/start-here.txt
EOF
touch README.md

# checks <expected exit> <case> <text>: start-here-check.sh passes or fails on the text.
checks() {
  cases=$((cases + 1))
  printf '%s\n' "$3" > .github/start-here.txt
  git add -A
  sh scripts/start-here-check.sh "$just" > /dev/null 2> "$work/err"
  status=$?
  if [ "$status" != "$1" ]; then
    fail "start-here-check.sh exited $status, not $1, on $2:"
    sed 's/^/  /' "$work/err" >&2
  fi
}
checks 0 "verbs and paths that exist" "Try it: just setup, then just start-here.
Where things are: $sample, other/, scripts/
Read next: README.md (https://example.com/a/b)
All verbs: just"
checks 1 "a verb with no recipe" "Try it: just build"
checks 1 "a path that isn't there" "Where things are: crates/"
checks 1 "a file that isn't there" "Read next: ARCHITECTURE.md"
doubled='just run'' run'
checks 1 "a leading run" "Try it: $doubled $sample"
printf '%s\n' "- $doubled" > CHANGELOG.md
checks 0 "a leading run in the changelog" "All verbs: just"
printf '%s\n' "$doubled $sample" > CONTRIBUTING.md
checks 1 "a leading run in CONTRIBUTING.md" "All verbs: just"

echo "$cases cases, $failures failed"
[ "$failures" -eq 0 ]
