//! Writes texts for programs in other languages, for `tests/oracles/languages/compare-texts.sh`.
//!
//! Standard input has the paths of files. Standard output gets each text as a JSON string on a line of its own: those of the
//! files that are UTF-8, and generated ones. Some of these are JSON and the others have one fault.

use std::{
    fs,
    io::{self, BufRead, Write},
};

use jstrict_oracles::pairs::{Random, pair};

/// How many values are written, and how many of them are broken in one place each.
const TEXTS: usize = 200_000;

/// What breaks a text: it takes the place of up to two bytes, or stands between two.
const PIECES: [&str; 16] = ["", "}", "]", "[", "{", ",", ":", "\"", "x", "\\", "0", "-", ".", " ", "null", "\u{e9}"];

/// The first and the last characters of the ranges that UTF-16 and UTF-8 sort in another order, and those that have an escape.
const CHARACTERS: [char; 20] = [
    '\0',
    '\u{8}',
    '\n',
    '\u{1f}',
    ' ',
    '"',
    '/',
    '1',
    '\\',
    'a',
    '\u{7f}',
    '\u{80}',
    '\u{7ff}',
    '\u{2028}',
    '\u{d7ff}',
    '\u{e000}',
    '\u{fb33}',
    '\u{ffff}',
    '\u{10000}',
    '\u{10ffff}',
];

/// The longest file that is taken. A few are far longer and show nothing more.
const LONGEST: usize = 1_000_000;

fn main() -> io::Result<()> {
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut write = |text: &str| -> io::Result<()> {
        serde_json::to_writer(&mut output, text)?;
        output.write_all(b"\n")
    };
    for path in io::stdin().lock().lines() {
        if let Ok(text) = String::from_utf8(fs::read(path?)?)
            && text.len() <= LONGEST
        {
            write(&text)?;
        }
    }
    let mut random = Random::new(1);
    for _ in 0..TEXTS {
        write(&value(&mut random))?;
        let (text, _) = pair(&mut |bound| random.below(bound));
        write(&broken(text, &mut random))?;
    }
    output.flush()
}

/// An object with other keys each, whose values are arrays of doubles and strings.
fn value(random: &mut Random) -> String {
    let members: Vec<_> = (0..random.below(6))
        .map(|number| {
            let key: String = (0..random.below(4)).filter_map(|_| CHARACTERS.get(random.below(CHARACTERS.len()))).collect();
            // The number keeps the keys of an object apart.
            format!("{}:[{},{}]", quoted(&format!("{key}{number}")), double(random), quoted(&key))
        })
        .collect();
    format!("{{{}}}", members.join(","))
}

/// A text as a string of JSON.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// The text of a double in one of several spellings. Half of them have any bits, and the others are near a power of ten.
fn double(random: &mut Random) -> String {
    let bits = (0..4).fold(0, |bits, _| bits << 16 | u64::try_from(random.below(1 << 16)).unwrap_or_default());
    let any = f64::from_bits(bits);
    let near = format!("{}e{}", random.below(100_000), random.below(50));
    let double = if random.below(2) == 0 { any } else { near.parse().unwrap_or(any) * 1e-25 };
    let double = if double.is_finite() { double } else { 0.5 };
    match random.below(3) {
        0 => format!("{double:e}"),
        1 => format!("{double:.20E}"),
        _ => format!("{double:.16e}"),
    }
}

/// `text` with one change, and not much of it if it is long.
fn broken(mut text: String, random: &mut Random) -> String {
    text.truncate(text.floor_char_boundary(400));
    let place = text.floor_char_boundary(random.below(text.len() + 1));
    let end = text.ceil_char_boundary((place + random.below(3)).min(text.len()));
    text.replace_range(place..end, PIECES.get(random.below(PIECES.len())).copied().unwrap_or_default());
    text
}
