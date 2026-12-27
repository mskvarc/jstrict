//! Changes a JSON text and writes it again. Whatever you don't touch keeps its position and its digits.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Error, Object, Value};

/// The default settings.
const DEFAULTS: &str = r#"{
  "name": "shop",
  "server": {"host": "localhost", "port": 8080},
  "rate": 0.250,
  "debug": true
}"#;

/// Sets every member of `changes` in `base`. Existing keys keep their position, and new ones go to the end.
fn merge(base: &mut Object, changes: Object) {
    for (key, value) in changes {
        base.insert(key, value);
    }
}

fn main() -> Result<(), Error> {
    let mut settings = Value::parse(DEFAULTS)?;

    // Every key on the way has to exist. If one is missing, the error names it.
    *settings.get_required_mut("server")?.get_required_mut("port")? = 9090.into();

    let settings: &mut Object = (&mut settings).try_into()?;
    settings.remove_required("debug")?;
    settings.rename_key("rate", "taxRate");
    merge(settings, Value::parse(r#"{"name": "bookshop", "tags": ["new"]}"#)?.try_into()?);

    println!("{settings:#}");
    Ok(())
}
