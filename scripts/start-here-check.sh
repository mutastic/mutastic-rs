#!/bin/sh
# Checks what `just start-here` prints, .github/start-here.txt, against the repository it describes.
# A newcomer types what it says, so each `just <verb>` it names must be a recipe in the justfile,
# and each path it names, a word with a slash or a file name such as README.md, must exist from the
# top. And since a leading `run` is the command `just run` takes anyway, no tracked file but the
# changelog shows it again: `just run explain ID`, never run twice.
#
#   sh scripts/start-here-check.sh [just]   the just to ask for the verbs, `just` unless named
#
# The editions and proptastic share this script: keep the copies the same.
set -u
just=${1:-just}
text=.github/start-here.txt
failed=0

if [ ! -f "$text" ]; then
  echo "$text is missing: it's what \`just start-here\` prints." >&2
  exit 1
fi
verbs=" $("$just" --justfile justfile --summary) "

# Each `just <verb>`, with the verb a recipe.
for verb in $(grep -oE 'just [a-z][a-z0-9-]*' "$text" | cut -d ' ' -f 2 | sort -u); do
  case $verbs in
    *" $verb "*) ;;
    *)
      echo "$text names \`just $verb\`, which the justfile has no recipe for." >&2
      failed=1
      ;;
  esac
done

# Each path, as written from the top: a trailing slash is a directory.
for path in $(sed -E 's#[a-z]+://[^ ]*##g' "$text" |
  grep -oE '[A-Za-z0-9._-]*(/[A-Za-z0-9._-]+)+/?|[A-Za-z0-9._-]+/|[A-Za-z0-9_-]+\.(md|txt|json|toml|yaml|yml|kts)' |
  sort -u); do
  if [ ! -e "$path" ]; then
    echo "$text names $path, which isn't in the repository." >&2
    failed=1
  fi
done

# A leading run, shown anywhere tracked but the changelog. The pattern is split so this file
# doesn't match it.
doubled='just run'' run'
if git grep -n -I -e "$doubled" -- . ':!CHANGELOG.md' >&2; then
  echo "These show \`$doubled\`: \`just run\` takes run as its command unless told otherwise, so drop the second run." >&2
  failed=1
fi
exit $failed
