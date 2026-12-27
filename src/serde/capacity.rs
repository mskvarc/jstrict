//! How much space to reserve for the parts of a container that are still to come.

/// The most parts that a container reserves space for in advance. A type says how many will come, and it can be wrong.
const MOST_CAPACITY: usize = 1024;

/// Returns how many parts to reserve space for when serde says that there will be `len`.
pub(super) fn capacity(len: Option<usize>) -> usize {
    len.unwrap_or(0).min(MOST_CAPACITY)
}

#[cfg(test)]
mod tests {
    use crate::serde::to_value;
    use serde_core::{
        Serialize,
        Serializer,
        ser::{SerializeMap, SerializeSeq},
    };

    /// A type that says it has more parts than any memory holds.
    enum Boast {
        /// One item.
        Item,
        /// One member.
        Member,
    }

    impl Serialize for Boast {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            match self {
                Boast::Item => {
                    let mut items = serializer.serialize_seq(Some(usize::MAX))?;
                    items.serialize_element(&1)?;
                    items.end()
                }
                Boast::Member => {
                    let mut members = serializer.serialize_map(Some(usize::MAX))?;
                    members.serialize_entry("a", &1)?;
                    members.end()
                }
            }
        }
    }

    #[test]
    fn a_type_does_not_get_all_the_room_that_it_asks_for() {
        for (boast, text) in [(Boast::Item, "[1]"), (Boast::Member, r#"{"a":1}"#)] {
            assert_eq!(to_value(&boast).map(|value| value.to_string()).as_deref(), Ok(text));
        }
    }
}
