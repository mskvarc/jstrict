fn main() {
    let name = (String::from("b"),);
    let _ = jstrict::json!({&name: });
}
