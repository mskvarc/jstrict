//! Several texts in one, each on a line of its own.

use jstrict::{Document, Value, json};

#[test]
fn a_line_feed_inside_of_a_string_is_an_escape_so_lines_cuts_between_the_texts() {
    let values = [
        json!({"message": "two\nlines\r\nand \u{2028} more", "keys\n": null}),
        json!("\n"),
        json!([1.50, [], {}]),
    ];
    let text = values.each_ref().map(Value::to_string).join("\n") + "\n";
    let read: Vec<Value> = text.lines().map(|line| line.parse().unwrap()).collect();
    assert_eq!(read, values);
    assert!(Document::parse("\"\n\"").is_err());
    let spaced = text.replace('\n', " \r\n ");
    assert!(spaced.trim_end().lines().map(|line| Value::parse(line).unwrap()).eq(values));
}
