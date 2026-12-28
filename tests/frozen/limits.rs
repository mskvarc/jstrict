//! Texts and values that somebody chose to be harmful.

use jstrict::{Array, Document, Format, Number, NumberBuf, Object, ParseOptions, ShapeError, Value, ValueRef, canonical, quoted};
use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    hint::black_box,
    thread,
    time::{Duration, Instant},
};

/// The levels, items, members or digits of the smaller text of a shape.
const FEW: usize = 2_000;

/// How many times as many the larger text has.
const TIMES: u8 = 64;

/// How many times slower than in proportion the larger text may be. A quadratic step is 64 times slower.
const SLACK: u32 = 4;

/// What the larger text may take in any case, because a small part of a second is measured badly.
const PAUSE: Duration = Duration::from_secs(2);

/// How often the times are taken before they count, because a machine is not as fast at one time as at another.
const ATTEMPTS: usize = 3;

/// A stack without room for a call for each of a hundred thousand levels.
const SMALL_STACK: usize = 128 * 1024;

/// Does everything that reads, copies, compares or writes a value.
fn use_all_of(value: ValueRef<'_>) {
    let copy = value.to_value();
    assert!(copy == value && copy.is_identical(value) && copy.clone() == copy);
    let hasher = RandomState::new();
    assert_eq!(hasher.hash_one(&copy), hasher.hash_one(value));
    let text = value.to_string();
    assert_eq!(copy.to_string(), text);
    black_box(value.format(&Format::pretty().indent_spaces(0)).to_string());
    #[cfg(feature = "std")]
    assert!(copy.write_to(Vec::new(), &Format::compact()).is_ok());
    black_box(canonical::to_string(value).is_ok());
    black_box(format!("{copy:?}"));
    assert_eq!(value.walk().count(), ValueRef::from(&copy).walk().count());
}

/// Does everything that a program can do with a number.
fn use_all_of_a_number(number: &Number) {
    black_box((number.to_i64(), number.to_u64(), number.to_i128(), number.to_u128()));
    black_box((number.to_f64(), number.to_f32(), number.to_f64_rounded(), number.to_f32_rounded()));
    assert_eq!(*number, *number.to_owned());
    black_box(RandomState::new().hash_one(number));
}

/// Reads a text in every way and, if it is JSON, does everything with it.
fn read(text: &[u8]) {
    let strict = ParseOptions::new().max_depth(3).reject_duplicate_keys();
    black_box((
        strict.parse_value(text).map_err(|error| error.to_string()).is_ok(),
        strict.parse_document(text).is_ok(),
    ));
    match (Value::parse(text), Document::parse(text)) {
        (Ok(value), Ok(document)) => {
            use_all_of(ValueRef::from(&value));
            use_all_of(document.root());
        }
        (Err(error), Err(other)) => {
            assert_eq!(error, other);
            black_box(format!("{error} {error:#} {error:?}"));
        }
        (value, document) => panic!("{value:?} and {document:?}"),
    }
}

/// Every start of a text, the text without each of its bytes, and with another byte in the place of each.
#[test]
fn no_text_and_no_allowed_argument_makes_a_function_panic() {
    let text = "{\"a\\n\":[1.5e+3,-0,1e999,\"\\ud83d\\ude00\u{e9}\\u0000\",true,null],\"\":{\"b\":false},\"\":{}}".as_bytes();
    read(text);
    for place in 0..text.len() {
        let (before, after) = (&text[..place], &text[place + 1..]);
        read(before);
        read(&[before, after].concat());
        for byte in *b"\"\\[]{},:0.eu\xff\x80\xe2\0" {
            read(&[before, &[byte], after].concat());
        }
    }
    let mut object = Object::new();
    object.insert_at(0, "", Value::Null);
    object.insert_at(1, "", Value::Null);
    assert_eq!((object.rename_key("a", ""), object.len()), (0, 2));
    let mut array = Array::new();
    array.insert(0, Value::Null);
    array.insert(1, Value::Null);
    array.truncate(usize::MAX);
    assert!(array.pop().is_some() && array.pop().is_some() && array.pop().is_none());
    assert!(ParseOptions::new().max_depth(usize::MAX).parse_value("[[]]").is_ok());
    let value = Value::parse("[[1]]").unwrap();
    // Lines with 255 and 510 spaces or tabs, around the two brackets, and one digit and four line feeds.
    for format in [Format::pretty().indent_spaces(u8::MAX), Format::pretty().indent_tabs(u8::MAX)] {
        assert_eq!(value.format(&format).to_string().len(), 255 + 510 + 255 + 4 + 1 + 4);
    }
}

