fn main() {
    let name = (String::from("b"),);
    let _ = jstrict::json!({"a": 1, &name.0: 2});
}
