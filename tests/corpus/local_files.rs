//! JSON files that are read where they are, such as those of the projects that use jstrict.
//!
//! Each line of `elsewhere.txt` in the corpus has the fewest files to expect and a directory. Such files change, so
//! there is no exact count.

use std::{fs, path::Path};

use crate::{
    files::{local, paths_below, say},
    verdicts::Verdicts,
};

/// Directories whose files are made by a build or belong to a tool.
fn holds_sources(directory: &str) -> bool {
    !directory.starts_with('.') && !matches!(directory, "target" | "node_modules")
}

#[test]
fn every_parser_agrees_with_the_reference() {
    let Some(list) = local("elsewhere.txt") else { return };
    for line in fs::read_to_string(list).unwrap().lines() {
        let (fewest, directory) = line.split_once(' ').unwrap();
        let mut verdicts = Verdicts::default();
        for path in paths_below(Path::new(directory), holds_sources).unwrap() {
            if path.extension().is_some_and(|extension| extension == "json" || extension == "jsonld") {
                verdicts.add(&path.to_string_lossy(), &fs::read(&path).unwrap());
            }
        }
        verdicts.assert_agreement();
        let (accepted, refused) = (verdicts.accepted.len(), verdicts.refused.len());
        say(&format!("{directory}: {accepted} accepted, {refused} refused"));
        assert!(
            accepted + refused >= fewest.parse().unwrap(),
            "{directory} has only {accepted} accepted and {refused} refused files"
        );
    }
}
