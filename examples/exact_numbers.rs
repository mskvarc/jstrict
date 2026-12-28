//! How do I read amounts without losing a digit?
//!
//! You need this for money and for measurements with many digits. A `Number` keeps the text of the number, and you give
//! that text to a decimal type of another crate. This example counts in cents, so that it needs no such crate.
//!
//! `read_required::<f64>` returns the nearest float and doesn't say that it rounded. `to_f64` returns `None` if a digit
//! would be lost. A long identifier doesn't fit a float either, so read it as an integer or a string.

use jstrict::{Error, Number, NumberBuf, Value};

/// The amount in cents, or `None` if it has more than two decimal places or isn't written as a plain decimal.
fn cents(amount: &Number) -> Option<i64> {
    let (whole, decimals) = amount.as_str().split_once('.').unwrap_or((amount.as_str(), ""));
    (decimals.len() <= 2).then(|| format!("{whole}{decimals:0<2}").parse().ok())?
}

fn main() -> Result<(), Error> {
    let mut account = Value::parse(r#"{"id": 1152921504606846977, "balance": 90071992547409.93, "limit": 1e3}"#)?;

    let balance: &Number = account.read_required("balance")?;
    assert_eq!(cents(balance), Some(9_007_199_254_740_993));
    // As a float it would be a cent more.
    assert_eq!((balance.to_f64(), balance.to_f64_rounded()), (None, Some(90_071_992_547_409.94)));

    // This identifier has no float either. The nearest one is the identifier of another account.
    let id: &Number = account.read_required("id")?;
    assert_eq!((id.to_u64(), id.to_f64()), (Some(1_152_921_504_606_846_977), None));
    assert_eq!(id.to_f64_rounded(), Some(1_152_921_504_606_846_976.0));

    // Integer types look at the value of a number, so `1e3` is 1000.
    assert_eq!(account.read_required::<u32>("limit")?, 1000);

    // `parse` turns the text of a decimal back into a number.
    *account.get_required_mut("balance")? = "0.10".parse::<NumberBuf>()?.into();
    assert_eq!(account.to_string(), r#"{"id":1152921504606846977,"balance":0.10,"limit":1e3}"#);
    Ok(())
}
