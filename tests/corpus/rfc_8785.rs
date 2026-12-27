//! The test data of the authors of RFC 8785: six documents with their canonical form, and a sequence of doubles whose
//! texts have a known hash.

use std::{fs, iter::from_fn, path::Path};

use jstrict_oracles::{float_text, subject::SUBJECT};
use sha2::{Digest, Sha256};

use crate::{
    files::{below, committed, fetched},
    verdicts::Verdicts,
};

/// The doubles that the sequence starts with, which the `README.md` of the data lists.
const LISTED: usize = 168;

/// The length of the sequence and the hash of its lines, from the table in the `README.md`. A debug build takes a
/// shorter one.
const LINES: (usize, &str) = if cfg!(debug_assertions) {
    (100_000, "22776e6d4b49fa294a0d0f349268e5c28808fe7e0cb2bcbe28f63894e494d4c7")
} else {
    (10_000_000, "b9f8a44a91d46813b21b9602e72f112613c91408db0b8341fb94603d9db135e0")
};

#[test]
fn a_document_has_the_canonical_form_of_the_suite() {
    assert_canonical_forms(&committed("rfc-8785"), 6, 6);
}

/// The port of the authors' code to Go has the same six documents and four small ones, one of them without its bytes.
#[test]
fn a_document_has_the_canonical_form_of_the_port_to_go() {
    let Some(directory) = fetched("jcs-go/testdata") else { return };
    assert_canonical_forms(&directory, 10, 9);
}

/// Fails if one of the documents of a directory has another canonical form than the file with its name in `output`. `outhex`
/// has the bytes of `spelled_out` of these files once more, as numbers.
fn assert_canonical_forms(directory: &Path, documents: usize, spelled_out: usize) {
    let [input, output, hex] = ["input", "output", "outhex"].map(|part| below(&directory.join(part)).unwrap());
    assert_eq!((input.len(), output.len(), hex.len()), (documents, documents, spelled_out));
    for hex in &hex {
        let name = hex.name.strip_suffix(".txt").unwrap();
        let output = output.iter().find(|file| file.name.strip_suffix(".json") == Some(name)).unwrap();
        let bytes: Vec<u8> = str::from_utf8(&hex.text)
            .unwrap()
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect();
        assert_eq!(bytes, output.text, "the two forms of the expected output of {name} differ");
    }
    for (input, output) in input.iter().zip(&output) {
        assert_eq!(input.name, output.name);
        assert_eq!((SUBJECT.canonical)(&input.text).unwrap().as_bytes(), output.text, "{}", input.name);
    }
    Verdicts::of(input.iter().chain(&output)).assert_counts(2 * documents, 0);
}

#[test]
fn the_texts_of_the_doubles_have_the_published_hash() {
    let readme = fs::read_to_string(committed("rfc-8785/README.md")).unwrap();
    let (length, expected) = LINES;
    let reference = hash_of_lines(&readme, length, float_text::double);
    let subject = hash_of_lines(&readme, length, SUBJECT.write_double);
    assert_eq!((reference.as_str(), subject.as_str()), (expected, expected));
}

/// The hash of the first lines of the sequence, each with the bits of a double and its text.
fn hash_of_lines(readme: &str, length: usize, text: fn(f64) -> Option<String>) -> String {
    let mut hash = Sha256::new();
    for value in doubles(readme).take(length) {
        hash.update(format!("{:x},{}\n", value.to_bits(), text(value).unwrap()));
    }
    hash.finalize()
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0xf])
        .filter_map(|digit| char::from_digit(digit.into(), 16))
        .collect()
}

/// The sequence of the script in the `README.md`: the listed doubles, 2,000 around the smallest normal one, and then the
/// finite ones other than zero in a chain of hashes that starts with 32 zero bytes.
fn doubles(readme: &str) -> impl Iterator<Item = f64> {
    let listed = readme
        .split("0x")
        .skip(1)
        .filter_map(|rest| u64::from_str_radix(rest.get(..16)?, 16).ok())
        .take(LISTED);
    let around_normal = (0..2000).map(|step| 0x0010_0000_0000_0000 + step);
    let mut block = [0; 32];
    let chain = from_fn(move || {
        block = Sha256::digest(block).into();
        let (words, _) = block.as_chunks::<8>();
        Some(words.iter().map(|word| u64::from_le_bytes(*word)).collect::<Vec<_>>())
    });
    let hashed = chain.flatten().filter(|&bits| f64::from_bits(bits).is_finite() && f64::from_bits(bits) != 0.0);
    listed.chain(around_normal).chain(hashed).map(f64::from_bits)
}
