//! M7 CW station: self-contained Morse beacon with hand-key jitter, carrier
//! chirp on key-down, slow QSB fading and a built-in audio decoder.
//!
//! Dependencies are limited to `std` and `num_complex::Complex32`; all
//! pseudo-randomness comes from a deterministic xorshift seeded by the caller.

use std::f32::consts::{PI, TAU};

use num_complex::Complex32;

/// IQ sample rate of the synthetic baseband, in Hz.
pub const IQ_RATE: f32 = 96_000.0;

/// Attack / release ramp length of the keying envelope, seconds.
const RAMP_SEC: f32 = 0.005;

/// Fictitious call signs / messages, original to this project.
const MESSAGES: [&str; 4] = [
    "CQ CQ DE FB-101 K",
    "FB-204 DE FB-101 RST 599 K",
    "QTH NORTHBAY WX TEMP 18C WIND NW 5 K",
    "R R TU 73 DE FB-101 SK",
];

/// Morse table: characters the decoder can recognize.
const MORSE_TABLE: &[(char, &str)] = &[
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('-', "-....-"),
    ('/', "-..-."),
    ('=', "-...-"),
    (':', "---..."),
];

fn morse_encode(ch: char) -> Option<&'static str> {
    MORSE_TABLE
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(&ch))
        .map(|(_, code)| *code)
}

fn morse_decode(code: &str) -> Option<char> {
    MORSE_TABLE
        .iter()
        .find(|(_, c)| *c == code)
        .map(|(ch, _)| *ch)
}

/// Deterministic 32-bit xorshift PRNG (no external `rand` dependency).
struct XorShift(u32);

impl XorShift {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        let t = self.next() as f32 / u32::MAX as f32;
        lo + (hi - lo) * t
    }
}

/// Seed-derived station parameters.
struct CwParams {
    wpm: f32,
    chirp_delta: f32,
    chirp_tau: f32,
    qsb_freq: f32,
    qsb_depth: f32,
    jitter: f32,
    gap_sec: f32,
    message_idx: usize,
}

fn derive_params(seed: u32) -> CwParams {
    CwParams {
        // 14..=22 WPM
        wpm: 14.0 + (seed % 9) as f32,
        // chirp drop 20..=80 Hz
        chirp_delta: 20.0 + (seed % 61) as f32,
        // chirp time constant 10..=20 ms
        chirp_tau: 0.010 + (seed % 11) as f32 / 1000.0,
        // slow QSB 0.05..=0.20 Hz
        qsb_freq: 0.05 + (seed % 16) as f32 / 15.0 * 0.15,
        // QSB depth 30..=50 %
        qsb_depth: 0.30 + (seed % 21) as f32 / 20.0 * 0.20,
        // hand-key jitter +/-5..=12 %
        jitter: 0.05 + (seed % 8) as f32 / 7.0 * 0.07,
        // gap between repeated messages 2.0..=3.0 s
        gap_sec: 2.0 + (seed % 11) as f32 / 10.0,
        message_idx: (seed % MESSAGES.len() as u32) as usize,
    }
}

/// Build the 96 kHz keying envelope for one message plus trailing silence.
///
/// The envelope is normalized to 0..1; attack/release are raised-cosine ramps.
fn build_envelope(message: &str, wpm: f32, jitter: f32, gap_sec: f32, seed: u32) -> Vec<f32> {
    let unit = IQ_RATE * 1.2 / wpm;
    let mut rng = XorShift(seed.wrapping_add(0x51F1_5EED));
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0usize;

    for ch in message.chars() {
        if ch == ' ' {
            let g = 7.0 * unit * (1.0 + rng.range(-jitter, jitter));
            cursor += g.round() as usize;
            continue;
        }
        let Some(code) = morse_encode(ch) else {
            continue;
        };
        let symbols: Vec<char> = code.chars().collect();
        for (i, sym) in symbols.iter().enumerate() {
            let base = if *sym == '-' { 3.0 * unit } else { unit };
            let len = base * (1.0 + rng.range(-jitter, jitter));
            let end = cursor + len.round() as usize;
            spans.push((cursor, end));
            cursor = end;
            if i + 1 < symbols.len() {
                let g = unit * (1.0 + rng.range(-jitter, jitter));
                cursor += g.round() as usize;
            }
        }
        let g = 3.0 * unit * (1.0 + rng.range(-jitter, jitter));
        cursor += g.round() as usize;
    }

    let total = cursor + (gap_sec * IQ_RATE).round() as usize;
    let ramp = (RAMP_SEC * IQ_RATE) as usize;
    let mut envelope = vec![0.0f32; total];

    for (start, end) in spans {
        let end = end.min(total);
        for (i, sample) in envelope[start..end].iter_mut().enumerate() {
            let idx = start + i;
            let rise = ((idx - start) as f32 / ramp as f32).min(1.0);
            let fall = ((end - idx) as f32 / ramp as f32).min(1.0);
            let t = rise.min(fall);
            *sample = 0.5 - 0.5 * (PI * t).cos();
        }
    }
    envelope
}

