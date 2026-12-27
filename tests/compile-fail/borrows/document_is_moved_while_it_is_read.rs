use jstrict::Document;

fn main() {
    let document = Document::parse("[1]").unwrap();
    let root = document.root();
    drop(document);
    assert!(root.as_array().is_some());
}