/// A type of a program that contains itself.
struct Tree(Vec<Tree>);

impl TryFrom<ValueRef<'_>> for Tree {
    type Error = ShapeError;

    fn try_from(value: ValueRef<'_>) -> Result<Tree, ShapeError> {
        value.try_into().map(Tree)
    }
}

impl Tree {
    /// The levels of the first branch.
    fn levels(&self) -> usize {
        1 + self.0.first().map_or(0, Tree::levels)
    }
}

#[test]
fn a_value_of_any_depth_needs_no_stack() {
    let levels = 100_000;
    let text = [&r#"[{"a":"#.repeat(levels / 2), "1.50", &r#","b":[]}]"#.repeat(levels / 2)].concat();
    let work = move || {
        let (value, document) = (Value::parse(&text).unwrap(), Document::parse(&text).unwrap());
        use_all_of(ValueRef::from(&value));
        use_all_of(document.root());
        assert_eq!(value, document);
        assert!(ParseOptions::new().reject_duplicate_keys().parse_value(&text).is_ok());
        let cut = text.strip_suffix(']').unwrap();
        assert_eq!(Value::parse(cut).unwrap_err().location().span().start(), cut.len());
        drop((value, document));
        // A type that contains itself calls itself for each level, which the options limit.
        let limited = ParseOptions::new().max_depth(8);
        let read = |levels| Some(Tree::try_from(limited.parse_document(["[".repeat(levels), "]".repeat(levels)].concat()).ok()?.root()).unwrap());
        assert_eq!((read(8).map(|tree| tree.levels()), read(levels).is_none()), (Some(8), true));
    };
    thread::Builder::new().stack_size(SMALL_STACK).spawn(work).unwrap().join().unwrap();
}

#[test]
fn a_parse_with_a_limit_needs_no_stack_for_any_depth() {
    let levels = 100_000;
    let text = "[".repeat(levels) + &"]".repeat(levels);
    let work = move || {
        let (deep, many) = (ParseOptions::new().max_depth(levels), ParseOptions::new().max_values(levels));
        for options in [&deep, &many, &deep.clone().max_values(levels), &deep.clone().reject_duplicate_keys()] {
            let (value, document) = (options.parse_value(&text).unwrap(), options.parse_document(&text).unwrap());
            assert_eq!(value, document);
            let cut = text.strip_suffix(']').unwrap();
            let errors = (options.parse_value(cut).unwrap_err(), options.parse_document(cut).unwrap_err());
            assert_eq!((errors.0.location().span().start(), &errors.0), (cut.len(), &errors.1));
        }
        for options in [ParseOptions::new().max_depth(levels - 1), ParseOptions::new().max_values(levels - 1)] {
            let errors = (options.parse_value(&text).unwrap_err(), options.parse_document(&text).unwrap_err());
            assert_eq!((errors.0.location().span().start(), &errors.0), (levels - 1, &errors.1));
        }
    };
    thread::Builder::new().stack_size(SMALL_STACK).spawn(work).unwrap().join().unwrap();
}

/// Makes a text of a size, or the key with a number.
type OfNumber = fn(usize) -> String;

/// Checks that `work` takes time in proportion to its size. A step that takes quadratic memory has to fill it, so it takes the
/// time too.
fn assert_in_proportion(name: &str, work: impl Fn(usize) -> Duration) {
    let mut times = Vec::new();
    for _ in 0..ATTEMPTS {
        let (small, large) = (work(FEW), work(FEW * usize::from(TIMES)));
        if large < small * u32::from(TIMES) * SLACK + PAUSE {
            return;
        }
        times.push((small, large));
    }
    panic!("{name}: {times:?}");
}

/// Does everything with a text that is JSON, and says how long that takes.
fn time_of(text: &str) -> Duration {
    let start = Instant::now();
    let (value, document) = (Value::parse(text).unwrap(), Document::parse(text).unwrap());
    use_all_of(ValueRef::from(&value));
    use_all_of(document.root());
    black_box(ParseOptions::new().reject_duplicate_keys().parse_value(text).is_ok());
    black_box(value.as_number().map(use_all_of_a_number));
    let last = document.walk().last().and_then(ValueRef::location);
    black_box(last.map(|at| at.path_in(text)));
    if let (Some(object), Some(reference)) = (value.as_object(), document.root().as_object()) {
        assert_eq!(object.duplicates().count(), reference.duplicates().count());
        let mut sorted = object.clone();
        sorted.sort_keys();
        assert_eq!(sorted, *object);
    }
    black_box(quoted(text).to_string());
    start.elapsed()
}

/// The object with these members.
fn members(count: usize, member: impl Fn(usize) -> String) -> String {
    let members: Vec<_> = (0..count).map(member).collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn the_time_grows_with_the_text_and_not_faster() {
    let shapes: [(&str, OfNumber); 8] = [
        ("levels of arrays", |count| ["[".repeat(count), "]".repeat(count)].concat()),
        ("levels with a duplicate key", |count| {
            [&r#"{"a":0,"a":"#.repeat(count), "0", &"}".repeat(count)].concat()
        }),
        ("different keys", |count| members(count, |number| format!("\"{number}\":0"))),
        ("one key", |count| members(count, |number| format!("\"a\":{number}"))),
        ("items and lines", |count| format!("[{}0]", "0,\n".repeat(count))),
        ("escapes", |count| format!("\"{}\"", "\\u0000".repeat(count))),
        ("digits", |count| format!("[{0},{0}]", "9".repeat(count))),
        ("zeros behind a point", |count| format!("0.{}1", "0".repeat(count))),
    ];
    for (name, shape) in shapes {
        assert_in_proportion(name, |count| time_of(&shape(count)));
    }
}

#[test]
fn the_other_members_do_not_slow_down_a_lookup() {
    let keys: [(&str, OfNumber); 3] = [
        ("short keys", |number| number.to_string()),
        ("keys with one start", |number| format!("http://example.com/a/long/start/{number}")),
        ("keys with one end", |number| format!("{number}/and/a/long/end/of/the/key")),
    ];
    for (name, key) in keys {
        assert_in_proportion(name, |count| {
            let keys: Vec<_> = (0..count).map(key).collect();
            let start = Instant::now();
            let (mut pushed, mut inserted) = (Object::new(), Object::new());
            for key in &keys {
                pushed.push(key, 0);
                assert!(inserted.insert(key, 0).is_none());
            }
            let document = Document::parse(pushed.to_string()).unwrap();
            let members = document.root().as_object().unwrap();
            for key in &keys {
                assert!(pushed.contains_key(key) && pushed.get_last(key).is_some() && pushed.get_required(key).is_ok());
                assert!(members.contains_key(key) && members.get_last(key).is_some() && members.get_required(key).is_ok());
                let absent = &format!("{key}!");
                assert!(inserted.get_last(absent).is_none() && members.get_last(absent).is_none());
            }
            start.elapsed()
        });
    }
}

#[test]
fn a_large_exponent_costs_its_digits_alone() {
    let numbers = [
        "1e999999999999999999",
        "1e-999999999999999999",
        "-10e999999999999999998",
        "0e999999999999999999",
    ];
    let numbers = numbers.map(|text| text.parse::<NumberBuf>().unwrap());
    for number in &numbers {
        use_all_of_a_number(number);
        black_box(canonical::to_string(&Value::from(number)).is_ok());
    }
    assert!(numbers[0] != numbers[1] && numbers[0] != numbers[2] && numbers[3] == NumberBuf::from(0));
    assert_eq!(numbers[0], "10e999999999999999998".parse::<NumberBuf>().unwrap());
}
