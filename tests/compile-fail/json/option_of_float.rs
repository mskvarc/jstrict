fn main() {
    let share: Option<f64> = Some(0.5);
    let _ = jstrict::json!({"share": share, "id": 7});
}
