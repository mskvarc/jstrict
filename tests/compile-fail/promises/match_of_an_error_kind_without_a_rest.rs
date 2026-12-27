use jstrict::ParseErrorKind;

fn is_about_the_text(kind: ParseErrorKind) -> bool {
    match kind {
        ParseErrorKind::UnexpectedEnd
        | ParseErrorKind::UnexpectedCharacter
        | ParseErrorKind::InvalidUtf8
        | ParseErrorKind::InvalidEscape
        | ParseErrorKind::LoneSurrogate => true,
        ParseErrorKind::DepthLimit | ParseErrorKind::ValueLimit | ParseErrorKind::DuplicateKey | ParseErrorKind::InputTooLarge => false,
    }
}

fn main() {
    let _ = is_about_the_text(ParseErrorKind::DepthLimit);
}
