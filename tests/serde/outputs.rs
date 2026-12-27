//! The text of a type on its way to an `io::Write`.

use std::{cell::Cell, fmt, io};

use jstrict::{Error, ErrorKind, NumberBuf, Value, json, to_string, to_vec, to_writer};
use serde::{
    Serialize,
    Serializer,
    ser::{SerializeMap, SerializeSeq},
};

/// The length from which on a text goes to its output.
const LARGEST: usize = 64 * 1024;

/// An `io::Write` that takes at most `most` bytes in a call and fails when it has `room` bytes. Every third call is
/// interrupted.
struct Output {
    /// What it has got, call by call.
    pieces: Vec<Vec<u8>>,
    /// How many bytes it takes in one call.
    most: usize,
    /// How many bytes it can have.
    room: usize,
    /// The calls so far.
    calls: usize,
}

impl Output {
    /// An empty one.
    fn new(most: usize, room: usize) -> Output {
        let (pieces, calls) = (Vec::new(), 0);
        Output { pieces, most, room, calls }
    }
}

impl io::Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls.is_multiple_of(3) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let taken = bytes.len().min(self.most).min(self.room);
        if taken == 0 {
            return Err(io::Error::new(io::ErrorKind::StorageFull, "no room"));
        }
        self.room -= taken;
        self.pieces.push(bytes[..taken].to_vec());
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        panic!("nobody asked for a flush")
    }
}

/// Text of a type that displays itself in small pieces.
struct Letters(usize);

impl fmt::Display for Letters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (0..self.0).try_for_each(|_| f.write_str("0123456\t"))
    }
}

impl Serialize for Letters {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[test]
fn an_output_that_takes_little_at_once_gets_the_whole_text() {
    let value = (vec!["a string with more than sixteen bytes"; 2_000], json!({"a": [1.5, null]}));
    let text = to_vec(&value).unwrap();
    for most in [1, 1_000, LARGEST] {
        let mut out = Output::new(most, usize::MAX);
        to_writer(&mut out, &value).unwrap();
        assert!(out.pieces.concat() == text, "{most}");
    }
}

#[test]
fn a_long_text_goes_out_in_pieces_that_end_with_a_value() {
    let mebibyte = 1 << 20;
    let numbers: Vec<usize> = (0..mebibyte / 7).map(|number| 100_000 + number).collect();
    let value = [Value::from(numbers.iter().copied().map(Value::from).collect::<Vec<_>>())];
    let letters = Letters(mebibyte / 8);
    let texts = [
        (to_vec(&numbers).unwrap(), piecewise(&numbers), 8),
        (to_vec(&letters).unwrap(), piecewise(&letters), 9),
        // A value of the crate writes itself in pieces of up to 2 KiB.
        (to_vec(&value).unwrap(), piecewise(&value), 2_048),
    ];
    for (text, out, value) in texts {
        assert!(text.len() > mebibyte - 100 && out.pieces.concat() == text);
        let (last, pieces) = out.pieces.split_last().unwrap();
        assert!(pieces.iter().all(|piece| (LARGEST..=LARGEST + value).contains(&piece.len())) && last.len() <= LARGEST + value);
    }
    let mut out = Output::new(usize::MAX, usize::MAX);
    to_writer(&mut out, &[1, 2]).unwrap();
    assert_eq!(out.pieces, [b"[1,2]"]);
}

/// The pieces of `value` at an output that takes whatever it gets.
fn piecewise(value: &impl Serialize) -> Output {
    let mut out = Output::new(usize::MAX, usize::MAX);
    to_writer(&mut out, value).unwrap();
    out
}

#[test]
fn the_error_of_an_output_comes_back_as_it_was() {
    let numbers = vec![1_234_567; 40_000];
    let length = to_vec(&numbers).unwrap().len();
    let mut room = 0;
    while room < length {
        let mut out = Output::new(usize::MAX, room);
        let error = to_writer(&mut out, &numbers).unwrap_err();
        assert_eq!((error.kind(), error.to_string().as_str()), (io::ErrorKind::StorageFull, "no room"));
        assert!(error.downcast::<Error>().is_err());
        assert_eq!(out.pieces.concat().len(), room);
        room += LARGEST;
    }
    let error = to_writer(Output::new(1, LARGEST + 10), &Letters(LARGEST)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::StorageFull);
}

#[test]
fn the_error_of_a_type_is_inside_and_nothing_short_is_written() {
    let mut out = Output::new(usize::MAX, usize::MAX);
    let error = to_writer(&mut out, &(1, f64::NAN)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(error.downcast::<Error>().unwrap().kind(), ErrorKind::NonFinite);
    assert_eq!(out.calls, 0);
}

/// An array that drops the errors of its items, and says how many there were.
struct Careless<'a, T> {
    items: &'a [T],
    dropped: Cell<usize>,
}

impl<T: Serialize> Serialize for Careless<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut array = serializer.serialize_seq(None)?;
        for item in self.items {
            if array.serialize_element(item).is_err() {
                self.dropped.set(self.dropped.get() + 1);
            }
        }
        array.end()
    }
}

#[test]
fn a_type_that_drops_an_error_gets_it_back_once_a_piece_of_the_part_is_gone() {
    let dropped = Cell::new(0);
    let short = Careless {
        items: &[(0, f64::NAN), (1, 1.0)],
        dropped,
    };
    assert_eq!((to_string(&short).unwrap().as_str(), short.dropped.get()), ("[[1,1]]", 1));
    to_writer(io::sink(), &short).unwrap();

    let text = "x".repeat(2 * LARGEST);
    let dropped = Cell::new(0);
    let long = Careless {
        items: &[(&text, f64::NAN), (&text, 1.0)],
        dropped,
    };
    assert_eq!(to_string(&long).unwrap(), format!(r#"[["{text}",1]]"#));
    let mut out = Output::new(usize::MAX, usize::MAX);
    let error = to_writer(&mut out, &long).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(error.downcast::<Error>().unwrap().kind(), ErrorKind::NonFinite);
    assert_eq!(out.pieces.len(), 1);

    // The same for the error of an output, after which it is not called again.
    let numbers = Careless {
        items: &[&text; 10],
        dropped: Cell::new(0),
    };
    let mut out = Output::new(usize::MAX, 0);
    assert_eq!(to_writer(&mut out, &numbers).unwrap_err().kind(), io::ErrorKind::StorageFull);
    assert_eq!((out.calls, numbers.dropped.get()), (1, 10));
}

/// A map with one key, which is longer than a piece.
struct LongKey<T>(T);

impl<T: Serialize> Serialize for LongKey<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("a", &"x".repeat(LARGEST - 100))?;
        map.serialize_entry(&self.0, &0)?;
        map.end()
    }
}

#[test]
fn a_key_is_looked_at_however_long_it_is() {
    let number: NumberBuf = "7".repeat(LARGEST).parse().unwrap();
    for text in [piecewise(&LongKey(&number)), piecewise(&LongKey(Letters(LARGEST)))] {
        let text = text.pieces.concat();
        assert!(Value::parse(&text).unwrap().as_object().is_some_and(|object| object.len() == 2));
    }
    let numbers = vec![1; LARGEST];
    let expected = to_string(&LongKey(&numbers)).unwrap_err();
    let error = to_writer(io::sink(), &LongKey(&numbers)).unwrap_err();
    assert_eq!(error.downcast::<Error>().unwrap(), expected);
}
