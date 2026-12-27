use jstrict::{Document, ParseError, ValueRef};

fn root(text: &str) -> Result<ValueRef<'_>, ParseError> {
    let document = Document::parse(text)?;
    Ok(document.root())
}

fn main() {
    let _ = root("[1]");
}
