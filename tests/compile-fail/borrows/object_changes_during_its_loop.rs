use jstrict::{Object, json};

fn double(object: &mut Object) {
    for (key, value) in object.iter() {
        object.push(format!("{key} again"), value.clone());
    }
}

fn main() {
    let mut value = json!({"a": 1});
    double(value.as_object_mut().unwrap());
}
