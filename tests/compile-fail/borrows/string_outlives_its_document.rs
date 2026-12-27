use jstrict::Document;

fn main() {
    let name = {
        let document = Document::parse(r#"{"name": "a"}"#).unwrap();
        document.root().get_required("name").unwrap().as_str().unwrap()
    };
    assert_eq!(name, "a");
}
