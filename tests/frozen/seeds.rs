//! What a seed of a program makes of a text.

use jstrict::{ErrorKind, from_slice_seed, from_str_seed};
use serde::{
    Deserialize,
    Deserializer,
    de::{DeserializeSeed, Error as _},
};

/// Reads the number of a name in a list.
#[derive(Clone)]
struct Named<'a>(&'a [&'a str]);

impl<'de> DeserializeSeed<'de> for Named<'_> {
    type Value = String;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<String, D::Error> {
        let number = usize::deserialize(deserializer)?;
        let name = self.0.get(number).ok_or_else(|| D::Error::custom("no such name"))?;
        Ok((*name).to_owned())
    }
}

#[test]
fn a_seed_reads_a_text_with_what_it_knows() {
    let names = [String::from("a"), String::from("b")];
    let names = names.each_ref().map(String::as_str);
    let seed = Named(&names);
    assert_eq!(from_str_seed(" 1.0 ", seed.clone()).as_deref(), Ok("b"));
    assert_eq!(from_slice_seed(b"0", seed.clone()).as_deref(), Ok("a"));
    for (text, kind, start) in [
        (" 2", ErrorKind::Serde, 1),
        ("\n\"a\"", ErrorKind::Serde, 1),
        ("0 0", ErrorKind::Parse, 2),
        ("", ErrorKind::Parse, 0),
    ] {
        let error = from_str_seed(text, seed.clone()).unwrap_err();
        assert_eq!((error.kind(), error.location().map(|at| at.span().start())), (kind, Some(start)), "{text}");
        assert_eq!(from_slice_seed(text.as_bytes(), seed.clone()), Err(error));
    }
}
