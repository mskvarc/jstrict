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
    parse::{
        build::{Build, Innermost},
        escape,
        fault::Fault,
        padded::PaddedText,
        source::{Byte, Source},
        token::{self, Behind, Literal, Tokens, no_key, no_value},
    },
    scan::level::Level,
};

/// Reads `JSON-text = ws value ws` (RFC 8259 section 2), and passes what it finds to `build`, up to the first fault.
#[inline(always)]
pub(super) fn read<B: Build, L: Level>(text: &PaddedText<'_>, build: &mut B, level: L) -> Result<(), Fault> {
    let tokens = Tokens::new(Source::new(text), level);
    let behind = value(tokens, tokens.first(), build)?;
    tokens.end(behind)
}

/// Reads one value and everything in it, where `token` is its first byte, and passes what it finds to `build`. Returns
/// the first byte of the token after it.
#[inline(always)]
pub(super) fn value<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, mut token: Byte<'a>, build: &mut B) -> Result<Byte<'a>, Fault> {
    let source = tokens.source();
    let mut open = Innermost::TEXT;
    loop {
        if open.container() == Some(Container::Object) {
            if token.value() != b'"' {
                return Err(no_key(source, token, open.children()));
            }
            token = key(tokens, build, token)?;
        }
        open.count_child();
        token = match token.value() {
            b'"' => {
                start(source, build, token)?;
                string(tokens, build, token)?
            }
            b'{' => {
                token = begin(tokens, build, &mut open, Container::Object, token)?;
                if token.value() != b'}' {
                    continue;
                }
                token
            }
            b'[' => {
                token = begin(tokens, build, &mut open, Container::Array, token)?;
                if token.value() != b']' {
                    continue;
                }
                token
            }
            b'-' | b'0'..=b'9' => {
                start(source, build, token)?;
                number(tokens, build, token)?
            }
            first => {
                if matches!(first, b'f' | b'n' | b't') {
                    start(source, build, token)?;
                }
                match literal(tokens, build, token)? {
                    Some(behind) => behind,
                    None => return Err(no_value(source, token, open.container(), open.children())),
                }
            }
        };
        match next_value(tokens, build, &mut open, &mut token)? {
            Some(next) => token = next,
            None => return Ok(token),
        }
    }
}

/// Reads what follows a value (sections 4 and 5). Leaves every container that ends at `token`, then moves past the
/// comma to the next item or member. Returns `None` once the outermost value is complete, and then `token` is the first
/// byte of the token after it.
#[inline(always)]
fn next_value<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, open: &mut Innermost, token: &mut Byte<'a>) -> Result<Option<Byte<'a>>, Fault> {
    while let Some(container) = open.container() {
        match tokens.behind_value(container, *token)? {
            Behind::Next(next) => return Ok(Some(next)),
            Behind::Closed(behind) => {
                let end = tokens.source().offset(behind);
                build.close(open, end).map_err(|_| Fault::no_memory(end))?;
                *token = tokens.token(behind);
            }
        }
    }
    Ok(None)
}

/// Tells `build` that a value starts at `first`.
#[inline(always)]
fn start<'a, B: Build>(source: Source<'a>, build: &mut B, first: Byte<'a>) -> Result<(), Fault> {
    build.start_value().map_err(|refusal| Fault::refused(refusal, source.offset(first.place())))
}

/// Enters the `container` whose bracket is `bracket`, and returns the first byte of the token after the bracket.
#[inline(always)]
fn begin<'a, B: Build, L: Level>(
    tokens: Tokens<'a, L>,
    build: &mut B,
    open: &mut Innermost,
    container: Container,
    bracket: Byte<'a>,
) -> Result<Byte<'a>, Fault> {
    start(tokens.source(), build, bracket)?;
    let start = tokens.source().offset(bracket.place());
    build.open(open, container, start).map_err(|refusal| Fault::refused(refusal, start))?;
    Ok(tokens.token(bracket.behind()))
}

/// Reads the key of a member and the colon (section 4). Returns the first byte of the value.
#[inline(always)]
fn key<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, quote: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let source = tokens.source();
    let start = source.offset(quote.place());
    let end = tokens.key_end(quote);
    let behind = if end.value() == b'"' {
        let behind = end.behind();
        build.key(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
        behind
    } else {
        let (string, behind) = escape::decode(source, start + 1, end, build.decoded())?;
        build.escaped_key(string, start, behind).map_err(|_| Fault::no_memory(start))?;
        source.place(behind)
    };
    tokens.colon(behind)
}

/// Reads a string that is a value (section 7). Returns the first byte of the token after it.
#[inline(always)]
fn string<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, quote: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let source = tokens.source();
    let start = source.offset(quote.place());
    let end = tokens.string_end(quote);
    if end.value() == b'"' {
        let behind = end.behind();
        build.string(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
        return Ok(tokens.token(behind));
    }
    let (string, behind) = escape::decode(source, start + 1, end, build.decoded())?;
    build.escaped_string(string, start, behind).map_err(|_| Fault::no_memory(start))?;
    Ok(tokens.token(source.place(behind)))
}

/// Reads a number (section 6). Returns the first byte of the token after it.
#[inline(always)]
fn number<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, first: Byte<'a>) -> Result<Byte<'a>, Fault> {
    let source = tokens.source();
    let start = source.offset(first.place());
    let behind = tokens.number_end(first)?;
    build.number(start, source.offset(behind)).map_err(|_| Fault::no_memory(start))?;
    Ok(tokens.token(behind))
}

/// Reads `null`, `true` or `false` (section 3). Returns the first byte of the token after it, or `None` if it's none of
/// them.
#[inline(always)]
fn literal<'a, B: Build, L: Level>(tokens: Tokens<'a, L>, build: &mut B, first: Byte<'a>) -> Result<Option<Byte<'a>>, Fault> {
    let Some((literal, length)) = token::literal(first) else {
        return Ok(None);
    };
    let source = tokens.source();
    let start = source.offset(first.place());
    let end = start + length;
    let added = match literal {
        Literal::Null => build.null(start, end),
        Literal::False => build.bool(false, start, end),
        Literal::True => build.bool(true, start, end),
    };
    added.map_err(|_| Fault::no_memory(start))?;
    Ok(Some(tokens.token(source.place(end))))
}

#[cfg(test)]
mod tests;
