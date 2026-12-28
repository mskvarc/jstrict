//! Adds parts of other values, which are stored in the same form already.

use crate::{
    inline_text::InlineText,
    memory::NoMemory,
    number::NumberBuf,
    value::{Str, Value, ValueBuilder},
};

impl ValueBuilder<'_> {
    /// Adds a copy of a number or a string that is part of another value.
    #[inline]
    pub(crate) fn copy_of_text(&mut self, value: &Value) -> Result<(), NoMemory> {
        match value {
            Value::Number(number) => {
                let text = self.copied(number.text())?;
                self.append(Value::Number(NumberBuf::holding(text)), 0)
            }
            Value::String(string) => {
                let text = self.copied(string.text())?;
                self.append(Value::String(Str::of_text(text)), 0)
            }
            Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => Ok(()),
        }
    }

    /// Starts a member of the open object with a copy of the key of another one.
    #[inline]
    pub(crate) fn copy_of_key(&mut self, key: &Str) -> Result<(), NoMemory> {
        let key = self.copied(key.text())?;
        self.append(Str::of_text(key), 0)
    }

    /// Copies a text of another value.
    #[inline]
    fn copied(&mut self, text: &InlineText) -> Result<InlineText, NoMemory> {
        match text.copy_of_short() {
            Some(short) => Ok(short),
            None => self.long_text(text.as_str(), 0),
        }
    }
}
