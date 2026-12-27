//! The canonical text in pieces.

use jstrict::{Array, CanonicalError, CanonicalErrorKind, Value, canonical, json};
use std::io::{self, Write};

/// An output that keeps the pieces it gets, and fails after `most` of them.
#[derive(Default)]
struct Pieces {
    pieces: Vec<Vec<u8>>,
    most: Option<usize>,
}

impl Write for Pieces {
    fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
        if self.most == Some(self.pieces.len()) {
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        self.pieces.push(piece.to_vec());
        Ok(piece.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        panic!("the output is flushed")
    }
}

/// A text of about 400 KB with containers of all kinds, whose members aren't in order.
fn long() -> Value {
    (0..5_000)
        .map(|n| json!({"b": [n, {}, []], "a": {"z": "a string", "y": [[[]]]}, "": 1.50}))
        .collect::<Array>()
        .into()
}

#[test]
fn the_pieces_are_the_canonical_text() {
    for value in [json!(null), json!([]), json!({}), json!([[], [{}]]), json!("x".repeat(200_000)), long()] {
        let mut out = Pieces::default();
        canonical::write_to(&value, &mut out).unwrap();
        assert_eq!(String::from_utf8(out.pieces.concat()).unwrap(), canonical::to_string(&value).unwrap());
        assert!(out.pieces.iter().all(|piece| piece.len() < 300_000));
    }
}

#[test]
fn a_long_text_goes_out_in_pieces() {
    let mut out = Pieces::default();
    canonical::write_to(&long(), &mut out).unwrap();
    assert!(out.pieces.len() > 3 && out.pieces.iter().all(|piece| piece.len() < 80_000));
}

#[test]
fn the_error_of_the_output_comes_back_and_that_of_the_value_is_in_an_io_error() {
    let mut full = Pieces {
        most: Some(1),
        ..Pieces::default()
    };
    assert_eq!(canonical::write_to(&long(), &mut full).unwrap_err().kind(), io::ErrorKind::StorageFull);
    let twice = Value::parse(r#"[1,{"a":1,"a":2}]"#).unwrap();
    let error = canonical::write_to(&twice, io::sink()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    let inside = error.get_ref().and_then(|error| error.downcast_ref::<CanonicalError>());
    assert_eq!(inside.map(CanonicalError::kind), Some(CanonicalErrorKind::DuplicateKey));
    assert_eq!(inside, canonical::to_string(&twice).as_ref().err());
}
