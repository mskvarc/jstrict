//! The parser core: one pass over the bytes of a text.
//!
//! The parser reads the text once and hands each value and each key to a [`Build`] along the way. It doesn't make a
//! list of tokens first. It also doesn't recurse, so no text is too deep for it. What a token looks like is in `token`,
//! and here is only which one can follow which.
//!
//! A token starts where the last one ended, so the CPU has to wait for every length that's computed. For a key, the
//! parser finds the end by jumping on its length instead. The CPU can predict that jump, because the same keys come up
//! again and again. The lengths of strings don't repeat like that, so for them the prediction would fail more often
//! than it helps.

#![expect(
    clippy::inline_always,
    reason = "a function that takes a level has to be part of the one that is compiled for it"
)]

use crate::{
    kind::Container,
    memory::NoMemory,
    parse::{
        build::{Build, Innermost},
        fault::{Fault, Stopped},
        padded::PaddedText,
        source::{Byte, Place, Reading, Source, whitespace::Turn},
        token::{self, Behind, Literal, Tokens, no_key, no_value},
    },
    scan::level::Level,
};

/// Reads `JSON-text = ws value ws` (RFC 8259 section 2), and passes what it finds to `build`, up to the first fault.
#[inline(always)]
pub(super) fn read<B: Build, L: Level>(text: &PaddedText<'_>, build: &mut B, level: L) -> Result<(), Fault> {
    let reading = Reading::new(*text);
    let tokens = Tokens::new(Source::new(&reading), level);
    value(tokens, tokens.first(), build)
        .and_then(|behind| tokens.end(behind))
        .map_err(|stopped| reading.fault(stopped))
}

/// Reads one value and everything in it, where `token` is its first byte, and passes what it finds to `build`. Returns
/// the first byte of the token after it.
#[inline(always)]
pub(super) fn value<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, mut token: Byte<'a>, build: &mut B) -> Result<Byte<'a>, Stopped> {
    let source = tokens.source();
    let mut open = Innermost::TEXT;
    loop {
        open.count_child();
        let mut behind = match token.value() {
            b'"' => {
                start(source, build, token)?;
                let end = tokens.string_place(token);
                // In a text without spaces that's what nearly every string is followed by, and one comparison finds it.
                if let (Some(container), Some(next)) = (open.container(), end.quote_behind_string()) {
                    let start = source.offset(token.place());
                    build
                        .string(token.quoted(end.byte()), start, source.offset(end) + 1)
                        .map_err(|_| source.no_memory(start))?;
                    token = match container {
                        Container::Object => key(tokens, build, &open, next)?,
                        Container::Array => next,
                    };
                    continue;
                }
                string(tokens, build, token, end.byte())?
            }
            b'{' => {
                let first = begin(tokens, build, &mut open, Container::Object, token)?;
                if first.value() != b'}' {
                    token = key(tokens, build, &open, first)?;
                    continue;
                }
                close(source, build, &mut open, first)?
            }
            b'[' => {
                let first = begin(tokens, build, &mut open, Container::Array, token)?;
                if first.value() != b']' {
                    token = first;
                    continue;
                }
                close(source, build, &mut open, first)?
            }
            b'-' | b'0'..=b'9' => {
                start(source, build, token)?;
                number(tokens, build, token)?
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
        // Leaves every container that ends here, and goes on to the next item or member (sections 4 and 5).
        token = loop {
            match open.container() {
                Some(Container::Object) => match tokens.behind_member(behind)? {
                    Behind::Next(quote) => break key(tokens, build, &open, quote)?,
                    Behind::Closed(bracket) => behind = close(source, build, &mut open, bracket)?,
                },
                Some(Container::Array) => match tokens.behind_item(behind)? {
                    Behind::Next(item) => break item,
                    Behind::Closed(bracket) => behind = close(source, build, &mut open, bracket)?,
                },
                None => return Ok(tokens.token(behind)),
            }
        };
    }
}

/// Leaves the innermost container, whose closing bracket is `bracket`. Returns the place after it.
#[inline(always)]
fn close<'a, B: Build>(source: Source<'a>, build: &mut B, open: &mut Innermost, bracket: Byte<'a>) -> Result<Place<'a>, Stopped> {
    let behind = bracket.behind();
    let end = source.offset(behind);
    build.close(open, end).map_err(|_| source.no_memory(end))?;
    Ok(behind)
}

/// Tells `build` that a value starts at `first`.
#[inline(always)]
fn start<'a, B: Build>(source: Source<'a>, build: &mut B, first: Byte<'a>) -> Result<(), Stopped> {
    build
        .start_value()
        .map_err(|refusal| source.stop(Fault::refused(refusal, source.offset(first.place()))))
}

/// Enters the `container` whose bracket is `bracket`, and returns the first byte of the token after the bracket.
#[inline(always)]
fn begin<'a, B: Build, L: Level>(
    tokens: Tokens<'a, L>,
    build: &mut B,
    open: &mut Innermost,
    container: Container,
    bracket: Byte<'a>,
) -> Result<Byte<'a>, Stopped> {
    let source = tokens.source();
    start(source, build, bracket)?;
    let start = source.offset(bracket.place());
    build
        .open(open, container, start)
        .map_err(|refusal| source.stop(Fault::refused(refusal, start)))?;
    Ok(tokens.token_on_line(bracket.behind(), Turn::In))
}

