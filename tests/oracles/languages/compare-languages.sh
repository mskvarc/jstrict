#!/usr/bin/env bash
#
# Compares what the JSON parsers of other languages read from the corpus with the reference of the tests.
#
#   JSTRICT_CORPUS=<directory> bash tests/oracles/languages/compare-languages.sh                 # every language that is installed
#   JSTRICT_CORPUS=<directory> bash tests/oracles/languages/compare-languages.sh node python     # some of node, python, go, ruby, jq
#
# read.* has the program of each language, which says how it is kept from its habits. Exit status 0 means that
# no language differs for no known reason.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
corpus="${JSTRICT_CORPUS:?names the directory that tests/corpus/fetch.sh fills}"
files="$(mktemp)"
trap 'rm -f "$files"' EXIT

find -H "$corpus" "$here/../../data" -type f \( -name '*.json' -o -name '*.jsonld' -o -path '*/go-fuzz/json/corpus/*' \) | LC_ALL=C sort > "$files"
[ $# -gt 0 ] || set -- node python go ruby jq
cargo build --quiet --release --locked --package jstrict-oracles --example compare-language || exit 1

run() { # LANGUAGE: its answers to the files on standard input
  case "$1" in
    node) node "$here/read.mjs" ;;
    python) python3 -I "$here/read.py" ;;
    go) go run "$here/read.go" ;;
    ruby) ruby "$here/read.rb" ;;
    jq) bash "$here/read.sh" ;;
    *) echo "unknown language: $1" >&2; return 2 ;;
  esac
}

failed=0
for language in "$@"; do
  command -v "${language/python/python3}" > /dev/null || { echo "$language is not installed"; continue; }
  run "$language" < "$files" | cargo run --quiet --release --locked --package jstrict-oracles --example compare-language -- "$language" "$files" || failed=1
done
exit $failed
