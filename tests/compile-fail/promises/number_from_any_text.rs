use jstrict::{Number, NumberBuf};

fn main() {
    let _: &Number = "1.x".into();
    let _: NumberBuf = "1.x".into();
}