fn extract_call(message: &str) -> String {
    message
        .split_whitespace()
        .find(|token| token.starts_with("FB-"))
        .unwrap_or("FB-000")
        .to_string()
}

/// A CW (Morse) beacon station.
pub struct CwStation {
    freq_hz: u64,
    message: String,
    call_sign: String,
    wpm: f32,
    chirp_delta: f32,
    chirp_tau: f32,
    qsb_freq: f32,
    qsb_depth: f32,
    envelope: Vec<f32>,
    phase: f32,
    pos: usize,
    chirp_freq: f32,
    qsb_phase: f32,
    prev_on: bool,
}

impl CwStation {
    /// Create a station at `freq_hz`; `seed` fixes message, speed, jitter,
    /// chirp, QSB and gaps deterministically.
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let params = derive_params(seed);
        let message = MESSAGES[params.message_idx];
        let call_sign = extract_call(message);
        let envelope = build_envelope(message, params.wpm, params.jitter, params.gap_sec, seed);
        Self {
            freq_hz,
            message: message.to_string(),
            call_sign,
            wpm: params.wpm,
            chirp_delta: params.chirp_delta,
            chirp_tau: params.chirp_tau,
            qsb_freq: params.qsb_freq,
            qsb_depth: params.qsb_depth,
            envelope,
            phase: 0.0,
            pos: 0,
            chirp_freq: 0.0,
            qsb_phase: 0.37,
            prev_on: false,
        }
    }

    /// Current transmitted message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Keying speed in words per minute.
    pub fn wpm(&self) -> f32 {
        self.wpm
    }

    /// 96 kHz keying envelope (0..1), for tests and decoding.
    pub fn envelope(&self) -> &[f32] {
        &self.envelope
    }

    /// World UTC minute hook; this signal ignores wall-clock time.
    pub fn set_minute(&mut self, _minute: u16) {}

    /// Copyable facts for the identification question bank.
    pub fn key_facts(&self) -> Vec<(String, String)> {
        vec![
            ("呼号".to_string(), self.call_sign.clone()),
            ("报文".to_string(), self.message.clone()),
            ("速率".to_string(), format!("{:.0} WPM", self.wpm)),
            ("调制".to_string(), "CW 等幅报".to_string()),
        ]
    }

    /// One-line Chinese description of the current program.
    pub fn content_summary(&self) -> String {
        format!("CW 等幅报 · {} · {:.0} WPM", self.message, self.wpm)
    }

    /// Add baseband IQ samples to `out`. Carrier phase and slow fading carry
    /// over between calls.
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        if out.is_empty() || self.envelope.is_empty() {
            return;
        }
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        let dt = 1.0 / IQ_RATE;
        let carrier_step = TAU * offset / IQ_RATE;
        let chirp_decay = (-dt / self.chirp_tau).exp();
        let qsb_step = TAU * self.qsb_freq * dt;
        let n = self.envelope.len();

        for value in out.iter_mut() {
            let env = self.envelope[self.pos];
            self.pos = (self.pos + 1) % n;
            let on = env > 0.05;

            // Key-down: re-arm the chirp (negative frequency offset decaying
            // exponentially back to zero; its phase accumulates into the carrier).
            if on && !self.prev_on {
                self.chirp_freq = -self.chirp_delta;
            }
            self.prev_on = on;
            self.chirp_freq *= chirp_decay;
            self.qsb_phase = (self.qsb_phase + qsb_step) % TAU;

            if audible {
                self.phase = (self.phase + carrier_step + TAU * self.chirp_freq / IQ_RATE) % TAU;
                // Slow QSB fade: amplitude swings between 1-depth and 1.
                let qsb = 1.0 - self.qsb_depth * (0.5 - 0.5 * self.qsb_phase.sin());
                let amp = gain * env * qsb;
                *value += Complex32::new(amp * self.phase.cos(), amp * self.phase.sin());
            }
        }
    }
}

