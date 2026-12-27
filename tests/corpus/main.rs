//! The published test suites and collections of JSON files, one module for each.
//!
//! A module knows how its suite is laid out, how many files or cases it has, and what has to come out. The counts are
//! constants, so a suite that is only read in part fails. Every text also goes through every parser and is compared with
//! the reference, see [`verdicts`].
//!
//! The suites in `tests/data/` are always read. The others are found through the environment variable `JSTRICT_CORPUS`,
//! which names the directory that `tests/corpus/fetch.sh` fills. Without it a test says so and passes.

mod files;
mod verdicts;

mod browser_compat_data;
mod cjson;
mod go_fuzz;
mod jansson;
mod json5_tests;
mod json_canon;
mod json_checker;
mod json_ld_api;
mod json_patch;
mod json_schema;
mod json_test_suite;
mod jsoncpp;
mod local_files;
mod ngsi_ld_workload;
mod nlohmann;
mod number_parsing;
mod parser_benchmarks;
mod rfc_8785;
mod schema_store;
mod simdjson;
mod smart_data_models;
mod strings;
mod test262;
mod utf_8;
mod yyjson;
