fn main() {
    let list = [1.5, 2.5];
    let _: Vec<_> = list.iter().map(|item| jstrict::json!({"id": 7, "item": item})).collect();
}
