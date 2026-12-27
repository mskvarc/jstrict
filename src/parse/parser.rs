//! The parser core: one pass over the bytes of a text.
//!
//! The parser reads the text once and hands each value and each key to a [`Build`] along the way. It doesn't make a
//! list of tokens first. It also doesn't recurse, so no text is too deep for it.
//!
//! A token starts where the last one ended, so the CPU has to wait for every length that's computed. For a key, the
//! parser finds the end by jumping on its length instead. The CPU can predict that jump, because the same keys come up
//! again and again. The lengths of strings don't repeat like that, so for them the prediction would fail more often
//! than it helps.

use crate::{
    kind::Container,
    number::grammar,
    parse::{
        build::{Build, Innermost},
        escape,
        expected::Expected,
        fault::Fault,
        padded::PaddedText,
        source::{Byte, Source},
    },
};

/// Reads `JSON-text = ws value ws` (RFC 8259 section 2), and passes what it finds to `build`, up to the first fault.
pub(super) fn read<B: Build>(text: &PaddedText<'_>, build: &mut B) -> Result<(), Fault> {
    let source = Source::new(text);
    let mut open = Innermost::TEXT;
    let mut token = source.start().token();
    loop {
        if open.container() == Some(Container::Object) {
            if token.value() != b'"' {
                return Err(no_key(source, token, open.children()));
            }
            token = key(source, build, token)?;
        }
        open.count_child();
        let behind = match token.value() {
            b'"' => {
                start(source, build, token)?;
                string(source, build, token)?
            }
            b'{' => {
                token = begin(source, build, &mut open, Container::Object, token)?;
                if token.value() != b'}' {
                    continue;
                }
                token
            }
            b'[' => {
                token = begin(source, build, &mut open, Container::Array, token)?;
                if token.value() != b']' {
                    continue;
                }
                token
            }
            b'-' | b'0'..=b'9' => {
                start(source, build, token)?;
                number(source, build, token)?
            }
            first => {
                if matches!(first, b'f' | b'n' | b't') {
                    start(source, build, token)?;
                }
                match literal(source, build, token)? {
                    Some(behind) => behind,
                    None => return Err(no_value(source, token, open.container(), open.children())),
                }
            }
        };
        match next_value(source, build, &mut open, behind)? {
            Some(next) => token = next,
            None => return Ok(()),
        }
    }
}

/// Tells `build` that a value starts at `first`.
#[inline]
fn start<'a, B: Build>(source: Source<'a>, build: &mut B, first: Byte<'a>) -> Result<(), Fault> {
    build.start_value().map_err(|refusal| Fault::refused(refusal, source.offset(first.place())))
}

/// Enters the `container` whose bracket is `bracket`, and returns the first byte of the token after the bracket.
#[inline]
fn begin<'a, B: Build>(source: Source<'a>, build: &mut B, open: &mut Innermost, container: Container, bracket: Byte<'a>) -> Result<Byte<'a>, Fault> {
    start(source, build, bracket)?;
    let start = source.offset(bracket.place());
    build.open(open, container, start).map_err(|refusal| Fault::refused(refusal, start))?;
    Ok(bracket.behind().token())
}

/// Reads what follows a value (sections 4 and 5). Leaves every container that ends at `token`, then moves past the
/// comma to the next item or member. Returns `None` at the end of the text.
#[inline]
fn next_value<'a, B: Build>(source: Source<'a>, build: &mut B, open: &mut Innermost, mut token: Byte<'a>) -> Result<Option<Byte<'a>>, Fault> {
    loop {
        match (open.container(), token.value()) {
            (Some(_), b',') => return Ok(Some(token.behind().token())),
            (Some(Container::Object), b'}') | (Some(Container::Array), b']') => {
                let behind = token.behind();
                let end = source.offset(behind);
                build.close(open, end).map_err(|_| Fault::no_memory(end))?;
                token = behind.token();
            }
            (None, 0) if source.is_end(token.place()) => return Ok(None),
            (within, _) => return Err(no_end(source, token, within)),
        }
    }
}