/// Decode a keyed-audio Morse signal to ASCII text.
///
/// Input is real-valued audio at `sample_rate` (a ~700 Hz sidetone, or any
/// tone); detection is envelope-based, so the tone frequency does not matter.
/// Pipeline: square-law envelope -> one-pole lowpass -> adaptive peak-gated
/// threshold -> run-length classification -> Morse lookup.
pub fn decode_cw(samples: &[f32], sample_rate: f32) -> String {
    if samples.is_empty() || sample_rate <= 0.0 {
        return String::new();
    }
    let n = samples.len();

    // Square-law envelope detection with a ~180 Hz one-pole smoother.
    let smooth_alpha = 1.0 - (-TAU * 180.0 / sample_rate).exp();
    let mut env = Vec::with_capacity(n);
    let mut smooth = 0.0f32;
    for &x in samples {
        smooth = smooth_alpha * x * x + (1.0 - smooth_alpha) * smooth;
        env.push(smooth.max(0.0).sqrt());
    }

    // Slow peak tracker; threshold sits well below a keyed peak but above silence.
    let peak_alpha = 1.0 - (-TAU * 1.5 / sample_rate).exp();
    let mut peak = 0.0f32;
    for &e in &env {
        if e > peak {
            peak = e;
        } else {
            peak *= 1.0 - peak_alpha;
        }
    }
    let thresh = 0.35 * peak.max(1e-6);

    // Run-length encode the on/off keying.
    let mut runs: Vec<(bool, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        let on = env[i] > thresh;
        let mut j = i;
        while j < n && (env[j] > thresh) == on {
            j += 1;
        }
        runs.push((on, j - i));
        i = j;
    }

    // Shortest on-run is a dot; jitter keeps dashes well separated from it.
    let mut on_lengths: Vec<f32> = runs
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, len)| *len as f32)
        .collect();
    if on_lengths.is_empty() {
        return String::new();
    }
    on_lengths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let unit = on_lengths[0].max(1.0);

    let mut text = String::new();
    let mut code = String::new();

    for (on, len) in &runs {
        if *on {
            let dash = (*len as f32) > 1.8 * unit;
            code.push(if dash { '-' } else { '.' });
        } else {
            if code.is_empty() {
                continue;
            }
            let ratio = *len as f32 / unit;
            if ratio > 5.0 {
                flush_code(&mut code, &mut text);
                text.push(' ');
            } else if ratio > 1.5 {
                flush_code(&mut code, &mut text);
            }
            // ratio <= 1.5: intra-character gap, keep accumulating `code`.
        }
    }
    flush_code(&mut code, &mut text);
    normalize(&mut text);
    text
}

fn flush_code(code: &mut String, text: &mut String) {
    if code.is_empty() {
        return;
    }
    if let Some(ch) = morse_decode(code) {
        text.push(ch);
    }
    code.clear();
}

fn normalize(text: &mut String) {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    *text = collapsed;
}

