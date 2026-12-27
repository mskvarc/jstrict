#!/usr/bin/env bash
#
# Reads each file named on standard input with jq and answers with one line: "accept" and the value as JSON, "refuse", or
# "limit" where jq and not the text is the reason.
set -u
errors="$(mktemp)"
trap 'rm -f "$errors"' EXIT
while IFS= read -r path; do
  # The answer goes out as it comes, because a shell cannot hold every value in a variable. jq accepts a file with no
  # value or with several, and "inputs" lets it answer with the first line alone.
  if jq -c -n '[limit(2; inputs)] | if length == 1 then .[0] else error("not one value") end | "accept \(tojson)"' -r "$path" 2> "$errors"; then
    continue
  fi
  if grep -q 'Exceeds depth limit' "$errors"; then echo limit; else echo refuse; fi
done
