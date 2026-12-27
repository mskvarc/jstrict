#!/usr/bin/env bash
#
# Fetches the test suites and collections of JSON files that tests/corpus/ reads, each at a pinned commit.
#
#   JSTRICT_CORPUS=<directory> bash tests/corpus/fetch.sh          # fetch what is missing or changed, then check it
#   JSTRICT_CORPUS=<directory> bash tests/corpus/fetch.sh check    # check only, without the network
#
# They take about 740 MB. They stay out of the repository, because of their size, and because some have no licence that
# allows a copy. The files are data, and nothing that comes with them is ever run.
#
# A directory that the script has made carries the file .fetched-by-jstrict. Only such a directory is ever replaced, so a
# directory of your own that has the name of a source is safe. Exit status 0 means that every directory is there and
# holds what it should.
set -uo pipefail

corpus="${JSTRICT_CORPUS:?names the directory to fill}"
mode="${1:-fetch}"
mkdir -p "$corpus"

# The directory, the repository on GitHub, the commit, the digest of the directory, and the files to take from the
# archive. The digest is the SHA-256 of the sorted list of the files with their own, without the marker.
sources='
browser-compat-data mdn/browser-compat-data 7944de4fe6bee415fe9a593b2dc58428181bc292 a7eb2008b9a04ce915959e6078efaf498045903257b8adfdd32bfafb0e0f78d2 */api/*.json */browsers/*.json */css/*.json */html/*.json */http/*.json */javascript/*.json */manifests/*.json */mathml/*.json */mediatypes/*.json */svg/*.json */webassembly/*.json */webdriver/*.json */webextensions/*.json */LICENSE
cjson DaveGamble/cJSON 6d9f2443ab071f86e5d9b43025a40929ec41c46c 51e7f63d6b28d45625bc9a8ceeb1caa49e7cd7c931a51d941d64c299203b9db9 */tests/inputs/* */LICENSE
go-fuzz dvyukov/go-fuzz-corpus c42c1b2914c7503500996ee15927d3ab3d2ba968 1052a2c51cde6b28058914f1e75b32f790ecd041600cf50dee8d44433d834bc5 */json/* */LICENSE
jansson akheron/jansson f45949628af4dedf148f3d806407f44eb17d8872 92687aba9354cf1dfbe4a5113fadf24aa8724090531046b4fb829ad6e115ed93 */test/suites/valid/* */test/suites/invalid/* */test/suites/invalid-unicode/* */test/suites/encoding-flags/* */LICENSE
jcs-go gowebpki/jcs 7d24017834028a80af75c290d5b122d6346dc76b 5a7370b9a461456f7d9c7cff49175580eb232d563438eadb96bc05cb8f74fdc1 */testdata/* */LICENSE
json-benchmark serde-rs/json-benchmark 17b13dd2d7a5e5fdd5594e847077932f955b5e2b aedab358b5c3c253109b96dd1733436303698424a5787cdc925423645391f9e7 */data/* */LICENSE*
json-canon lattice-substrate/json-canon 10154ec1f79c4b3fff771316eac8e344f7a94b1c 42cb341bd59839e9030bf013e1217c45edd337263ec5e6aff7e36aa8ab2bba0d */jcsfloat/testdata/*.csv */conformance/vectors/* */LICENSE
json-ld-api w3c/json-ld-api fd4f7eb41f679fb73a54923143c473c3a1d06093 5c3460f4bcce63c222080d531735252d5626f5b0c1cdfc3eb95813dbc9afeeaf */tests/* */LICENSE*
json-patch json-patch/json-patch-tests 2a928f9044aad35c74e2788d498bcf2c6b91adea dd0acbb1e643fb123c6049966f552a99e4a4805fffc2a9031f832a82316eb8c9 *
json-schema json-schema-org/JSON-Schema-Test-Suite 5010d028b8ad1ae1cce4ee85e495730cd38f374a 884d46984fb32f7edfebbc055348501b59fd9e4eb82100c5e3319067f86e580d */validation/tests/* */annotations/tests/* */LICENSE
json5-tests json5/json5-tests ceb24d4080137d70833f86c25659c1331b80a387 d4bef111a1736b336d100a46018dd6057cd185b87ae820f2702d53bc21788f2c *
jsoncpp open-source-parsers/jsoncpp b4599d326dc9a7657b864ed5e84af199e2f48757 2dc0a3f193afa40dbc964263662a6f1284ea41546482b753d534190b56030404 */test/data/* */LICENSE
nativejson miloyip/nativejson-benchmark 478d5727c2a4048e835a29c65adecc7d795360d5 2bf5f012cae0839f47e86df9690c22fe368f15664894baaa830eb5bab301ae0a */data/* */LICENSE
naughty-strings minimaxir/big-list-of-naughty-strings db33ec7b1d5d9616a88c76394b7d0897bd0b97eb 5574831d0ddf624a78b235a8f560f9b85cadd3b7ba92dc6cf37a7edf8ca016f5 */blns.json */LICENSE
nlohmann nlohmann/json_test_data a015e5be2d5dfffcf98d00d9df39c9285efc7887 7050fee800b2cdff047bb876817df8eddc7187e0ce220118e51b7a49086b9990 */json_nlohmann_tests/*.json */json_roundtrip/*.json */json_tests/*.json */json_testsuite/*.json */json.org/*.json */markus_kuhn/* */regression/floats.json */regression/floats.json.msgpack */regression/signed_ints.json */regression/signed_ints.json.msgpack */regression/unsigned_ints.json */regression/unsigned_ints.json.msgpack */regression/small_signed_ints.json */README.md
numbers nigeltao/parse-number-fxx-test-data 55d79b184b7d8fac2e143e89dc19b766ec4e54b8 385eb6fe26713d0a4ffd2bc58ac72b352ddc19dc88c8dc48c7a1da09f694b123 */data/* */LICENSE
ruby-json ruby/json cf661491ccdacca08c54ab1ca26e463c5d333239 7934cf34e9f6da76e12d6c304f03a486b017da735c7b615a22b21371a3ad7288 */test/json/fixtures/pass* */test/json/fixtures/fail* */test/json/fixtures/obsolete* */COPYING */LEGAL
schemastore SchemaStore/schemastore 8fcc218aed2d6dce873937c7b43de300403fdaa2 9e8e5a989f21a6f4298e35ea2cda200bd1481466e87a46f2617b70c72ccd43f0 */src/test/*.json */src/negative_test/*.json */LICENSE
sdm-building smart-data-models/dataModel.Building 61c1383c24600e3c93ecacadae1cf5cc4d439c2d 58270e7c9075a89d7d707477260e467ff39926d3fa91e7d362b650045105ce6e *.json *.jsonld
sdm-environment smart-data-models/dataModel.Environment 0085f78cace21c7f87d5b9b879d6c7f3c748ac21 e7c144993f3609978590c61dc5968c13db4a710502caa548bfb3eeb91cae1bfd *.json *.jsonld
sdm-parking smart-data-models/dataModel.Parking 65f14d2837a92f5fc1830356de23091967ee7dbb 9cb9bfe2cce08ca69a26e017601e24478b33a13e2473bee6c7bdb0034cbe46e5 *.json *.jsonld
sdm-weather smart-data-models/dataModel.Weather 14b8bbbd33f8ee4547588a6f1063e9a5599c6246 46857df56516fb5be1443c609bfcf5752db61cdc643bce20808d0a5d72d43054 *.json *.jsonld
simdjson simdjson/simdjson a7b160116789eaa4ee1bd79d1717ec4c92de4527 21809c19b4ab3f87103b0692c3ff5cd4f72a3d0606e275afb58d116f9590fd4f */jsonexamples/* */LICENSE
simdjson-data simdjson/simdjson-data 4197c425e857f0ec38e89822fdd0bd9ea21f4daf fe36bad78420b1b727168ebfb0c7943a71f0dcc8071ebbd9b790401d84abbff5 *
test262-json tc39/test262 3bdf15a6e251c469fea90cc613486b84272785a7 cf1af2f3c0d9b3dfae73f240eff0a02e1f54e907650f3a5e397fcd8259ebc9ac */test/built-ins/JSON/* */test/built-ins/Number/prototype/toString/* */harness/* */LICENSE
unicode-lipsum lemire/unicode_lipsum b0f1d0c1cb0cb168fc08dbf0e3b7100cdec517dc 42c327aebc4214c928661655ab957d58182733b7f4f5560a2fad3196f6c49a84 *.txt */README.md
utf8tests flenniken/utf8tests 637642dbb81c06d712c9bc9d530d417ccb8dce13 e571cdb6ad19cc50416372c4d804bda05d83cdd49381959c0fa161ea0c3f47e8 */utf8tests.txt */LICENSE
yyjson ibireme/yyjson 40bb8a76e6bcd9f0635bb05b467e5eb783efc3cc 46b4c25783cac7bcdf8e2ac2a8e6c7b8331c0540b299bfa4f3b0d70852ad5321 */test/data/json/test_yyjson/* */test/data/json/test_encoding/* */test/data/json/test_roundtrip/* */test/data/json/test_checker/* */test/data/num/* */LICENSE
yyjson-benchmark ibireme/yyjson_benchmark aeefe6a44f37fccf1f9d730766abab9ffea43c6b 5b5ec8ba2577dbf41522110adf9316f665c135d036d023bb02209df6485c7531 */data/json/* */LICENSE
'
# This suite has no repository.
checker="json-org-checker 3a6a319c671eccb6954ff468ce26c91c909b5c601cbfba9487ca39f3f4fe20f6"

