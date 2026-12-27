fn main() {
    let name = "roof".to_owned();
    let _ = jstrict::json!({"name": name});
    drop(name);
}
