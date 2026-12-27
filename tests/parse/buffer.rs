//! What `parse_owned` does with the buffer that it gets.

use jstrict::{Document, ParseErrorKind};

/// A text of several lines with an escape, in a buffer with room for `spare` bytes more.
fn buffer(text: &str, spare: usize) -> Vec<u8> {
    let mut buffer = Vec::with_capacity(text.len() + spare);
    buffer.extend_from_slice(text.as_bytes());
    assert_eq!(buffer.capacity(), text.len() + spare);
    buffer
}

#[test]
fn a_document_keeps_a_buffer_with_a_little_room_and_the_text_in_it() {
    let text = "{\n  \"caf\u{e9}\": [\"\\n\", 1.50]\n}\n";
    for spare in 0..=64 {
        let buffer = buffer(text, spare);
        let address = buffer.as_ptr();
        let document = Document::parse_owned(buffer).unwrap();
        assert_eq!(document.source(), text, "{spare}");
        if spare >= 32 {
            assert_eq!(document.source().as_ptr(), address, "{spare}");
        }
    }
}

#[test]
fn a_buffer_that_is_refused_has_an_error_with_its_place() {
    for spare in [0, 31, 32, 100] {
        let error = Document::parse_owned(buffer("[\n  1,\n  \u{e9}\n]", spare)).unwrap_err();
        assert_eq!((error.kind(), error.unexpected()), (ParseErrorKind::UnexpectedCharacter, Some('\u{e9}')));
        assert_eq!((error.location().line(), error.location().column()), (3, 3));
    }
}

#[test]
fn a_string_and_a_vec_are_taken() {
    assert_eq!(Document::parse_owned(String::from("[1]")).unwrap().source(), "[1]");
    assert_eq!(Document::parse_owned(b"[1]".to_vec()).unwrap().source(), "[1]");
}
