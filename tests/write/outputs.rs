//! Outputs of every behaviour.

use std::{
    fmt::{self, Write as _},
    io,
};

use jstrict::{Document, Format, Value, json, quoted};

/// The most bytes that wait for an `io::Write`.
const LARGEST: usize = 64 * 1024;

/// An array whose text has `length` bytes, of one long string or of numbers.
fn values_of(length: usize) -> [Value; 2] {
    let text = "a".repeat(length - 4);
    let numbers = (0..(length - 1) / 2).map(|_| 7);
    [json!([text]), numbers.collect::<jstrict::Array>().into()]
}

/// An `io::Write` that takes at most `most` bytes in a call, fails after `room` bytes, and writes JSON itself.
struct Output {
    /// What it has.
    bytes: Vec<u8>,
    /// How many bytes it can have.
    room: usize,
    /// How many it takes in one call.
    most: usize,
    /// The calls so far.
    calls: usize,
}

impl Output {
    /// An empty one.
    fn new(room: usize, most: usize) -> Output {
        Output {
            bytes: Vec::new(),
            room,
            most,
            calls: 0,
        }
    }
}

impl io::Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        let own = json!({"calls": self.calls, "of": ["a\n"]}).to_string();
        assert_eq!(own, format!(r#"{{"calls":{},"of":["a\n"]}}"#, self.calls));
        if self.calls % 3 == 1 && self.most < LARGEST {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let taken = bytes.len().min(self.most).min(self.room - self.bytes.len());
        if taken == 0 {
            return Err(io::Error::other(format!("no room after {} calls", self.calls)));
        }
        self.bytes.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        panic!("nobody asked for a flush")
    }
}

#[test]
fn an_output_gets_the_bytes_of_display() {
    for length in [5, 100, 2_047, 2_048, 2_049, 10_000, LARGEST - 1, LARGEST, LARGEST + 1, 3 * LARGEST] {
        for value in values_of(length) {
            for format in [Format::compact(), Format::pretty()] {
                let expected = value.format(&format).to_string();
                for most in [1_000, LARGEST] {
                    let mut out = Output::new(usize::MAX, most);
                    assert!(value.write_to(&mut out, &format).is_ok());
                    assert!(out.bytes == expected.as_bytes(), "{length} bytes in {format:?}");
                    if expected.len() <= LARGEST && most == LARGEST {
                        assert_eq!(out.calls, 1, "{length} bytes in {format:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_first_error_of_an_output_comes_back_and_ends_the_writing() {
    for (length, room) in [(100, 0), (100, 50), (3 * LARGEST, 10), (3 * LARGEST, 2 * LARGEST)] {
        for value in values_of(length) {
            let mut out = Output::new(room, usize::MAX);
            let error = value.write_to(&mut out, &Format::compact()).unwrap_err();
            // The call that failed was the last one.
            assert_eq!(error.to_string(), format!("no room after {} calls", out.calls));
            assert_eq!(out.bytes.len(), room);
        }
    }
}

#[test]
fn more_can_be_written_behind_a_value() -> io::Result<()> {
    let mut lines = Vec::new();
    for value in [json!({"a": 1}), json!("b"), json!([])] {
        value.write_to(&mut lines, &Format::compact())?;
        io::Write::write_all(&mut lines, b"\n")?;
    }
    assert_eq!(lines, b"{\"a\":1}\n\"b\"\n[]\n");
    Ok(())
}

/// Text that fails when it would have more than `room` bytes, and writes JSON for each piece it gets.
struct Text {
    /// What it has.
    text: String,
    /// How many bytes it can have.
    room: usize,
}

impl fmt::Write for Text {
    fn write_str(&mut self, piece: &str) -> fmt::Result {
        let own = Document::parse(format!("[{}, 1]", quoted(piece))).map_err(|_| fmt::Error)?;
        assert_eq!(own.to_string(), format!("[{},1]", quoted(piece)));
        if self.text.len() + piece.len() > self.room {
            return Err(fmt::Error);
        }
        self.text.push_str(piece);
        Ok(())
    }
}

#[test]
fn an_output_of_text_can_write_json_itself_and_can_fail() {
    for length in [5, 5_000, 200_000] {
        for value in values_of(length) {
            let mut out = Text {
                text: String::new(),
                room: usize::MAX,
            };
            assert_eq!(write!(out, "{value}"), Ok(()));
            assert_eq!(out.text, value.to_string());
            out = Text {
                room: out.text.len() - 1,
                text: String::new(),
            };
            assert_eq!(write!(out, "{value}"), Err(fmt::Error));
        }
    }
}
