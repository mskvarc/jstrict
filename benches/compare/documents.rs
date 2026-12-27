//! The documents that are measured, in groups of one kind.

use std::{env, fs, path::Path};

/// Documents of one kind.
pub(crate) struct Documents {
    /// What they are.
    pub(crate) name: &'static str,
    /// The text of each.
    pub(crate) texts: Vec<Vec<u8>>,
}

impl Documents {
    /// The size of all texts.
    pub(crate) fn bytes(&self) -> u64 {
        self.texts.iter().map(|text| text.len() as u64).sum()
    }
}

/// The items in a random order. A branch predictor learns a fixed order, which flatters a parser that relies on it.
pub(crate) fn shuffled<'a, T>(items: &'a [T], random: &mut Random) -> Vec<&'a T> {
    let mut order: Vec<&T> = items.iter().collect();
    for last in (1..order.len()).rev() {
        order.swap(last, random.below(last + 1));
    }
    order
}

/// The generated documents, and those of the corpus if `JSTRICT_CORPUS` names it.
pub(crate) fn all() -> Vec<Documents> {
    let mut groups = generated();
    if let Some(corpus) = env::var_os("JSTRICT_CORPUS") {
        groups.extend(from_corpus(Path::new(&corpus)));
    }
    groups
}

/// Documents of 100 random tokens. Nothing repeats in them, so they show what a parser gains by prediction elsewhere.
fn generated() -> Vec<Documents> {
    let mut random = Random::new();
    let mut texts = |document: fn(&mut Random) -> String| (0..500).map(|_| document(&mut random).into_bytes()).collect();
    vec![
        Documents {
            name: "random values",
            texts: texts(|random| format!("[{}]", random.list(100, Random::value))),
        },
        Documents {
            name: "random members",
            texts: texts(|random| {
                format!(
                    "{{{}}}",
                    random.list(50, |random| format!("{}:{}", random.string(&LETTERS, 24), random.value()))
                )
            }),
        },
        Documents {
            name: "strings with escapes",
            texts: texts(|random| format!("[{}]", random.list(100, |random| random.string(&ESCAPES, 24)))),
        },
        Documents {
            name: "strings in other scripts",
            texts: texts(|random| format!("[{}]", random.list(100, |random| random.string(&SCRIPTS, 24)))),
        },
    ]
}

/// Characters of one byte.
const LETTERS: [&str; 8] = ["a", "e", "n", "R", "s", "0", "7", "-"];

/// Letters with an escape of each length between them.
const ESCAPES: [&str; 8] = ["a", "e", "n", "s", r"\n", r#"\""#, r"\u00e9", r"\ud83d\ude00"];

/// Characters of two, three and four bytes, and a space.
const SCRIPTS: [&str; 8] = ["\u{e9}", "\u{436}", "\u{5d0}", "\u{928}", "\u{6587}", "\u{d55c}", "\u{1f600}", " "];

/// A generator of pseudorandom numbers, xorshift with 64 bits.
pub(crate) struct Random(u64);

impl Random {
    /// The same numbers in every run.
    pub(crate) fn new() -> Random {
        Random(0x9e37_79b9_7f4a_7c15)
    }

    /// A number below `limit`.
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap_or_default() % limit
    }

    /// `count` items with commas between them.
    fn list(&mut self, count: usize, item: impl Fn(&mut Random) -> String) -> String {
        (0..count).map(|_| item(self)).collect::<Vec<_>>().join(",")
    }

    /// A number of up to 9 digits or a string of up to 15 letters.
    fn value(&mut self) -> String {
        if self.below(5) == 0 {
            (1 + self.below(999_999_999)).to_string()
        } else {
            self.string(&LETTERS, 16)
        }
    }

    /// A string of fewer than `limit` of these characters.
    fn string(&mut self, characters: &[&str], limit: usize) -> String {
        let text: String = (0..self.below(limit))
            .filter_map(|_| characters.get(self.below(characters.len())).copied())
            .collect();
        format!("\"{text}\"")
    }
}

/// The NGSI-LD workload, as it is and indented, and the files that benchmarks of parsers share. A group whose file is not
/// in the corpus is left out.
fn from_corpus(corpus: &Path) -> Vec<Documents> {
    let lines = |name: &str| -> Vec<Vec<u8>> {
        let text = fs::read_to_string(corpus.join(name)).unwrap_or_default();
        text.lines().map(|line| line.as_bytes().to_vec()).collect()
    };
    let file = |name: &str| fs::read(corpus.join(name)).ok().into_iter().collect::<Vec<_>>();
    let entities = lines("ngsi-ld-workload/entities.ndjson");
    // sonic-rs keeps the order of members when it indents.
    let indent = |text: &Vec<u8>| sonic_rs::to_vec_pretty(&sonic_rs::from_slice::<sonic_rs::Value>(text).ok()?).ok();
    let indented = entities.iter().filter_map(indent).collect();
    let groups = [
        Documents {
            name: "entities",
            texts: entities,
        },
        Documents {
            name: "indented entities",
            texts: indented,
        },
        Documents {
            name: "temporal documents",
            texts: lines("ngsi-ld-workload/history.ndjson"),
        },
        Documents {
            name: "context",
            texts: file("ngsi-ld-workload/ngsi-ld-bench-large.jsonld"),
        },
        Documents {
            name: "canada",
            texts: file("nativejson/data/canada.json"),
        },
        Documents {
            name: "citm_catalog",
            texts: file("nativejson/data/citm_catalog.json"),
        },
        Documents {
            name: "twitter",
            texts: file("nativejson/data/twitter.json"),
        },
    ];
    groups.into_iter().filter(|group| !group.texts.is_empty()).collect()
}
