//! Finds the end of a string, an array or an object in a text that's known to be JSON.
//!
//! Nothing here checks the text. A text that isn't JSON gives an offset that means nothing, and never one past its end.

/// Returns the offset behind the string at the start of `text`, whose first byte is its opening quotation mark.
pub(crate) fn end_of_string(text: &[u8]) -> usize {
    let mut at = 1;
    while let Some(&byte) = text.get(at) {
        at += match byte {
            b'"' => return at + 1,
            // The byte behind it belongs to the escape, and it can be a quotation mark.
            b'\\' => 2,
            _ => 1,
        };
    }
    text.len()
}

/// Returns the offset behind the array or the object at the start of `text`, whose first byte is its opening bracket.
pub(crate) fn end_of_container(text: &[u8]) -> usize {
    let (mut at, mut open) = (0, 0_usize);
    while let Some(&byte) = text.get(at) {
        match byte {
            b'"' => {
                at += end_of_string(text.get(at..).unwrap_or_default());
                continue;
            }
            b'[' | b'{' => open += 1,
            b']' | b'}' if open <= 1 => return at + 1,
            b']' | b'}' => open -= 1,
            _ => {}
        }
        at += 1;
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use crate::scan::skip::{end_of_container, end_of_string};
    use alloc::format;

    /// Every length up to a few blocks, so that the end is at each position of a block, with an escape at each place.
    #[test]
    fn a_string_ends_behind_its_quotation_mark() {
        for length in 0..200 {
            let plain = format!("\"{}\"", "a".repeat(length));
            let behind = format!("{plain},\"b\"]");
            assert_eq!(end_of_string(behind.as_bytes()), plain.len(), "{length}");
            for escape in [r#"\""#, r"\\", r"\n", r"\\\\", r#"\\\""#] {
                for before in [0, length / 2, length] {
                    let string = format!("\"{}{escape}{}\"", "a".repeat(before), "\u{e9}".repeat(length - before));
                    let behind = format!("{string}\"]");
                    assert_eq!(end_of_string(behind.as_bytes()), string.len(), "{string}");
                }
            }
        }
    }

    #[test]
    fn a_container_ends_behind_the_bracket_that_closes_it() {
        for length in 0..200 {
            let filler = "a".repeat(length);
            for container in [
                "[]".into(),
                format!("{{\"{filler}]\":[{{\"}}\":[1,{{}}]}}]}}"),
                format!("[\"{filler}\\\"]\", [[], {length}], \"\\\\\"]"),
                format!("[{}{}]", "[".repeat(length), "]".repeat(length)),
                format!("[{} null ]", " ".repeat(length)),
            ] {
                let behind = format!("{container},]}}\"");
                assert_eq!(end_of_container(behind.as_bytes()), container.len(), "{container}");
            }
        }
    }

    #[test]
    fn a_text_that_is_no_json_ends_at_its_end() {
        for text in ["\"", "\"\\", "\"\\\"", "\"abc"] {
            assert_eq!(end_of_string(text.as_bytes()), text.len().max(1), "{text}");
        }
        for text in ["[", "[[]", "{\"", "[\"]", "{\"\\"] {
            assert_eq!(end_of_container(text.as_bytes()), text.len(), "{text}");
        }
    }
}
