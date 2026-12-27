//! Texts of any depth, on a stack that has room for a few calls.

use std::thread;

use jstrict::{Document, ParseErrorKind, ParseOptions, Value, ValueRef, View};

/// Runs `work` on a thread with a small stack.
fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(128 * 1024).spawn(work).unwrap();
    thread.join().unwrap();
}

/// The levels of the nesting that starts at `value`, each of which has the next one as its first part.
fn levels(mut value: ValueRef<'_>) -> usize {
    let mut levels = 0;
    loop {
        let next = match value.view() {
            View::Array(items) => items.iter().next(),
            View::Object(object) => object.iter().next().map(|(_, value)| value),
            View::Null | View::Bool(_) | View::Number(_) | View::String(_) => return levels,
        };
        levels += 1;
        match next {
            Some(next) => value = next,
            None => return levels,
        }
    }
}

#[test]
fn deep_texts_are_read_copied_and_refused_without_recursion() {
    const LEVELS: usize = 100_000;
    on_a_small_stack(|| {
        for (open, close) in [("[", "]"), (r#"{"a":"#, "}"), (r#"[{"a":[],"b":"#, "}]")] {
            let middle = if open.starts_with('{') { "1" } else { "[]" };
            let text = open.repeat(LEVELS) + middle + &close.repeat(LEVELS);
            let document = Document::parse(&text).unwrap();
            let value = Value::parse(&text).unwrap();
            assert_eq!(levels(document.root()), levels(ValueRef::from(&value)));
            assert_eq!(levels(document.root()), levels(ValueRef::from(&document.root().to_value())));

            let options = ParseOptions::new().reject_duplicate_keys();
            assert!(options.parse_value(&text).is_ok());
            let error = options.parse_value(open.repeat(LEVELS)).unwrap_err();
            assert_eq!(error.kind(), ParseErrorKind::UnexpectedEnd);
            assert_eq!(error.location().span().start(), open.len() * LEVELS);
        }
    });
}

/// The path has a step for each level, and so many of them take no more stack than one.
#[test]
fn a_place_of_any_depth_has_a_path() {
    const LEVELS: usize = 100_000;
    on_a_small_stack(|| {
        for (open, step) in [("[", "/0"), (r#"[1,{"a~":"#, "/1/a~0")] {
            let text = open.repeat(LEVELS) + "?";
            let error = Value::parse(&text).unwrap_err();
            let path = error.location().path_in(&text);
            assert!(path == step.repeat(LEVELS), "{open}");
        }
    });
}

#[test]
fn a_limit_of_depth_allows_as_many_levels_and_no_more() {
    for levels in [0, 1, 2, 127, 128, 1000] {
        let options = ParseOptions::new().max_depth(levels);
        for (open, close) in [("[", "]"), (r#"{"a":"#, "}")] {
            let deepest = open.repeat(levels) + "1" + &close.repeat(levels);
            assert!(options.parse_value(&deepest).is_ok(), "{levels}");
            let deeper = open.repeat(levels + 1);
            let error = options.parse_document(&deeper).err().unwrap();
            assert_eq!(error.kind(), ParseErrorKind::DepthLimit);
            assert_eq!(error.location().span().range(), open.len() * levels..open.len() * levels + 1);
            assert_eq!(options.parse_value(&deeper), Err(error));
        }
    }
}

/// `max_depth(19)` refuses `fail18.json` of `JSON_checker`, which has 20 levels.
#[test]
fn a_container_that_is_closed_does_not_count() {
    let options = ParseOptions::new().max_depth(2);
    let wide = format!("[{}{{}}]", r#"[],{"a":1},"#.repeat(1000));
    assert!(options.parse_value(&wide).is_ok());
    let error = options.parse_value(r#"[[1], {"a": [2]}]"#).unwrap_err();
    assert_eq!((error.kind(), error.location().column()), (ParseErrorKind::DepthLimit, 13));
}
