//! Refusing a duplicate key in an object with many members. The unit tests of `parse::duplicates` count how many keys that
//! reads.

use jstrict::{ParseErrorKind, ParseOptions};

/// More members than any object has that is searched without an index.
const MANY: usize = 10_000;

/// The text of an object with `MANY` members, whose keys `key` gives by their numbers.
fn object(key: impl Fn(usize) -> String) -> String {
    let members: Vec<_> = (0..MANY).map(|number| format!("{:?}:{number}", key(number))).collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn a_duplicate_key_is_refused_wherever_it_is() {
    let options = ParseOptions::new().reject_duplicate_keys();
    for (first, second) in [(0, 1), (0, MANY - 1), (MANY / 2, MANY - 1), (17, 18)] {
        let text = object(|number| if number == second { first.to_string() } else { number.to_string() });
        let error = options.parse_value(&text).unwrap_err();
        assert_eq!((error.kind(), error.key()), (ParseErrorKind::DuplicateKey, Some(&*first.to_string())));
        let place = |number: usize| text.match_indices(&format!("\"{first}\":{number}")).next().map(|(place, _)| place);
        let found = (error.first_key_location().map(|at| at.span().start()), Some(error.location().span().start()));
        assert_eq!(found, (place(first), place(second)));
    }
    assert!(options.parse_document(object(|number| number.to_string())).is_ok());
}
