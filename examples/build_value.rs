//! Builds a JSON response from your own structs, without serde.
#![expect(clippy::print_stdout, reason = "the example prints its result")]

use jstrict::{Array, NonFinite, Value, json};

/// A sensor and its readings.
struct Sensor {
    /// Where it is.
    name: String,
    /// The unit of its readings, if they have one.
    unit: Option<String>,
    /// Pairs of a time and what was measured.
    readings: Vec<(u64, f64)>,
}

/// The readings as an array of pairs. A NaN or infinite reading is an error, because JSON has neither.
fn readings(sensor: &Sensor) -> Result<Array, NonFinite> {
    let pairs = sensor.readings.iter();
    pairs.map(|&(time, reading)| Ok(json!([time, Value::try_from(reading)?]))).collect()
}

/// The response with all sensors.
fn response(sensors: &[Sensor]) -> Result<Value, NonFinite> {
    let mut items = Array::with_capacity(sensors.len());
    for sensor in sensors {
        // A plain variable is moved into the literal. Anything behind a `&` is copied.
        items.push(json!({
            "name": &sensor.name,
            "unit": &sensor.unit,
            "readings": readings(sensor)?,
        }));
    }
    Ok(json!({"count": sensors.len(), "scale": 1.50, "sensors": items, "next": null}))
}

fn main() -> Result<(), NonFinite> {
    let sensors = [
        Sensor {
            name: "roof".to_owned(),
            unit: Some("K".to_owned()),
            readings: vec![(1, 281.5), (2, 282.0)],
        },
        Sensor {
            name: "door".to_owned(),
            unit: None,
            readings: Vec::new(),
        },
    ];
    let response = response(&sensors)?;
    println!("{response}");
    println!("{response:#}");
    Ok(())
}
