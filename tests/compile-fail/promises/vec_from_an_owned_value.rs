use jstrict::Value;

fn main() {
    let _: Result<Vec<Value>, _> = Value::Null.try_into();
}