fn normalized_str(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_all(station: &mut CwStation, samples: usize) -> Vec<Complex32> {
        let mut out = vec![Complex32::ZERO; samples];
        let chunk = 480;
        let mut pos = 0;
        while pos < samples {
            let end = (pos + chunk).min(samples);
            station.render(station.freq_hz, 1.0, &mut out[pos..end]);
            pos = end;
        }
        out
    }

    fn char_accuracy(a: &str, b: &str) -> f32 {
        let ca: Vec<char> = a.chars().collect();
        let cb: Vec<char> = b.chars().collect();
        let common = ca.iter().zip(cb.iter()).filter(|(x, y)| x == y).count();
        common as f32 / ca.len().max(cb.len()) as f32
    }

    #[test]
    fn gain_scales_linearly() {
        let len = CwStation::new(7_030_000, 1234).envelope.len().min(120_000);
        let mut a = CwStation::new(7_030_000, 1234);
        let mut b = CwStation::new(7_030_000, 1234);
        let mut xa = vec![Complex32::ZERO; len];
        let mut xb = vec![Complex32::ZERO; len];
        a.render(7_030_000, 1.0, &mut xa);
        b.render(7_030_000, 2.0, &mut xb);

        let ra = xa.iter().map(|z| z.norm_sqr()).sum::<f32>() / len as f32;
        let rb = xb.iter().map(|z| z.norm_sqr()).sum::<f32>() / len as f32;
        assert!(ra > 1e-6, "reference power too small: {ra}");
        let power_ratio = rb / ra;
        assert!((power_ratio - 4.0).abs() < 0.5, "power ratio={power_ratio}");
    }

    #[test]
    fn chirp_present_at_keydown_and_decays() {
        let mut st = CwStation::new(7_030_000, 777);
        let len = st.envelope.len();
        let iq = render_all(&mut st, len);
        let env = st.envelope().to_vec();
        let start = env
            .iter()
            .position(|&e| e > 0.05)
            .expect("signal should key on");

        let mut early: Vec<f32> = Vec::new();
        let mut late: Vec<f32> = Vec::new();
        for i in start..(len - 1) {
            let z0 = iq[i];
            let z1 = iq[i + 1];
            if z0.norm() < 1e-4 || z1.norm() < 1e-4 {
                continue;
            }
            let phase_step = (z1 * z0.conj()).arg();
            let freq = phase_step * IQ_RATE / TAU;
            let ms = (i - start) as f32 / IQ_RATE * 1000.0;
            if (1.0..=3.0).contains(&ms) {
                early.push(freq);
            } else if ms >= 25.0 {
                late.push(freq);
            }
        }
        assert!(early.len() > 10, "early window empty");
        assert!(late.len() > 10, "late window empty");
        let early_mean = early.iter().sum::<f32>() / early.len() as f32;
        let late_mean = late.iter().sum::<f32>() / late.len() as f32;
        assert!(early_mean < -10.0, "early chirp offset={early_mean} Hz");
        assert!(late_mean.abs() < 15.0, "chirp not decayed: {late_mean} Hz");
    }

    #[test]
    fn jitter_varies_lengths_within_bounds() {
        let st = CwStation::new(7_030_000, 4242);
        let env = st.envelope();
        let mut runs: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < env.len() {
            let on = env[i] > 0.5;
            let mut j = i;
            while j < env.len() && (env[j] > 0.5) == on {
                j += 1;
            }
            if on {
                runs.push(j - i);
            }
            i = j;
        }
        assert!(runs.len() >= 5, "too few keyed elements: {}", runs.len());

        // Theoretical dit length; jitter is applied around this ideal unit.
        let unit = IQ_RATE * 1.2 / st.wpm();
        let mut dot_lens: Vec<f32> = Vec::new();
        for &r in &runs {
            let rel = r as f32 / unit;
            if rel < 1.8 {
                assert!((0.85..=1.15).contains(&rel), "dot relative length={rel}");
                dot_lens.push(r as f32);
            } else {
                let rel_dash = rel / 3.0;
                assert!(
                    (0.85..=1.15).contains(&rel_dash),
                    "dash relative length={rel_dash}"
                );
            }
        }
        assert!(dot_lens.len() >= 3, "not enough dots");

        let mean = dot_lens.iter().sum::<f32>() / dot_lens.len() as f32;
        let var = dot_lens.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / dot_lens.len() as f32;
        assert!(var > 1.0, "no jitter variance: {var}");
    }

    #[test]
    fn qsb_depth_in_bounds_and_fades_levels() {
        let mut st = CwStation::new(7_030_000, 909);
        assert!(
            (0.30..=0.50).contains(&st.qsb_depth),
            "depth={}",
            st.qsb_depth
        );
        assert!((0.05..=0.20).contains(&st.qsb_freq), "freq={}", st.qsb_freq);

        let len = st.envelope.len();
        let iq = render_all(&mut st, len);
        // Plateau samples only; ramp shoulders are excluded so the ratio
        // reflects the QSB fade rather than the keying envelope.
        let mut levels: Vec<f32> = Vec::new();
        for (i, z) in iq.iter().enumerate() {
            if st.envelope[i] > 0.95 {
                levels.push(z.norm());
            }
        }
        assert!(levels.len() > 100);
        let min = levels.iter().fold(f32::INFINITY, |a, &b| a.min(b));
        let max = levels.iter().fold(0.0f32, |a, &b| a.max(b));
        let ratio = min / max;
        assert!(ratio <= 1.0, "ratio={ratio}");
        assert!(
            ratio >= 1.0 - st.qsb_depth - 0.08,
            "ratio={ratio} depth={}",
            st.qsb_depth
        );
    }

    #[test]
    fn signal_is_narrowband() {
        let mut st = CwStation::new(7_030_000, 31337);
        let len = st.envelope.len().min(96_000);
        let iq = render_all(&mut st, len);
        let win = 4096;
        let first_on = st.envelope().iter().position(|&e| e > 0.7).unwrap();
        let start = first_on + win;
        assert!(start + win < len, "window does not fit");

        let mut total = 0.0f32;
        let mut central = 0.0f32;
        for k in 0..win {
            let mut sr = 0.0f32;
            let mut si = 0.0f32;
            for n in 0..win {
                let z = iq[start + n];
                let ang = -TAU * k as f32 * n as f32 / win as f32;
                sr += z.re * ang.cos() - z.im * ang.sin();
                si += z.re * ang.sin() + z.im * ang.cos();
            }
            let power = sr * sr + si * si;
            total += power;
            let bin_hz = k as f32 * IQ_RATE / win as f32;
            if bin_hz < 200.0 || bin_hz > IQ_RATE - 200.0 {
                central += power;
            }
        }
        assert!(total > 1.0, "no signal energy");
        assert!(
            central / total > 0.8,
            "central fraction={}",
            central / total
        );
    }

    fn decode_roundtrip(seed: u32) {
        let st = CwStation::new(7_030_000, seed);
        let env = st.envelope();
        // Decimate x8 to a 12 kHz audio rate; keep chunk maxima so on-runs survive.
        let audio: Vec<f32> = env
            .chunks(8)
            .map(|c| c.iter().copied().fold(0.0f32, f32::max))
            .collect();
        let rate = IQ_RATE / 8.0;
        let samples: Vec<f32> = audio
            .iter()
            .enumerate()
            .map(|(i, &e)| e * (TAU * 700.0 * i as f32 / rate).sin())
            .collect();

        let decoded = decode_cw(&samples, rate);
        let expected = normalized_str(st.message());
        let acc = char_accuracy(&decoded, &expected);
        assert!(
            acc >= 0.90,
            "seed={seed} decoded='{decoded}' expected='{expected}' accuracy={acc}"
        );
    }

    #[test]
    fn decodes_roundtrip_seed_a() {
        decode_roundtrip(101);
    }

    #[test]
    fn decodes_roundtrip_seed_b() {
        decode_roundtrip(204);
    }

    #[test]
    fn facts_match_message() {
        let st = CwStation::new(7_030_000, 55);
        let facts = st.key_facts();
        assert!(facts.iter().any(|(k, v)| k == "报文" && v == st.message()));
        assert!(
            facts
                .iter()
                .any(|(k, v)| k == "呼号" && v.starts_with("FB-"))
        );
        assert!(st.content_summary().contains(st.message()));
    }
}
