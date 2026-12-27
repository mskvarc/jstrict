//! The test data of `parse-number-fxx-test-data`: texts of numbers with the bits of the nearest floats.

use jstrict_oracles::{
    event::{Event, Number},
    reference,
    subject::SUBJECT,
};

use crate::{
    files::{below, fetched},
    verdicts::accepts,
};

/// The lines of all files, and those whose text is a JSON number.
const LINES: (usize, usize) = (5_299_993, 5_299_824);

/// The files.
const FILES: usize = 14;

#[test]
fn a_text_has_the_bits_of_the_nearest_floats() {
    let Some(directory) = fetched("numbers/data") else { return };
    let files = below(&directory).unwrap();
    assert_eq!(files.len(), FILES);
    let (mut lines, mut numbers) = (0, 0);
    for file in &files {
        for line in str::from_utf8(&file.text).unwrap().lines() {
            lines += 1;
            let [_half, single, double, text] = line.split(' ').collect::<Vec<_>>().try_into().unwrap();
            let is_number = is_json_number(text);
            assert_eq!(accepts(text.as_bytes()), is_number, "{}: {line}", file.name);
            if is_number {
                numbers += 1;
                let single = f32::from_bits(u32::from_str_radix(single, 16).unwrap());
                let double = f64::from_bits(u64::from_str_radix(double, 16).unwrap());
                assert_eq!((text.parse(), text.parse()), (Ok(single), Ok(double)), "{}: {line}", file.name);
                let read = ((SUBJECT.read_single)(text), (SUBJECT.read_double)(text));
                assert_eq!(
                    read,
                    (
                        Some(single).filter(|single| single.is_finite()),
                        Some(double).filter(|double| double.is_finite())
                    ),
                    "{}: {line}",
                    file.name
                );
            }
        }
    }
    assert_eq!((lines, numbers), LINES);
}

/// Whether a text is a number of RFC 8259 section 6 and nothing else.
fn is_json_number(text: &str) -> bool {
    reference::read(text.as_bytes()).is_ok_and(|reading| matches!(reading.events.as_slice(), [Event::Number(Number::Text(number))] if number == text))
}
