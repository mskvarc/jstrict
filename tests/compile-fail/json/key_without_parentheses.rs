fn main() {
    let prefix = "x-";
    let _ = jstrict::json!({"a": 1, prefix.to_owned() + "b": 2});
}
