//! Receiver squelch (DESIGN §4.8): gates the audio when the channel level
//! drops below a user threshold, with 3 dB of hysteresis so noise alone does
//! not chatter the gate open and closed.

use crate::radio::SQUELCH_HYSTERESIS_DB;

const SMOOTHING: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct Squelch {
    open: bool,
    gain: f32,
}

impl Default for Squelch {
    fn default() -> Self {
        Self {
            open: true,
            gain: 1.0,
        }
    }
}

impl Squelch {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// Decide the gate state for this block from the S-meter level (dBm).
    pub fn update(&mut self, level_dbm: f32, threshold_dbm: f32, enabled: bool) -> bool {
        if !enabled {
            self.open = true;
            self.gain = 1.0;
            return true;
        }
        if level_dbm >= threshold_dbm {
            self.open = true;
        } else if self.open && level_dbm > threshold_dbm - SQUELCH_HYSTERESIS_DB {
            // Inside the hysteresis band while open: hold the gate open.
        } else if level_dbm <= threshold_dbm - SQUELCH_HYSTERESIS_DB {
            self.open = false;
        }
        self.open
    }

    /// Apply the gate to one audio block with a short fade in/out.
    pub fn apply(&mut self, audio: &mut [f32]) {
        let target = if self.open { 1.0 } else { 0.0 };
        if self.gain != target {
            self.gain += (target - self.gain) * SMOOTHING;
            if (target - self.gain).abs() < 1e-3 {
                self.gain = target;
            }
        }
        if self.gain != 1.0 {
            for sample in audio.iter_mut() {
                *sample *= self.gain;
            }
        }
    }

    /// Update from the level and gate the block in one call.
    pub fn process(
        &mut self,
        level_dbm: f32,
        threshold_dbm: f32,
        enabled: bool,
        audio: &mut [f32],
    ) -> bool {
        let open = self.update(level_dbm, threshold_dbm, enabled);
        self.apply(audio);
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> Vec<f32> {
        vec![0.5; 16]
    }

    #[test]
    fn disabled_squelch_passes_audio() {
        let mut squelch = Squelch::new();
        let mut audio = block();
        let open = squelch.process(-130.0, -90.0, false, &mut audio);
        assert!(open);
        assert!(audio.iter().all(|&s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn weak_signal_is_muted_after_ramp() {
        let mut squelch = Squelch::new();
        let mut audio = block();
        for _ in 0..25 {
            audio = block();
            let open = squelch.process(-110.0, -90.0, true, &mut audio);
            assert!(!open);
        }
        assert_eq!(squelch.gain(), 0.0);
        assert!(audio.iter().all(|&s| s == 0.0), "audio leaked: {audio:?}");
    }

    #[test]
    fn strong_signal_opens_gate() {
        let mut squelch = Squelch::new();
        let mut audio = block();
        for _ in 0..25 {
            audio = block();
            squelch.process(-115.0, -90.0, true, &mut audio);
        }
        assert_eq!(squelch.gain(), 0.0);
        for _ in 0..25 {
            audio = block();
            assert!(squelch.process(-80.0, -90.0, true, &mut audio));
        }
        assert_eq!(squelch.gain(), 1.0);
        assert!(audio.iter().all(|&s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn hysteresis_holds_state_inside_band() {
        let mut squelch = Squelch::new();
        // Open well above the threshold.
        assert!(squelch.update(-80.0, -90.0, true));
        // 1.5 dB below threshold is inside the 3 dB band: still open.
        assert!(squelch.update(-91.5, -90.0, true));
        assert!(squelch.update(-92.9, -90.0, true));
        // More than 3 dB below: closes.
        assert!(!squelch.update(-94.0, -90.0, true));
        // And stays closed until the threshold is reached again.
        assert!(!squelch.update(-91.5, -90.0, true));
        assert!(squelch.update(-90.0, -90.0, true));
    }
}
