//! Reads numbers without losing a digit, and shows which conversions round.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Error, Number, NumberBuf, Value};

fn main() -> Result<(), Error> {
    let mut account = Value::parse(r#"{"id": 1152921504606846976, "balance": 1234567890.123456789012345678901234567890, "limit": 1e3, "status": "open"}"#)?;

    // Integer types look at the value and not at the spelling, so `1e3` is 1000.
    let id: u64 = account.read_required("id")?;
    let limit: u32 = account.read_required("limit")?;
    println!("id {id}, limit {limit}");

    // `to_f64` only returns a float that represents the same number. `read_required::<f64>` would round to the nearest.
    let balance: &Number = account.read_required("balance")?;
    println!("balance {balance}");
    println!("as an f64: {:?}, rounded: {:?}", balance.to_f64(), balance.to_f64_rounded());

    // To use a decimal type from another crate, parse `balance.as_str()` with it. This is how you get back.
    let fee: NumberBuf = "0.10".parse()?;
    *account.get_required_mut("limit")? = fee.into();

    *account.get_required_mut("status")? = "closed".into();
    println!("{account}");
    Ok(())
}
