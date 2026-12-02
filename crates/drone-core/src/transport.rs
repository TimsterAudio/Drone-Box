//! The Transport: the one clock the sequencer and the looper keep time by. It counts beats while it
//! runs, at a tempo, or (in Free time) one beat a second. Four beats make a bar.
//!
//! It's driven from inside the engine, one sample at a time. Later, something outside can drive it
//! instead (a plug-in host's transport, MIDI clock) by setting the tempo and the position.

/// Beats in a bar.
pub const BEATS_PER_BAR: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Transport {
    rate: f64,
    pub bpm: f64,
    /// Free time: a beat is a second, whatever the tempo.
    pub free: bool,
    pub playing: bool,
    /// Beats since it started.
    pub beat: f64,
    /// The last tick crossed into a new bar (or started on one).
    bar: bool,
}

impl Transport {
    pub fn new(rate: f64) -> Transport {
        Transport {
            rate,
            bpm: 90.0,
            free: false,
            playing: false,
            beat: 0.0,
            bar: false,
        }
    }

    /// Beats per second.
    pub fn bps(&self) -> f64 {
        if self.free {
            1.0
        } else {
            self.bpm.clamp(20.0, 300.0) / 60.0
        }
    }

    /// Beats per sample.
    #[inline]
    pub fn step(&self) -> f64 {
        self.bps() / self.rate
    }

    /// Samples in a bar.
    pub fn bar_samples(&self) -> f64 {
        BEATS_PER_BAR * self.rate / self.bps()
    }

    pub fn start(&mut self) {
        self.playing = true;
        self.beat = 0.0;
        self.bar = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    /// One sample on.
    #[inline]
    pub fn tick(&mut self) {
        if self.playing {
            let before = (self.beat / BEATS_PER_BAR + 1e-9).floor();
            self.beat += self.step();
            self.bar = (self.beat / BEATS_PER_BAR + 1e-9).floor() > before;
        } else {
            self.bar = false;
        }
    }

    /// Whether the last tick crossed into a new bar (or the transport just started on one).
    pub fn on_bar(&self) -> bool {
        self.playing && self.bar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_beats_at_the_tempo() {
        let mut t = Transport::new(48000.0);
        t.bpm = 120.0;
        t.start();
        for _ in 0..48000 {
            t.tick();
        }
        assert!((t.beat - 2.0).abs() < 1e-6, "{}", t.beat);
        assert!((t.bar_samples() - 96000.0).abs() < 1e-6);
        t.free = true;
        assert!((t.bar_samples() - 192000.0).abs() < 1e-6);
    }

    #[test]
    fn finds_bar_lines() {
        let mut t = Transport::new(1000.0);
        t.bpm = 240.0; // 4 beats a second: a bar a second, 1000 samples
        t.start();
        assert!(t.on_bar());
        let mut bars = 0;
        for _ in 0..3000 {
            t.tick();
            if t.on_bar() {
                bars += 1;
            }
        }
        assert_eq!(bars, 3);
    }
}
