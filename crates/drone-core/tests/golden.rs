//! The native engine against the browser version: every factory patch is rendered as
//! `browser/tests/golden.js` rendered it in the browser, and must match its loudness and spectrum.

use drone_core::expr::{key_index, ExprVals};
use drone_core::golden::{analyse, render, render_scenario, Note, BANDS};
use drone_core::patch::factory;
use drone_core::Patch;
use serde_json::Value;

/// Loudness may differ by this much (dB), plus however much the browser's own runs differed.
const RMS_TOL: f64 = 1.0;
/// Each third-octave band within 40 dB of the loudest may differ by this much (dB), plus however much the
/// browser's own runs differed in that band.
const BAND_TOL: f64 = 3.0;

/// Compare a render with a golden entry; returns (pass, report line).
fn compare(name: &str, g: &Value, rms: f64, bands: &[f64; BANDS]) -> (bool, String) {
    let num = |v: &Value| v.as_f64().unwrap();
    let want_rms = num(&g["rms_db"]);
    let rms_spread = g["rms_spread"].as_f64().unwrap_or(0.0);
    let want: Vec<f64> = g["bands_db"].as_array().unwrap().iter().map(num).collect();
    let spread: Vec<f64> = match g["bands_spread"].as_array() {
        Some(a) => a.iter().map(num).collect(),
        None => vec![0.0; BANDS],
    };
    let top = want.iter().cloned().fold(f64::MIN, f64::max);
    let mut worst = (0.0f64, 0usize, true);
    for b in 0..BANDS {
        if want[b] > top - 40.0 {
            let d = bands[b] - want[b];
            let ok = d.abs() <= BAND_TOL + spread[b];
            if !ok && worst.2 || d.abs() > worst.0.abs() && ok == worst.2 {
                worst = (d, b, ok);
            }
        }
    }
    let ok = (rms - want_rms).abs() <= RMS_TOL + rms_spread && worst.2;
    let line = format!(
        "{} {:<32} loudness {:+.2} dB (native {:.2}, browser {:.2} ±{:.2}); worst band {:+.2} dB at {:.0} Hz\n",
        if ok { "ok  " } else { "FAIL" },
        name,
        rms - want_rms,
        rms,
        want_rms,
        rms_spread / 2.0,
        worst.0,
        40.0 * 2f64.powf(worst.1 as f64 / 3.0)
    );
    (ok, line)
}

#[test]
fn factory_patches_sound_like_the_browser_version() {
    let golden: Value = serde_json::from_str(include_str!("golden.json")).unwrap();
    let rate = golden["rate"].as_f64().unwrap();
    let seconds = golden["seconds"].as_f64().unwrap();
    let from = golden["from"].as_f64().unwrap();
    let mut report = String::new();
    let mut failed = false;
    for p in factory() {
        let g = &golden["patches"][&p.name];
        let (rms, bands) = analyse(&render(&p, rate, seconds), rate, from);
        let (ok, line) = compare(&p.name, g, rms, &bands);
        failed |= !ok;
        report += &line;
    }
    println!("{report}");
    assert!(
        !failed,
        "the native engine doesn't match the browser version:\n{report}"
    );
}

#[test]
fn keys_and_plates_sound_like_the_browser_version() {
    let golden: Value = serde_json::from_str(include_str!("golden.json")).unwrap();
    let rate = golden["rate"].as_f64().unwrap();
    let seconds = golden["seconds"].as_f64().unwrap();
    let from = golden["from"].as_f64().unwrap();
    let mut report = String::new();
    let mut failed = false;
    for sc in golden["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap();
        let patch = Patch::from_value(&sc["patch"]);
        let notes: Vec<Note> = sc["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| Note {
                hz: n["hz"].as_f64().unwrap(),
                p: n["p"].as_f64().unwrap(),
                at: n["at"].as_f64().unwrap(),
            })
            .collect();
        let mut expr = ExprVals::default();
        for (k, v) in sc["expr"].as_object().unwrap() {
            let i = key_index(k).unwrap_or_else(|| panic!("unknown plate key {k}"));
            expr.v[i] = v.as_f64().unwrap() as f32;
            expr.tc[i] = 0.05;
        }
        let out = render_scenario(&patch, sc["play"].as_bool().unwrap(), &notes, &expr, rate, seconds);
        let (rms, bands) = analyse(&out, rate, from);
        let (ok, line) = compare(name, sc, rms, &bands);
        failed |= !ok;
        report += &line;
    }
    println!("{report}");
    assert!(!failed, "Keys or plates don't match the browser version:\n{report}");
}
