//! The native engine against the browser version: every factory patch is rendered as
//! `browser/tests/golden.js` rendered it in the browser, and must match its loudness and spectrum.

use drone_core::golden::{analyse, render, BANDS};
use drone_core::patch::factory;
use serde_json::Value;

/// Loudness may differ by this much (dB).
const RMS_TOL: f64 = 1.0;
/// Each third-octave band within 40 dB of the loudest may differ by this much (dB).
const BAND_TOL: f64 = 3.0;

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
        let want_rms = g["rms_db"].as_f64().unwrap();
        let want: Vec<f64> = g["bands_db"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let (rms, bands) = analyse(&render(&p, rate, seconds), rate, from);
        let top = want.iter().cloned().fold(f64::MIN, f64::max);
        let mut worst = (0.0f64, 0usize);
        for b in 0..BANDS {
            if want[b] > top - 40.0 {
                let d = bands[b] - want[b];
                if d.abs() > worst.0.abs() {
                    worst = (d, b);
                }
            }
        }
        let ok = (rms - want_rms).abs() <= RMS_TOL && worst.0.abs() <= BAND_TOL;
        failed |= !ok;
        report += &format!(
            "{} {:<18} loudness {:+.2} dB (native {:.2}, browser {:.2}); worst band {:+.2} dB at {:.0} Hz\n",
            if ok { "ok  " } else { "FAIL" },
            p.name,
            rms - want_rms,
            rms,
            want_rms,
            worst.0,
            40.0 * 2f64.powf(worst.1 as f64 / 3.0)
        );
    }
    println!("{report}");
    assert!(
        !failed,
        "the native engine doesn't match the browser version:\n{report}"
    );
}