marker=.fetched-by-jstrict

digest() { # DIRECTORY
  (cd "$1" && find . -type f ! -path "./$marker" -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256 | cut -d ' ' -f 1)
}

matches() { # DIRECTORY DIGEST
  [ -d "$corpus/$1" ] && [ "$(digest "$corpus/$1")" = "$2" ]
}

is_replaceable() { # DIRECTORY: whether it is missing, or made by this script
  [ ! -e "$corpus/$1" ] || [ -f "$corpus/$1/$marker" ] && return 0
  echo "FAIL  $corpus/$1 was not made by this script and does not match its digest, so it stays as it is. Move it away," \
    "or let JSTRICT_CORPUS name another directory"
  return 1
}

put() { # FILES DIRECTORY: moves the files into place, with the marker
  touch "$1/$marker" && rm -rf "${corpus:?}/$2" && mv "$1" "$corpus/$2"
}

download() { # URL FILE
  curl --fail --silent --show-error --location --retry 5 --retry-all-errors --max-time 900 --output "$2" "$1"
}

fetch() ( # DIRECTORY REPOSITORY COMMIT PATTERNS, in a shell of its own, so that the trap is its own
  name="$1" repository="$2" commit="$3"
  read -r -a patterns <<< "$4"
  # GNU tar takes a pattern only when it is told to, and bsdtar always does.
  [[ "$(tar --version)" == *'GNU tar'* ]] && patterns=(--wildcards "${patterns[@]}")
  work="$(mktemp -d "$corpus/.fetch-XXXXXX")" || exit 1
  trap 'rm -rf "$work"' EXIT
  mkdir "$work/files"
  download "https://codeload.github.com/$repository/tar.gz/$commit" "$work/archive.tar.gz" || exit 1
  tar -xzf "$work/archive.tar.gz" -C "$work/files" --strip-components 1 --no-same-owner "${patterns[@]}" || exit 1
  find "$work/files" -type l -delete
  put "$work/files" "$name"
)

fetch_checker() ( # DIRECTORY
  work="$(mktemp -d "$corpus/.fetch-XXXXXX")" || exit 1
  trap 'rm -rf "$work"' EXIT
  download https://www.json.org/JSON_checker/test.zip "$work/archive.zip" || exit 1
  unzip -q "$work/archive.zip" -d "$work/files" || exit 1
  put "$work/files" "$1"
)

failed=0
bring() { # DIRECTORY DIGEST COMMAND...: runs the command if the directory does not match, and says what came of it
  local name="$1" expected="$2"
  shift 2
  if ! matches "$name" "$expected" && [ "$mode" != check ]; then
    is_replaceable "$name" || { failed=1; return; }
    "$@"
  fi
  if matches "$name" "$expected"; then
    echo "ok    $name"
  else
    echo "FAIL  $name is missing or does not match its digest"
    failed=1
  fi
}

while read -r name repository commit expected patterns; do
  [ -n "$name" ] || continue
  bring "$name" "$expected" fetch "$name" "$repository" "$commit" "$patterns"
done <<< "$sources"
read -r name expected <<< "$checker"
bring "$name" "$expected" fetch_checker "$name"
exit $failed
