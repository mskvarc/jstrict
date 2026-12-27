//! The notation, piece by piece, and texts that each grammar allows or not, by hand.

use super::{Grammar, characters};

/// Whether a grammar with one rule allows a text.
fn allows(rule: &str, text: &str) -> bool {
    Grammar::read(&format!("rule = {rule}")).matches("rule", &characters(text)).is_ok()
}

#[test]
fn every_part_of_the_notation_stands_for_its_texts() {
    for (rule, allowed, refused) in [
        ("%x61", &["a"][..], &["", "b", "A", "aa"][..]),
        ("%x61.62.63", &["abc"], &["ab", "abcd", "ABC"]),
        ("%x61-63", &["a", "b", "c"], &["d", "ab"]),
        ("\"a1\"", &["a1", "A1"], &["a", "1"]),
        ("%x61 / %x62 %x63", &["a", "bc"], &["ac", "b"]),
        ("( %x61 / %x62 ) %x63", &["ac", "bc"], &["a", "abc"]),
        ("[ %x61 ] %x62", &["b", "ab"], &["a", "aab"]),
        ("*%x61", &["", "a", "aaa"], &["b", "ab"]),
        ("1*%x61", &["a", "aaa"], &["", "b"]),
        ("*2%x61", &["", "a", "aa"], &["aaa"]),
        ("2*3%x61", &["aa", "aaa"], &["a", "aaaa"]),
        ("2%x61", &["aa"], &["a", "aaa"]),
        ("2( %x61 [ %x62 ] )", &["aa", "aba", "abab"], &["a", "bab"]),
        ("1*DIGIT ; %x61", &["0", "9876543210"], &["", "a", "0a"]),
        ("HEXDIG", &["0", "a", "F"], &["g", "/"]),
        ("*( %x61 *%x61 )", &["", "a", "aaaa"], &["b"]),
    ] {
        for text in allowed {
            assert!(allows(rule, text), "{rule} refuses {text:?}");
        }
        for text in refused {
            assert!(!allows(rule, text), "{rule} allows {text:?}");
        }
    }
}

#[test]
fn a_rule_goes_on_behind_a_line_break_and_its_name_has_any_case() {
    let grammar = Grammar::read("one = %x61 /  ; the first\n      %x62\nTwo = ONE one");
    assert_eq!(grammar.matches("two", &characters("ab")), Ok(()));
    assert_eq!(grammar.matches("two", &characters("a")), Err(1));
}

#[test]
fn every_rule_that_a_grammar_names_is_there() {
    for (grammar, rules) in [(Grammar::json(), 32), (Grammar::json_pointer(), 6), (Grammar::utf_8(), 9)] {
        assert_eq!((grammar.missing(), grammar.rules.len()), (Vec::<&str>::new(), rules));
    }
}

#[test]
fn a_text_has_its_first_fault_where_no_other_text_goes_on() {
    let json = Grammar::json();
    for (text, expected) in [
        (r#" {"a" : [ 1.5e+3 , "\u00e9\n" , { } , true ] } "#, Ok(())),
        ("", Err(0)),
        ("[1,]", Err(3)),
        ("[1 2]", Err(3)),
        ("01", Err(1)),
        ("nul", Err(3)),
        ("nulL", Err(3)),
        ("-", Err(1)),
        ("\"\\x\"", Err(2)),
        ("\"\\u12G4\"", Err(5)),
        ("\"\t\"", Err(1)),
        ("{\"a\":1,}", Err(7)),
        ("[] x", Err(3)),
    ] {
        assert_eq!(json.matches("JSON-text", &characters(text)), expected, "{text}");
    }
}
