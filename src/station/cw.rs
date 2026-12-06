//! CW beacon: keyed carrier at 7.030 MHz with a realistic envelope.

use std::f32::consts::TAU;

use num_complex::Complex32;

use crate::radio::Mode;

use super::{CW_FREQ_HZ, IQ_RATE, StationInfo, StationView, view_for};

const WPM: f32 = 18.0;
const MESSAGE: &str = "CQ CQ DE FB-101 K";

pub struct CwStation {
    info: StationInfo,
    envelope: Vec<f32>,
    pos: usize,
    phase: f32,
    level: f32,
}

impl CwStation {
    pub fn new() -> Self {
        Self {
            info: StationInfo {
                name: "Freebird CW 信标".into(),
                freq_hz: CW_FREQ_HZ,
                mode: Mode::Cw,
                program: MESSAGE.to_string(),
                local_audio: false,
            },
            envelope: morse_envelope(MESSAGE, WPM),
            pos: 0,
            phase: 0.0,
            level: 8.0,
        }
    }

    pub fn view(&self, vfo_hz: u64, bandwidth_hz: f32) -> StationView {
        view_for(&self.info, vfo_hz, bandwidth_hz)
    }

    pub fn render(&mut self, vfo_hz: u64, out: &mut [Complex32]) {
        let offset = self.info.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        let phase_step = TAU * offset / IQ_RATE;
        for value in out {
            let envelope = self.envelope[self.pos];
            self.pos = (self.pos + 1) % self.envelope.len();
            if audible {
                self.phase = (self.phase + phase_step) % TAU;
                let gain = self.level * envelope;
                *value += Complex32::new(gain * self.phase.cos(), gain * self.phase.sin());
            }
        }
    }
}

fn morse_envelope(message: &str, wpm: f32) -> Vec<f32> {
    let unit = (IQ_RATE * 1.2 / wpm) as usize;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0usize;
    for ch in message.chars() {
        if ch == ' ' {
            cursor += 7 * unit;
            continue;
        }
        let Some(code) = morse_code(ch) else {
            continue;
        };
        for (i, symbol) in code.chars().enumerate() {
            let length = if symbol == '-' { 3 * unit } else { unit };
            spans.push((cursor, cursor + length));
            cursor += length;
            if i + 1 < code.len() {
                cursor += unit;
            }
        }
        cursor += 3 * unit;
    }
    let total = cursor + 2 * unit;
    let mut envelope = vec![0.0f32; total];
    let attack = (IQ_RATE * 0.005) as usize;
    let release = (IQ_RATE * 0.005) as usize;
    for (start, end) in spans {
        let end = end.min(total);
        for (i, sample) in envelope[start..end].iter_mut().enumerate() {
            let idx = start + i;
            let rise = ((idx - start) as f32 / attack as f32).min(1.0);
            let fall = ((end - idx) as f32 / release as f32).min(1.0);
            *sample = rise.min(fall).max(0.0);
        }
    }
    envelope
}

fn morse_code(ch: char) -> Option<&'static str> {
    Some(match ch.to_ascii_uppercase() {
        'A' => ".-",
        'B' => "-...",
        'C' => "-.-.",
        'D' => "-..",
        'E' => ".",
        'F' => "..-.",
        'G' => "--.",
        'H' => "....",
        'I' => "..",
        'J' => ".---",
        'K' => "-.-",
        'L' => ".-..",
        'M' => "--",
        'N' => "-.",
        'O' => "---",
        'P' => ".--.",
        'Q' => "--.-",
        'R' => ".-.",
        'S' => "...",
        'T' => "-",
        'U' => "..-",
        'V' => "...-",
        'W' => ".--",
        'X' => "-..-",
        'Y' => "-.--",
        'Z' => "--..",
        '0' => "-----",
        '1' => ".----",
        '2' => "..---",
        '3' => "...--",
        '4' => "....-",
        '5' => ".....",
        '6' => "-....",
        '7' => "--...",
        '8' => "---..",
        '9' => "----.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_has_on_and_off_periods() {
        let env = morse_envelope("CQ", 18.0);
        let on = env.iter().filter(|&&v| v > 0.5).count();
        let off = env.iter().filter(|&&v| v == 0.0).count();
        assert!(on > 1000, "on={on}");
        assert!(off > 1000, "off={off}");
    }

    #[test]
    fn cw_station_renders() {
        let mut station = CwStation::new();
        let mut iq = vec![Complex32::ZERO; 96_000];
        station.render(CW_FREQ_HZ, &mut iq);
        let power = iq.iter().map(|z| z.norm_sqr()).sum::<f32>() / iq.len() as f32;
        assert!(power > 0.0001, "power={power}");
    }
}
