//! The window icon, drawn in code: a black badge with the panel stripe and a red drone waveform.

use egui::IconData;

pub fn icon() -> IconData {
    const S: usize = 64;
    let mut rgba = vec![0u8; S * S * 4];
    let stripe = [
        [0xd8, 0x43, 0x2a],
        [0xec, 0x7b, 0x24],
        [0xef, 0xc2, 0x3b],
        [0xe7, 0xe0, 0xc9],
    ];
    for y in 0..S {
        for x in 0..S {
            let i = (y * S + x) * 4;
            // Rounded square
            let (dx, dy) = ((x as f32 - 31.5).abs() - 24.0, (y as f32 - 31.5).abs() - 24.0);
            let outside = dx.max(0.0).hypot(dy.max(0.0)) - 7.5;
            if outside > 0.5 {
                continue;
            }
            let mut c = [0x17, 0x17, 0x17];
            if (46..50).contains(&y) && (8..56).contains(&x) {
                c = stripe[((x - 8) / 12).min(3)];
            }
            // Two slowly beating sines
            let t = (x as f32 - 8.0) / 48.0;
            let cy = 28.0
                - 10.0 * (t * 6.0 * std::f32::consts::PI).sin() * (0.6 + 0.4 * (t * 1.5 * std::f32::consts::PI).cos());
            let d = (y as f32 - cy).abs();
            if (8..56).contains(&x) && d < 2.2 {
                let a = (2.2 - d).min(1.0);
                let mix = |b: u8, f: u8| (b as f32 + (f as f32 - b as f32) * a) as u8;
                c = [mix(0x17, 0xff), mix(0x17, 0x5b), mix(0x17, 0x36)];
            }
            rgba[i..i + 3].copy_from_slice(&c);
            rgba[i + 3] = ((0.5 - outside).clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    IconData {
        rgba,
        width: S as u32,
        height: S as u32,
    }
}
