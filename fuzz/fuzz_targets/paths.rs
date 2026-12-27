//! The place of a value has the path that a walk gives the value. So do the place of its key and that of a fault inside of the
//! value, and a place has some path in any other text.
#![no_main]

use jstrict::{Document, Location, ParseOptions, Span};
use libfuzzer_sys::{
    arbitrary::{self, Arbitrary},
    fuzz_target,
};

/// Two texts, and a value of the first one.
#[derive(Arbitrary, Debug)]
struct Input<'a> {
    /// The number of the value in the order of the text.
    number: u16,
    /// Another text.
    other: &'a [u8],
    /// The text.
    text: &'a [u8],
}

/// The path of a place that has to be there.
fn path_in(text: &[u8], place: Option<Location>) -> Option<String> {
    place.map(|place| place.path_in(text))
}

fuzz_target!(|input: Input<'_>| {
    let Input { number, other, text } = input;
    let number = usize::from(number);
    let place = match Document::parse(text) {
        Ok(document) => {
            let mut walk = document.walk();
            let Some(value) = walk.nth(number) else { return };
            let path = Some(walk.path());
            assert_eq!(path_in(text, value.location()), path);
            for member in value.as_object().iter().flat_map(|object| object.members()) {
                assert_eq!(path_in(text, member.key_location()), path_in(text, member.value().location()));
            }
            // A parser that allows only the values in front of it stops at the same place.
            let refused = ParseOptions::new().max_values(number).parse_value(text).err();
            assert_eq!(path_in(text, refused.map(|error| error.location())), path);
            // A text that breaks off behind the first byte is in the value, except that a digit alone is a whole number.
            let start = value.span().map(Span::start);
            if let Some(cut) = start.and_then(|start| text.get(..=start))
                && !cut.last().is_some_and(u8::is_ascii_digit)
            {
                let broken = Document::parse(cut).err();
                assert_eq!(path_in(cut, broken.map(|error| error.location())), path);
            }
            value.location()
        }
        Err(error) => Some(error.location()),
    };
    for text in [text, other] {
        assert!(path_in(text, place).is_some_and(|path| path.is_empty() || path.starts_with('/')));
    }
});
