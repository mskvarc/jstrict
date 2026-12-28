//! How do I read a request without serde, and tell a 400 from a 422?
//!
//! You need this in a server that wants to say what is wrong with a body. `error.kind()` is `Parse` if the body isn't
//! JSON or if one of your options refuses it, which is a 400. `Shape` means that the content is wrong, which is a 422.
//!
//! Refuse duplicate keys in a body from outside. If two programs read the same body and one of them takes the first
//! `id` and the other one the last, somebody can get past a check.

use jstrict::{Error, ErrorKind, ParseOptions, ShapeError, ValueRef};

/// What is refused in a body.
const REQUEST: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64);

/// An order.
#[derive(Debug, PartialEq)]
struct Order {
    /// The order number.
    id: String,
    /// What was ordered.
    items: Vec<Item>,
    /// What the customer wrote, if anything.
    note: Option<String>,
}

/// A line of an order.
#[derive(Debug, PartialEq)]
struct Item {
    /// The name of the product.
    name: String,
    /// How many of them.
    quantity: u32,
}

/// With this impl, `read_required` and `read_optional` can return an [`Item`] or a list of them.
impl TryFrom<ValueRef<'_>> for Item {
    type Error = ShapeError;

    fn try_from(json: ValueRef<'_>) -> Result<Item, ShapeError> {
        let quantity = json.read_required("quantity")?;
        if quantity == 0 {
            // An error for a rule of your own has a location like any other.
            return Err(ShapeError::custom(json.get_required("quantity")?, "a quantity is at least 1"));
        }
        let name = json.read_required("name")?;
        Ok(Item { name, quantity })
    }
}

/// Reads an order, or returns the status of the answer and the message.
fn order(body: &str) -> Result<Order, (u16, String)> {
    let read = || -> Result<Order, Error> {
        let order = REQUEST.parse_document(body)?;
        Ok(Order {
            id: order.read_required("id")?,
            items: order.read_required("items")?,
            note: order.read_optional("note")?,
        })
    };
    read().map_err(|error| (if error.kind() == ErrorKind::Parse { 400 } else { 422 }, error.to_string()))
}

fn main() -> Result<(), (u16, String)> {
    let read = order(r#"{"id": "a7", "items": [{"name": "lamp", "quantity": 2}], "note": null}"#)?;
    assert_eq!((read.id.as_str(), read.items.len(), read.note), ("a7", 1, None));

    let status = |body| order(body).err().map(|(status, _)| status);
    assert_eq!(status(r#"{"id": "a7", "items": ["#), Some(400));
    assert_eq!(status(r#"{"id": "a7", "items": [], "id": "a8"}"#), Some(400));
    assert_eq!(status(r#"{"id": "a7", "items": [{"name": "lamp"}]}"#), Some(422));

    let message = order(r#"{"id": "a7", "items": [{"name": "lamp", "quantity": 0}]}"#).err();
    assert_eq!(message, Some((422, "a quantity is at least 1 at line 1, column 53".to_owned())));
    Ok(())
}
