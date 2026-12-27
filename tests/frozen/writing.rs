//! The text of values, and that of numbers and strings under the flags of a formatter.

use jstrict::{ArrayRef, Document, Format, Kind, NumberBuf, ObjectRef, ParseError, Str, Value, ValueRef, quoted};
#[cfg(feature = "std")]
use std::io;

/// A value of every kind, with whitespace and with escapes that need not be.
const TEXT: &str = r#" { "b" : [ null , true , false , -0.50E+7 , "\u00e9\/" , [ ] , { } ] , "a" : { "b" : 1 } , "a" : 2 } "#;

/// Its text for `{}`.
const COMPACT: &str = r#"{"b":[null,true,false,-0.50E+7,"é/",[],{}],"a":{"b":1},"a":2}"#;

/// Its text for `{:#}`.
const INDENTED: &str = r#"{
  "b": [
    null,
    true,
    false,
    -0.50E+7,
    "é/",
    [],
    {}
  ],
  "a": {
    "b": 1
  },
  "a": 2
}"#;

#[test]
fn a_str_formats_like_a_str() {
    let (ours, std) = (Str::from("a\"\u{e9}"), "a\"\u{e9}");
    assert_eq!(format!("[{ours}]"), "[a\"\u{e9}]");
    assert_eq!(
        format!("[{ours:5}] [{ours:>5}] [{ours:-^6}] [{ours:.2}] [{ours:-^5.1}] [{ours:05}] [{ours:+#5}]"),
        format!("[{std:5}] [{std:>5}] [{std:-^6}] [{std:.2}] [{std:-^5.1}] [{std:05}] [{std:+#5}]")
    );
}

#[test]
fn a_number_formats_like_an_integer() {
    for integer in [0, 7, -12_345] {
        let number = NumberBuf::from(integer);
        assert_eq!(
            format!("{number}|{number:9}|{number:<9}|{number:*^9}|{number:09}|{number:+}"),
            format!("{integer}|{integer:9}|{integer:<9}|{integer:*^9}|{integer:09}|{integer:+}")
        );
        assert_eq!(format!("{number:.2}"), format!("{integer}"));
    }
    let number: NumberBuf = "-1.50e3".parse().unwrap();
    assert_eq!(format!("{number:.1}|{number:9}|{:09}", number.as_ref()), "-1.50e3|  -1.50e3|-001.50e3");
}

