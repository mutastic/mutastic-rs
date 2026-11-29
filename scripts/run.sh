#!/bin/sh
# `just run [command] [arguments]`: builds mutastic from here with cargo and runs it. The command
# is mutastic's (`run`, `mutants`, `explain`, …), `run` unless the first word names one, so
# `just run`, `just run fixtures/pricing` and `just run explain ID` all work; the package is
# fixtures/pricing unless an argument names one. The editions' run.sh scripts share these rules,
# so `just run` reads the same in each.
set -eu
top=$(cd "$(dirname "$0")/.." && pwd)

# The command, when the first word is one of mutastic's; `run` otherwise.
command=run
case ${1:-} in
  run | verify | explain | ignore | next | mutants | gate | baseline)
    command=$1
    shift
    ;;
esac
# Whether an argument names a package: a directory, from the top, with a Cargo.toml in it. What
# follows -- is Cargo's, not mutastic's.
has_package=false
for argument in "$@"; do
  case $argument in
    --) break ;;
    -*) ;;
    *)
      if [ -f "$argument/Cargo.toml" ]; then has_package=true; fi
      ;;
  esac
done
# The sample is named as typed from the top, and last, before any --, where every command takes
# its directory, so the commands a card offers read as the docs' do.
if [ "$has_package" = false ]; then
  cd "$top"
  count=$#
  placed=false
  for argument in "$@"; do
    if [ "$placed" = false ] && [ "$argument" = -- ]; then
      set -- "$@" fixtures/pricing
      placed=true
    fi
    set -- "$@" "$argument"
  done
  shift "$count"
  if [ "$placed" = false ]; then set -- "$@" fixtures/pricing; fi
fi
exec cargo run --locked --manifest-path "$top/Cargo.toml" --bin mutastic -- "$command" "$@"
