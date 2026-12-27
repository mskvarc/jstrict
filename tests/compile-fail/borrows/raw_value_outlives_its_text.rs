use jstrict::RawValue;

fn main() {
    let raw = {
        let text = String::from("[1]");
        RawValue::parse(&text).unwrap()
    };
    assert_eq!(raw.as_str(), "[1]");
}
