//! Reads the body of a request without serde. Each field is read with `?`, and one of them is optional.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{ArrayRef, Error, ErrorKind, ParseOptions, ShapeError, ValueRef};

/// What we refuse in a body from outside. Two programs can read a duplicate key in two ways, so it's better not to accept
/// one.
const REQUEST: ParseOptions = ParseOptions::new().reject_duplicate_keys().max_depth(64);

/// An order, the way the rest of the code works with it.
struct Order {
    /// The order number.
    id: String,
    /// What was ordered.
    items: Vec<Item>,
    /// What the customer wrote, if anything.
    note: Option<String>,
}

/// A line of an order.
struct Item {
    /// The name of the product.
    name: String,
    /// How many of them.
    quantity: u32,
}

/// Reads an order.
fn order(body: &[u8]) -> Result<Order, Error> {
    let order = REQUEST.parse_document(body)?;
    Ok(Order {
        id: order.read_required("id")?,
        items: order.read_required::<ArrayRef>("items")?.iter().map(Item::try_from).collect::<Result<_, _>>()?,
        note: order.read_optional("note")?,
    })
}

/// Reads a line of an order. With this impl, `read_required` and `read_optional` can also return an [`Item`].
impl TryFrom<ValueRef<'_>> for Item {
    type Error = ShapeError;

    fn try_from(json: ValueRef<'_>) -> Result<Item, ShapeError> {
        let quantity = json.read_required("quantity")?;
        if quantity == 0 {
            // An error for a rule of our own has a location like any other.
            return Err(ShapeError::custom(json.get_required("quantity")?, "a quantity is at least 1"));
        }
        Ok(Item {
            name: json.read_required("name")?,
            quantity,
        })
    }
}

fn main() {
    let bodies = [
        r#"{"id": "a7", "items": [{"name": "lamp", "quantity": 2}], "note": null}"#,
        r#"{"id": "a7", "items": [{"name": "lamp", "quantity": -2}]}"#,
        r#"{"id": "a7", "items": [{"name": "lamp", "quantity": 0}]}"#,
        r#"{"id": "a7", "items": [{"name": "lamp"}]}"#,
        r#"{"id": "a7", "items": [], "id": "a8"}"#,
        r#"{"id": "a7", "items": ["#,
    ];
    for body in bodies {
        match order(body.as_bytes()) {
            Ok(Order { id, items, note }) => {
                println!("200 order {id}, note {note:?}");
                for Item { name, quantity } in items {
                    println!("    {quantity} of {name}");
                }
            }
            Err(error) if error.kind() == ErrorKind::Parse => println!("400 {error}"),
            Err(error) => println!("422 {error}"),
        }
    }
}
