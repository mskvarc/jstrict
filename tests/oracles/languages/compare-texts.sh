#!/usr/bin/env bash
#
# Compares two answers with those of other languages, on generated texts and on the files of the corpus.
#
#   bash tests/oracles/languages/compare-texts.sh                                    # both comparisons, on generated texts
#   JSTRICT_CORPUS=<directory> bash tests/oracles/languages/compare-texts.sh         # and on the files that tests/corpus/fetch.sh has fetched
#   bash tests/oracles/languages/compare-texts.sh canonical                          # one of canonical and path
#
# canonical asks node for the canonical form, because RFC 8785 defines it by what ECMAScript writes. This judges jstrict.
# path asks encoding/json/jsontext of Go 1.27 or later where a text stops being JSON. This judges the rule of the tests.
#
# The examples compare-canonical and compare-path of tests/oracles say where the answers differ on purpose. Exit status 0
# means that they differ nowhere else.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
texts="$(mktemp)"
trap 'rm -f "$texts"' EXIT

cd "$here/../../.." || exit 1
[ $# -gt 0 ] || set -- canonical path
cargo build --quiet --release --locked --package jstrict-oracles --examples || exit 1
example() { # NAME ARGUMENTS...
  local name="$1"
  shift
  cargo run --quiet --release --locked --package jstrict-oracles --example "$name" -- "$@"
}
{
  [ -z "${JSTRICT_CORPUS:-}" ] || find -H "$JSTRICT_CORPUS" -type f \( -name '*.json' -o -name '*.jsonld' -o -path '*/go-fuzz/json/corpus/*' \)
  find tests/data -type f -name '*.json'
} | LC_ALL=C sort | example write-texts > "$texts" || exit 1

answers() { # COMPARISON: the answer of the other language to each line of the texts
  case "$1" in
    canonical) node "$here/canonical.mjs" ;;
    path) go run "$here/path.go" ;;
    *) echo "unknown comparison: $1" >&2; return 2 ;;
  esac
}

failed=0
for comparison in "$@"; do
  answers "$comparison" < "$texts" | example "compare-$comparison" "$texts" || failed=1
done
exit $failed