/// Reads the key of a member and the colon (section 4). Returns the first byte of the value.
#[inline]
fn key<'a, B: Build>(source: Source<'a>, build: &mut B, quote: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let start = source.offset(quote.place());
    let end = quote.behind().key_end();
    let behind = if end.value() == b'"' {
        let behind = end.behind();
        build.key(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
        behind
    } else {
        let (string, behind) = escape::decode(source, start + 1, end, build.decoded())?;
        build.escaped_key(string, start, behind).map_err(|_| Fault::no_memory(start))?;
        source.place(behind)
    };
    let colon = behind.token();
    if colon.value() != b':' {
        return Err(source.unexpected(Expected::Colon, colon.place()));
    }
    Ok(colon.behind().token())
}

/// Reads a string that is a value (section 7). Returns the first byte of the token after it.
#[inline]
fn string<'a, B: Build>(source: Source<'a>, build: &mut B, quote: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let start = source.offset(quote.place());
    let end = quote.behind().string_end();
    if end.value() == b'"' {
        let behind = end.behind();
        build.string(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
        return Ok(behind.token());
    }
    let (string, behind) = escape::decode(source, start + 1, end, build.decoded())?;
    build.escaped_string(string, start, behind).map_err(|_| Fault::no_memory(start))?;
    Ok(source.place(behind).token())
}

/// Reads a number (section 6). Returns the first byte of the token after it.
#[inline]
fn number<'a, B: Build>(source: Source<'a>, build: &mut B, number: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let start = source.offset(number.place());
    let behind = grammar::end(number).map_err(|fault| source.unexpected(Expected::Digit, fault.place()))?.place();
    build.number(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
    Ok(behind.token())
}

/// Reads `null`, `true` or `false` (section 3). Returns the first byte of the token after it, or `None` if it's none of
/// them.
#[inline]
fn literal<'a, B: Build>(source: Source<'a>, build: &mut B, first: Byte<'a>) -> Result<Option<Byte<'a>>, Fault> {
    let place = first.place();
    let start = source.offset(place);
    let (end, added) = if place.starts_with(b"true") {
        let end = start + 4;
        (end, build.bool(true, start, end))
    } else if place.starts_with(b"null") {
        let end = start + 4;
        (end, build.null(start, end))
    } else if place.starts_with(b"false") {
        let end = start + 5;
        (end, build.bool(false, start, end))
    } else {
        return Ok(None);
    };
    added.map_err(|_| Fault::no_memory(start))?;
    Ok(Some(source.place(end).token()))
}

/// Returns the fault for `first`, which can't start a value although one has to start there. It's directly in `within`,
/// which has `children` children including this one. If a literal starts there, the fault is at the first character
/// that doesn't belong to the literal.
#[cold]
#[inline(never)]
fn no_value<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>, children: u32) -> Fault {
    let (expected, name) = match (first.value(), within, children) {
        (b'n', _, _) => (Expected::Null, "null"),
        (b't', _, _) => (Expected::True, "true"),
        (b'f', _, _) => (Expected::False, "false"),
        (_, None, _) => (Expected::Value, ""),
        (_, Some(Container::Object), _) => (Expected::MemberValue, ""),
        (_, Some(Container::Array), 1) => (Expected::FirstItem, ""),
        (_, Some(Container::Array), _) => (Expected::Item, ""),
    };
    let start = source.offset(first.place());
    let same = (start..)
        .zip(name.bytes())
        .take_while(|&(offset, byte)| source.get(offset) == Some(byte))
        .count();
    source.unexpected_at(expected, start + same)
}

/// Returns the fault for `first`, which isn't a key although one has to start there, after `members` members.
#[cold]
#[inline(never)]
fn no_key<'a>(source: Source<'a>, first: Byte<'a>, members: u32) -> Fault {
    let expected = if members == 0 { Expected::FirstKey } else { Expected::Key };
    source.unexpected(expected, first.place())
}

/// Returns the fault for `first`, which follows a value in `within` where only a comma or the end is allowed.
#[cold]
#[inline(never)]
fn no_end<'a>(source: Source<'a>, first: Byte<'a>, within: Option<Container>) -> Fault {
    let before = source.offset(first.place()).checked_sub(1).and_then(|before| source.get(before));
    let expected = match within {
        // A number that starts with any other digit takes all the digits that follow it. So this digit comes after a
        // zero that starts a number.
        _ if before == Some(b'0') && first.value().is_ascii_digit() => Expected::LoneZero,
        None => Expected::End,
        Some(Container::Array) => Expected::NextItem,
        Some(Container::Object) => Expected::NextMember,
    };
    source.unexpected(expected, first.place())
}

#[cfg(test)]
mod tests;
