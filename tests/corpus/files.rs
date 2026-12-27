//! Where the suites are, and the files in them.

use std::{
    env,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// A file of a suite.
pub(crate) struct File {
    /// Its path below the directory of the suite, with `/` between the parts.
    pub(crate) name: String,
    /// Its content.
    pub(crate) text: Vec<u8>,
}

impl File {
    /// Whether the name ends with one of these extensions.
    pub(crate) fn has_extension(&self, extensions: &[&str]) -> bool {
        self.name.rsplit_once('.').is_some_and(|(_, extension)| extensions.contains(&extension))
    }
}

/// A directory of `tests/data/`.
pub(crate) fn committed(directory: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(directory)
}

/// Prints a line that is seen whether the test passes or not. cargo keeps what `println!` and `eprintln!` print in a test
/// that passes, and leaves alone what is written to the stream itself.
pub(crate) fn say(line: &str) {
    io::stderr().write_all(format!("{line}\n").as_bytes()).unwrap();
}

/// A directory or file of the corpus. `None`, with a message, if `JSTRICT_CORPUS` does not say where the corpus is.
fn in_corpus(path: &str) -> Option<PathBuf> {
    let corpus = env::var_os("JSTRICT_CORPUS");
    if corpus.is_none() {
        say(&format!("{path} was not read, because JSTRICT_CORPUS is not set"));
    }
    Some(Path::new(&corpus?).join(path))
}

/// Something that `tests/corpus/fetch.sh` puts into the corpus. It has to be there if there is a corpus.
pub(crate) fn fetched(path: &str) -> Option<PathBuf> {
    let path = in_corpus(path)?;
    assert!(path.exists(), "{} does not exist, run tests/corpus/fetch.sh", path.display());
    Some(path)
}

/// Something that nobody publishes, so the corpus may be without it.
pub(crate) fn local(path: &str) -> Option<PathBuf> {
    let path = in_corpus(path)?;
    if !path.exists() {
        say(&format!("{} does not exist, and nobody publishes it", path.display()));
        return None;
    }
    Some(path)
}

/// Every file below a directory, sorted by name.
pub(crate) fn below(directory: &Path) -> io::Result<Vec<File>> {
    let mut paths = paths_below(directory, |_| true)?;
    paths.sort_unstable();
    paths
        .into_iter()
        .map(|path| {
            let parts: Vec<_> = path
                .strip_prefix(directory)
                .unwrap_or(&path)
                .iter()
                .map(|part| part.to_string_lossy())
                .collect();
            Ok(File {
                name: parts.join("/"),
                text: fs::read(&path)?,
            })
        })
        .collect()
}

/// Every file below a directory whose name ends with `.json`, sorted by name.
pub(crate) fn json_below(directory: &Path) -> io::Result<Vec<File>> {
    let mut files = below(directory)?;
    files.retain(|file| file.has_extension(&["json"]));
    Ok(files)
}

/// The path of every file below a directory, without the directories that `enter` refuses by their name.
pub(crate) fn paths_below(directory: &Path, enter: fn(&str) -> bool) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut directories = vec![directory.to_owned()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                files.push(entry.path());
            } else if enter(&entry.file_name().to_string_lossy()) {
                directories.push(entry.path());
            }
        }
    }
    Ok(files)
}