#[test]
fn only_the_alternate_flag_changes_the_text_of_a_value() -> Result<(), ParseError> {
    let (value, document) = (Value::parse(TEXT)?, Document::parse(TEXT)?);
    assert_eq!([format!("{value:+070.3}"), format!("{document:*^9}")], [COMPACT, COMPACT]);
    assert_eq!([format!("{value:#070.3}"), format!("{document:*^#9}")], [INDENTED, INDENTED]);
    let short = Value::parse(r#"[{"a":1}]"#)?;
    let array = short.as_array().map(|array| (format!("{array:20}"), format!("{:20}", ArrayRef::from(array))));
    assert_eq!(array, Some((r#"[{"a":1}]"#.to_owned(), r#"[{"a":1}]"#.to_owned())));
    let object = short.as_array().and_then(|array| array.first()).and_then(Value::as_object);
    let object = object.map(|object| (format!("{object:20}"), format!("{:20}", ObjectRef::from(object))));
    assert_eq!(object, Some((r#"{"a":1}"#.to_owned(), r#"{"a":1}"#.to_owned())));
    for scalar in ["null", "true", "1.50", r#""a""#] {
        let value = Value::parse(scalar)?;
        assert_eq!([format!("{value:#9.1}"), format!("{:>9}", ValueRef::from(&value))], [scalar, scalar]);
    }
    Ok(())
}

#[test]
fn a_value_has_a_compact_text() -> Result<(), ParseError> {
    let (value, document) = (Value::parse(TEXT)?, Document::parse(TEXT)?);
    assert_eq!([value.to_string(), document.to_string(), document.root().to_string()], [COMPACT; 3]);
    assert_eq!([format!("{value}"), format!("{document}"), format!("{}", document.root())], [COMPACT; 3]);
    // Clippy would ask here for a comparison of the value itself, if `to_string` were the method of `ToString`.
    let root = &document.root();
    assert!(value.to_string() == COMPACT && COMPACT == value.to_string() && root.to_string() == COMPACT);
    Ok(())
}

#[test]
fn a_value_has_an_indented_text() -> Result<(), ParseError> {
    let (value, document) = (Value::parse(TEXT)?, Document::parse(TEXT)?);
    assert_eq!([format!("{value:#}"), format!("{document:#}"), format!("{:#}", document.root())], [INDENTED; 3]);
    for text in ["[]", "{}", "7"] {
        assert_eq!(format!("{:#}", Value::parse(text)?), text);
    }
    Ok(())
}

#[test]
fn members_and_numbers_are_written_as_they_are() -> Result<(), ParseError> {
    let text = r#"{"b":1.0,"a":-0,"b":1E+05,"":0.10,"a":{"b":2,"b":2}}"#;
    let (value, document) = (Value::parse(text)?, Document::parse(text)?);
    assert_eq!([value.to_string(), document.to_string()], [text, text]);
    // No string of this text has a space, so the indented text differs in its spaces and line feeds alone.
    assert_eq!(format!("{value:#}").replace([' ', '\n'], ""), text);
    Ok(())
}

#[test]
fn a_string_has_the_shortest_escapes_and_only_where_it_must() {
    // The example of RFC 8785 section 3.2.2.2, and the other characters below U+0020.
    for (text, json) in [
        ("\u{20ac}$\u{f}\nA'B\"\\\\\"/", r#""€$\u000f\nA'B\"\\\\\"/""#),
        ("\0\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}", r#""\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007""#),
        ("\u{8}\t\n\u{b}\u{c}\r\u{e}\u{f}", r#""\b\t\n\u000b\f\r\u000e\u000f""#),
        (
            "\u{10}\u{11}\u{12}\u{13}\u{14}\u{15}\u{16}\u{17}",
            r#""\u0010\u0011\u0012\u0013\u0014\u0015\u0016\u0017""#,
        ),
        (
            "\u{18}\u{19}\u{1a}\u{1b}\u{1c}\u{1d}\u{1e}\u{1f}",
            r#""\u0018\u0019\u001a\u001b\u001c\u001d\u001e\u001f""#,
        ),
        (" </\u{7f}\u{80}\u{2028}\u{2029}\u{1f600}", "\" </\u{7f}\u{80}\u{2028}\u{2029}\u{1f600}\""),
    ] {
        assert_eq!([Value::from(text).to_string(), quoted(text).to_string()], [json, json]);
    }
}

#[test]
fn a_format_has_the_indent_that_was_chosen_last() -> Result<(), ParseError> {
    let value = Value::parse(TEXT)?;
    let text = |format: Format| value.format(&format).to_string();
    assert_eq!([text(Format::compact()), text(Format::pretty())], [COMPACT, INDENTED]);
    for width in [0, 1, 2, 4] {
        let spaces = INDENTED.replace("  ", &" ".repeat(width.into()));
        let tabs = INDENTED.replace("  ", &"\t".repeat(width.into()));
        for format in [Format::compact(), Format::pretty()] {
            assert_eq!(
                [text(format.clone().indent_spaces(width)), text(format.clone().indent_tabs(width))],
                [&*spaces, &*tabs]
            );
            assert_eq!(text(format.clone().indent_tabs(3).indent_spaces(width)), spaces);
            assert_eq!(text(format.indent_spaces(3).indent_tabs(width)), tabs);
        }
    }
    Ok(())
}

/// Is interrupted at every second call, takes three bytes at the others, and fails when it has 30.
#[cfg(feature = "std")]
struct Slow {
    /// How often it was called.
    calls: usize,
    /// What it has taken.
    taken: Vec<u8>,
}

#[cfg(feature = "std")]
impl io::Write for Slow {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls % 2 == 1 {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if self.taken.len() == 30 {
            return Err(io::Error::other("full"));
        }
        let piece: Vec<u8> = bytes.iter().copied().take(3).collect();
        self.taken.extend_from_slice(&piece);
        Ok(piece.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
#[test]
fn an_output_of_bytes_gets_the_text_or_gives_its_error() -> Result<(), ParseError> {
    let (value, document) = (Value::parse(TEXT)?, Document::parse(TEXT)?);
    for (format, text) in [(Format::compact(), COMPACT), (Format::pretty(), INDENTED)] {
        let mut bytes = Vec::new();
        assert!(value.write_to(&mut bytes, &format).is_ok() && document.root().write_to(&mut bytes, &format).is_ok());
        assert_eq!(String::from_utf8(bytes).as_deref(), Ok([text, text].concat().as_str()));
        let mut out = Slow { calls: 0, taken: Vec::new() };
        let error = value.write_to(&mut out, &format).err();
        assert_eq!(error.map(|error| error.to_string()).as_deref(), Some("full"));
        assert_eq!(text.as_bytes().first_chunk::<30>().map(<[u8; 30]>::as_slice), Some(&*out.taken));
    }
    let mut out = Slow { calls: 0, taken: Vec::new() };
    assert!(Value::from("a text").write_to(&mut out, &Format::compact()).is_ok());
    assert_eq!(out.taken, b"\"a text\"");
    Ok(())
}

/// Takes everything and panics when it is flushed.
#[cfg(feature = "std")]
struct NeverFlushed(Vec<u8>);

#[cfg(feature = "std")]
impl io::Write for NeverFlushed {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        panic!("the caller flushes")
    }
}

#[cfg(feature = "std")]
#[test]
fn an_output_of_bytes_is_not_flushed() -> Result<(), ParseError> {
    let (value, document) = (Value::parse(TEXT)?, Document::parse(TEXT)?);
    let mut out = NeverFlushed(Vec::new());
    assert!(value.write_to(&mut out, &Format::compact()).is_ok() && document.root().write_to(&mut out, &Format::compact()).is_ok());
    assert_eq!(String::from_utf8(out.0).as_deref(), Ok([COMPACT, COMPACT].concat().as_str()));
    Ok(())
}

#[test]
fn a_kind_has_its_name() {
    let kinds = [Kind::Null, Kind::Bool, Kind::Number, Kind::String, Kind::Array, Kind::Object];
    assert_eq!(kinds.map(|kind| kind.to_string()), ["null", "boolean", "number", "string", "array", "object"]);
}
