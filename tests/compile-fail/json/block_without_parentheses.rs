fn main() {
    let _ = jstrict::json!({"a": 1, "b": { let two = 2; two }});
}
