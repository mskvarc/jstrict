//! What the message of an error shows to a stranger.

use jstrict::{Document, Error, ParseOptions, ShapeError, Value, canonical};

/// Stands for everything that a message could take from a text: a key, a number and a word.
const SECRETS: [&str; 3] = ["hunter2", "4711", "Tru"];

/// Asserts that neither form of the message shows a secret, that the location is there, and that `{:#}` leaves it out.
fn shows_nothing(message: &impl ToString, short: &str, is_located: bool, what: &str) {
    let message = message.to_string();
    for text in [message.as_str(), short] {
        assert!(!SECRETS.iter().any(|secret| text.contains(secret)), "{what}: {text}");
    }
    assert_eq!(message.contains(" at line 1, column "), is_located, "{what}: {message}");
    assert!(!short.contains("line"), "{what}: {short}");
}

#[test]
fn a_redacted_message_shows_nothing_of_a_text_and_keeps_the_location() {
    let strict = ParseOptions::new().reject_duplicate_keys().max_depth(2).max_values(4);
    for text in [
        "",
        "{\"hunter2\":",
        "{\"hunter2\":4711 4711}",
        "[Tru]",
        "[\"hunter2\\4711\"]",
        "[\"\\uhunter2\"]",
        "[\"\\ud83d hunter2\"]",
        "[\"hunter2\n\"]",
        "[4711.]",
        "[04711]",
        "{\"hunter2\":1,\"hunter2\":2}",
        "[[[4711]]]",
        "[4711,4711,4711,4711]",
    ] {
        let error = strict.parse_document(text).unwrap_err();
        shows_nothing(&error.redacted(), &format!("{:#}", error.redacted()), true, text);
        let debug = format!("{:?}", error.redacted());
        assert!(!SECRETS.iter().any(|secret| debug.contains(secret)), "{debug}");
        assert_eq!(Error::from(error.clone()).redacted().to_string(), error.redacted().to_string());
    }
    let error = Document::parse(b"[\"\xff\"]").unwrap_err();
    assert!(!error.redacted().to_string().contains("FF"));
}

#[test]
fn a_redacted_message_about_a_shape_keeps_the_words_of_the_program() {
    let document = Document::parse(r#"{"hunter2":4711,"hunter2":"x"}"#).unwrap();
    let value = document.root();
    let number = value.as_object().unwrap().iter().next().unwrap().1;
    for error in [
        value.get_required("hunter2").unwrap_err(),
        u8::try_from(number).unwrap_err(),
        ShapeError::custom(number, "4711 is no month"),
    ] {
        shows_nothing(&error.redacted(), &format!("{:#}", error.redacted()), true, &error.to_string());
        assert_eq!(Error::from(error.clone()).redacted().to_string(), error.redacted().to_string());
    }
    let missing = value.get_required("port").unwrap_err();
    assert!(missing.redacted().to_string().contains("port"));
    let number = canonical::to_string(&Value::parse("4711e999").unwrap()).unwrap_err();
    shows_nothing(&number.redacted(), &format!("{:#}", number.redacted()), false, "a number");
    let key = canonical::to_string(&document).unwrap_err();
    shows_nothing(&key.redacted(), &format!("{:#}", key.redacted()), true, "a key");
}

#[cfg(feature = "serde")]
#[test]
fn a_redacted_message_about_a_type_keeps_its_names_and_not_its_own_words() {
    use serde::{Deserialize, de::Error as _};

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[expect(dead_code, reason = "only read")]
    struct Server {
        port: u8,
        #[serde(default)]
        scheme: Option<Scheme>,
    }

    #[derive(Debug, Deserialize)]
    enum Scheme {
        Http,
    }

    let redacted = |text: &str| jstrict::from_str::<Server>(text).unwrap_err().redacted().to_string();
    assert!(redacted("{}").contains("`port`"));
    assert!(redacted(r#"{"hunter2":1}"#).contains("`port`"));
    assert!(redacted(r#"{"port":1,"scheme":"hunter2"}"#).contains("`Http`"));
    for text in [
        "{}",
        r#"{"hunter2":1}"#,
        r#"{"port":"hunter2"}"#,
        r#"{"port":4711}"#,
        r#"{"port":47.11}"#,
        r#"{"port":1,"port":2}"#,
        r#"{"port":1,"scheme":"hunter2"}"#,
        r#"{"port":1,"scheme":{"hunter2":4711}}"#,
    ] {
        shows_nothing(&redacted(text), "", true, text);
    }
    let custom = Error::custom("hunter2 is no month");
    assert!(!custom.redacted().to_string().contains("hunter2"));
}
