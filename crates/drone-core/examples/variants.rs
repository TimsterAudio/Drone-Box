//! Render the Init patch with changes from a JSON file and print each one's loudness from 10 to 16 s,
//! for comparing parts of the engine with the browser version. Usage: variants <file.json>

use drone_core::golden::{analyse, render};
use drone_core::patch::{factory, Patch};
use serde_json::Value;

fn merge_in(a: &mut Value, o: &Value) {
    match o {
        Value::Object(m) => {
            for (k, v) in m {
                merge_in(&mut a[k], v);
            }
        }
        Value::Array(xs) => {
            for (i, x) in xs.iter().enumerate() {
                merge_in(&mut a[i], x);
            }
        }
        v => *a = v.clone(),
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("variants <file.json>");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let base = factory().pop().unwrap().to_value();
    for (name, over) in v.as_object().unwrap() {
        let mut p = base.clone();
        merge_in(&mut p, over);
        let p = Patch::from_value(&p);
        let (rms, _) = analyse(&render(&p, 48000.0, 16.0), 48000.0, 10.0);
        println!("{name} {rms:.2}");
    }
}