/// Reads the key of a member of `open` and the colon (section 4), where `quote` is the first byte of the token that has
/// to be the key. Returns the first byte of the value.
#[inline(always)]
fn key<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, open: &Innermost, quote: Byte<'a>) -> Result<Byte<'a>, Stopped> {
    let source = tokens.source();
    if quote.value() != b'"' {
        return Err(no_key(source, quote, open.children()));
    }
    let start = source.offset(quote.place());
    let end = tokens.key_place(quote);
    if let Some(value) = end.value_behind_key() {
        build
            .key(quote.quoted(end.byte()), start, source.offset(end) + 1)
            .map_err(|_| source.no_memory(start))?;
        return Ok(value);
    }
    let end = end.byte();
    let behind = if end.value() == b'"' {
        let behind = end.behind();
        build
            .key(quote.quoted(end), start, source.offset(behind))
            .map_err(|_| source.no_memory(start))?;
        behind
    } else {
        let (string, behind) = unescape(tokens, build, quote, end)?;
        build.escaped_key(string, start, source.offset(behind)).map_err(|_| source.no_memory(start))?;
        behind
    };
    tokens.colon(behind)
}

/// Reads a string that is a value (section 7), where `end` is what [`Tokens::string_end`] has returned for it. Returns
/// the place after it.
#[inline(always)]
fn string<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, quote: Byte<'a>, end: Byte<'a>) -> Result<Place<'a>, Stopped> {
    let source = tokens.source();
    let start = source.offset(quote.place());
    if end.value() == b'"' {
        let behind = end.behind();
        build
            .string(quote.quoted(end), start, source.offset(behind))
            .map_err(|_| source.no_memory(start))?;
        return Ok(behind);
    }
    let (string, behind) = unescape(tokens, build, quote, end)?;
    build
        .escaped_string(string, start, source.offset(behind))
        .map_err(|_| source.no_memory(start))?;
    Ok(behind)
}

/// Decodes a string or a key with an escape, where `stop` is what [`Tokens::string_end`] has returned for it. Returns its number among the decoded strings, and the place after it.
#[inline(always)]
fn unescape<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, quote: Byte<'a>, stop: Byte<'a>) -> Result<(u32, Place<'a>), Stopped> {
    let source = tokens.source();
    let Some(mut decoded) = build.take_decoded() else {
        return Ok((0, tokens.skip_escapes(stop)?));
    };
    let behind = tokens.unescape(quote, stop, decoded.text_mut());
    let string = decoded.finish();
    build.put_decoded(decoded);
    let behind = behind?;
    match string {
        Ok(string) => Ok((string, behind)),
        Err(NoMemory) => Err(source.no_memory(source.offset(behind))),
    }
}

/// Reads a number (section 6). Returns the place after it.
#[inline(always)]
fn number<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, first: Byte<'a>) -> Result<Place<'a>, Stopped> {
    let source = tokens.source();
    let start = source.offset(first.place());
    let behind = tokens.number_end(first)?;
    build
        .number(first.text_to(behind), start, source.offset(behind))
        .map_err(|_| source.no_memory(start))?;
    Ok(behind)
}

/// Reads `null`, `true` or `false` (section 3). Returns the place after it, or `None` if it's none of them.
#[inline(always)]
fn literal<'a, B: Build>(source: Source<'a>, build: &mut B, first: Byte<'a>) -> Result<Option<Place<'a>>, Stopped> {
    let Some((literal, behind)) = token::literal(first) else {
        return Ok(None);
    };
    let (start, end) = (source.offset(first.place()), source.offset(behind));
    let added = match literal {
        Literal::Null => build.null(start, end),
        Literal::False => build.bool(false, start, end),
        Literal::True => build.bool(true, start, end),
    };
    added.map_err(|_| source.no_memory(start))?;
    Ok(Some(behind))
}

#[cfg(test)]
mod tests;
