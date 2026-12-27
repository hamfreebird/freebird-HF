//! 气象 / VOLMET 广播：模板报文 + 程序化音节语音合成（英文 / 中文），AM 调制。
//!
//! 本文件自包含：仅依赖 `std` 与 `num_complex::Complex32`，可独立编译与测试。
//! 所有地名、机场代码、呼号均为架空原创。

use std::f32::consts::TAU;

use num_complex::Complex32;

/// IQ 采样率（Hz）。
pub const IQ_RATE: f32 = 96_000.0;
/// 内部语音程序采样率（Hz）。
const PROGRAM_RATE: f32 = 12_000.0;
const STEP: f32 = PROGRAM_RATE / IQ_RATE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Marine,
    Volmet,
}

impl WeatherKind {
    /// 节目类别中文名。
    pub fn label(&self) -> &'static str {
        match self {
            WeatherKind::Marine => "气象广播",
            WeatherKind::Volmet => "VOLMET 航空",
        }
    }
}

/// 全部节目类别。
pub const ALL: [WeatherKind; 2] = [WeatherKind::Marine, WeatherKind::Volmet];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lang {
    Chinese,
    English,
}

const REGIONS_ZH: [&str; 5] = ["雾湾", "北岸", "青岬", "霜原", "南礁"];
const REGIONS_EN: [&str; 5] = [
    "WAN BAY",
    "NORTH SHORE",
    "CAPE GREEN",
    "FROST PLAIN",
    "SOUTH REEF",
];
const AIRPORTS: [&str; 5] = ["FBWA", "FBBB", "FBCA", "FBSP", "FBNR"];

/// 确定性 xorshift32。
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
}

/// 由 seed / 小时 / 十分钟桶派生确定性变体编号。
fn hash32(seed: u32, hour: u32, ten: u32) -> u32 {
    let mut x = seed
        .wrapping_mul(2_654_435_761)
        .wrapping_add(hour.wrapping_mul(40_503).wrapping_add(ten.wrapping_mul(97)));
    x ^= x >> 16;
    x = x.wrapping_mul(0x045d_9f3b);
    x ^= x >> 16;
    x
}

struct MetReport {
    airport: &'static str,
    vis: u32,
    rvr: u32,
    qnh: u32,
    temp: u32,
    wind_dir: u32,
    wind_spd: u32,
}

/// 语音合成单元（一个音节或一个英文词）。
struct Unit {
    scale: f32,
}

fn is_cjk(ch: char) -> bool {
    (ch as u32) > 0x2E80
}

/// 将文本切成语音单元：英文连续字母归为一个词，CJK 字符各为一个音节，标点为短停顿。
fn split_units(text: &str, lang: Lang) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut word_len = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if word_len > 0 {
                units.push(Unit {
                    scale: 1.0 + 0.15 * word_len as f32,
                });
                word_len = 0;
            }
            continue;
        }
        if lang == Lang::Chinese && is_cjk(ch) {
            if word_len > 0 {
                units.push(Unit {
                    scale: 1.0 + 0.15 * word_len as f32,
                });
                word_len = 0;
            }
            units.push(Unit { scale: 1.0 });
        } else if ch.is_ascii_alphanumeric() {
            word_len += 1;
        } else {
            if word_len > 0 {
                units.push(Unit {
                    scale: 1.0 + 0.15 * word_len as f32,
                });
                word_len = 0;
            }
            units.push(Unit { scale: 0.3 });
        }
    }
    if word_len > 0 {
        units.push(Unit {
            scale: 1.0 + 0.15 * word_len as f32,
        });
    }
    units
}

/// 程序化音节语音：谐波串 + 半正弦包络；英文/中文节奏与基频不同，VOLMET 更紧凑。
fn synth_voice(transcript: &str, lang: Lang, kind: WeatherKind) -> Vec<f32> {
    let (syllable_dur, gap, pitch) = match kind {
        WeatherKind::Volmet => (0.16, 0.05, 140.0),
        WeatherKind::Marine => match lang {
            Lang::Chinese => (0.30, 0.10, 100.0),
            Lang::English => (0.26, 0.09, 125.0),
        },
    };
    let units = split_units(transcript, lang);
    let mut rng = XorShift(12_345);
    let mut samples = Vec::new();
    let mut t = 0.0f32;
    for unit in &units {
        let dur = syllable_dur * unit.scale;
        let n = (PROGRAM_RATE * dur) as usize;
        if n == 0 {
            continue;
        }
        let base = pitch * (1.0 + 0.06 * (rng.next() % 1000) as f32 / 1000.0);
        for i in 0..n {
            let frac = i as f32 / n as f32;
            let env = (std::f32::consts::PI * frac).sin().powi(2);
            let mut voiced = 0.0;
            for h in 1..=6 {
                voiced += (TAU * base * h as f32 * (t + i as f32 / PROGRAM_RATE)).sin() / h as f32;
            }
            let value = (0.8 * env * voiced / 1.5).clamp(-1.0, 1.0);
            samples.push(value);
        }
        let gn = (PROGRAM_RATE * gap) as usize;
        samples.extend(std::iter::repeat_n(0.0, gn));
        t += dur + gap;
    }
    samples
}

/// 气象 / VOLMET 广播台站。
pub struct WeatherStation {
    freq_hz: u64,
    seed: u32,
    kind: WeatherKind,
    lang: Lang,
    minute: u16,
    transcript: String,
    facts: Vec<(String, String)>,
    voice: Vec<f32>,
    pos: f32,
    phase: f32,
}

impl WeatherStation {
    /// 固定载频 `freq_hz`；`seed` 决定类别、语言与报文变体，完全确定。
    pub fn new(freq_hz: u64, seed: u32) -> Self {
        let kind = if seed.is_multiple_of(2) {
            WeatherKind::Marine
        } else {
            WeatherKind::Volmet
        };
        let lang = if kind == WeatherKind::Volmet {
            Lang::English
        } else if seed % 4 < 2 {
            Lang::Chinese
        } else {
            Lang::English
        };
        let mut st = Self {
            freq_hz,
            seed,
            kind,
            lang,
            minute: 0,
            transcript: String::new(),
            facts: Vec::new(),
            voice: Vec::new(),
            pos: 0.0,
            phase: 0.0,
        };
        st.refresh();
        st
    }

    /// 按当前 UTC 小时 / 十分钟桶确定性刷新预报内容。
    fn refresh(&mut self) {
        let hour = (self.minute / 60) as u32;
        let ten = ((self.minute % 60) / 10) as u32;
        let variant = hash32(self.seed, hour, ten);
        match self.kind {
            WeatherKind::Marine => self.build_marine(variant),
            WeatherKind::Volmet => self.build_volmet(variant),
        }
        self.voice = synth_voice(&self.transcript, self.lang, self.kind);
    }

    fn build_marine(&mut self, variant: u32) {
        let mut rng = XorShift(variant);
        let ri = rng.next() as usize % REGIONS_ZH.len();
        let wind = 4 + rng.next() % 4;
        let waves = (10 + rng.next() % 26) as f32 / 10.0;
        let vis = 5 + rng.next() % 11;
        let outlook = (wind as i32 - 2 + rng.next() as i32 % 3).clamp(3, 7) as u32;
        let region_zh = REGIONS_ZH[ri];
        let region_en = REGIONS_EN[ri];
        match self.lang {
            Lang::Chinese => {
                self.transcript = format!(
                    "{region_zh}海区海洋天气预报：风力 {wind} 级，浪高 {waves:.1} 米，能见度 {vis} 公里，未来 12 小时转 {outlook} 级。"
                );
                self.facts = vec![
                    ("海区".to_string(), format!("{region_zh}海区")),
                    ("风力".to_string(), format!("{wind} 级")),
                    ("浪高".to_string(), format!("{waves:.1} 米")),
                    ("语言".to_string(), "中文".to_string()),
                ];
            }
            Lang::English => {
                self.transcript = format!(
                    "MARINE FORECAST FOR {region_en}: WIND FORCE {wind}, WAVES {waves:.1} METRES, VISIBILITY {vis} KM, OUTLOOK WIND FORCE {outlook}."
                );
                self.facts = vec![
                    ("海区".to_string(), region_en.to_string()),
                    ("风力".to_string(), format!("FORCE {wind}")),
                    ("浪高".to_string(), format!("{waves:.1} METRES")),
                    ("语言".to_string(), "English".to_string()),
                ];
            }
        }
    }

    fn build_volmet(&mut self, variant: u32) {
        let mut rng = XorShift(variant);
        let ri = rng.next() as usize % REGIONS_EN.len();
        let hh = self.minute / 60;
        let mm = self.minute % 60;
        let hhmm = format!("{hh:02}{mm:02}");

        let mut reports = Vec::with_capacity(3);
        for k in 0..3 {
            let airport = AIRPORTS[(rng.next() as usize + k) % AIRPORTS.len()];
            let vis = 1000 + rng.next() % 90 * 100;
            let rvr = 800 + rng.next() % ((vis - 800) / 100 + 1) * 100;
            let qnh = 990 + rng.next() % 41;
            let temp = rng.next() % 26;
            let wind_dir = (rng.next() % 36) * 10;
            let wind_spd = 2 + rng.next() % 14;
            reports.push(MetReport {
                airport,
                vis,
                rvr,
                qnh,
                temp,
                wind_dir,
                wind_spd,
            });
        }

        let mut transcript = format!("{} VOLMET {} UTC: ", REGIONS_EN[ri], hhmm);
        for (i, r) in reports.iter().enumerate() {
            if i > 0 {
                transcript.push_str("; ");
            }
            transcript.push_str(&format!(
                "{} VIS {} RVR {} QNH {} TEMP {} WIND {}/{}",
                r.airport, r.vis, r.rvr, r.qnh, r.temp, r.wind_dir, r.wind_spd
            ));
        }
        transcript.push('.');

        let first = &reports[0];
        self.transcript = transcript;
        self.facts = vec![
            ("机场".to_string(), first.airport.to_string()),
            ("能见度".to_string(), format!("{} 米", first.vis)),
            (
                "风".to_string(),
                format!("{} 度 {} 米每秒", first.wind_dir, first.wind_spd),
            ),
            ("报文".to_string(), "VOLMET".to_string()),
        ];
    }

    fn next_voice_sample(&mut self) -> f32 {
        let len = self.voice.len();
        if len < 2 {
            return 0.0;
        }
        let idx = self.pos as usize;
        let frac = self.pos - idx as f32;
        let a = self.voice[idx];
        let b = self.voice[(idx + 1) % len];
        self.pos += STEP;
        if self.pos >= len as f32 {
            self.pos -= len as f32;
        }
        a + (b - a) * frac
    }

    /// AM 调制：`gain * (0.55 + 0.45 * audio) * e^{jφ}`，audio ∈ [-1, 1]。
    pub fn render(&mut self, vfo_hz: u64, gain: f32, out: &mut [Complex32]) {
        let offset = self.freq_hz as f32 - vfo_hz as f32;
        let audible = offset.abs() < IQ_RATE * 0.5;
        let step = TAU * offset / IQ_RATE;
        for value in out {
            let audio = self.next_voice_sample();
            if audible {
                self.phase = (self.phase + step) % TAU;
                let envelope = (0.55 + 0.45 * audio).max(0.0);
                let g = gain * envelope;
                *value += Complex32::from_polar(g, self.phase);
            }
        }
    }

    /// 世界 UTC 分钟 0..1439；按小时 / 十分钟桶刷新预报。
    pub fn set_minute(&mut self, minute: u16) {
        self.minute = minute;
        self.refresh();
    }

    /// 可抄收事实；值均由当前模板字段生成。
    pub fn key_facts(&self) -> Vec<(String, String)> {
        self.facts.clone()
    }

    /// 节目内容摘要。
    pub fn content_summary(&self) -> String {
        format!("{} · {}", self.kind.label(), self.language())
    }

    /// 节目类别。
    pub fn kind(&self) -> WeatherKind {
        self.kind
    }

    /// 播报语言。
    pub fn language(&self) -> &'static str {
        match self.lang {
            Lang::Chinese => "中文",
            Lang::English => "English",
        }
    }

    /// 当前完整报文文本。
    pub fn transcript(&self) -> String {
        self.transcript.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_rms(st: &mut WeatherStation, vfo: u64, blocks: usize, block: usize) -> Vec<f32> {
        let mut rms = Vec::with_capacity(blocks);
        let mut iq = vec![Complex32::ZERO; block];
        for _ in 0..blocks {
            iq.fill(Complex32::ZERO);
            st.render(vfo, 1.0, &mut iq);
            let r = (iq.iter().map(|z| z.norm_sqr()).sum::<f32>() / block as f32).sqrt();
            rms.push(r);
        }
        rms
    }

    #[test]
    fn facts_present_in_transcript() {
        for seed in 0..10 {
            let st = WeatherStation::new(6_010_000, seed);
            let transcript = st.transcript();
            for (key, value) in st.key_facts() {
                if key == "语言" {
                    assert_eq!(value, st.language(), "seed {seed}");
                    continue;
                }
                // 事实中的数字 / 代码 token 必须出现在报文里；单位词不做子串要求。
                for token in value.split_whitespace() {
                    if token.chars().any(|c| c.is_ascii_digit()) {
                        assert!(
                            transcript.contains(token),
                            "seed {seed} transcript missing {token} ({value})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn volmet_format_is_valid() {
        let mut found = false;
        for seed in 0..20 {
            let st = WeatherStation::new(6_010_000, seed);
            if st.kind() != WeatherKind::Volmet {
                continue;
            }
            found = true;
            let t = st.transcript();
            assert!(t.contains("VIS") && t.contains("RVR") && t.contains("QNH"));
            for code in AIRPORTS {
                if t.contains(code) {
                    assert_eq!(code.len(), 4);
                    assert!(code.chars().all(|c| c.is_ascii_uppercase()));
                }
            }
        }
        assert!(found, "no volmet station generated");
    }

    #[test]
    fn marine_keywords_by_language() {
        let mut zh = false;
        let mut en = false;
        for seed in 0..20 {
            let st = WeatherStation::new(6_010_000, seed);
            if st.kind() != WeatherKind::Marine {
                continue;
            }
            let t = st.transcript();
            if st.language() == "中文" {
                zh = true;
                assert!(t.contains("海区") && t.contains("风力") && t.contains("浪高"));
            } else {
                en = true;
                assert!(t.contains("MARINE FORECAST"));
            }
        }
        assert!(zh && en);
    }

    #[test]
    fn envelope_varies_with_voice() {
        let mut st = WeatherStation::new(6_010_000, 0);
        let rms = render_rms(&mut st, 6_010_000, 40, 480);
        let max = rms.iter().copied().fold(0.0, f32::max);
        let min = rms.iter().copied().fold(f32::MAX, f32::min);
        assert!(max > 0.1, "max={max}");
        assert!(max - min > 0.02, "envelope range {min}..{max}");
    }

    #[test]
    fn languages_and_kinds_differ() {
        let marine = WeatherStation::new(6_010_000, 0);
        let volmet = WeatherStation::new(6_010_000, 1);
        assert_ne!(marine.kind(), volmet.kind());
        assert_ne!(marine.transcript(), volmet.transcript());

        let zh = (0..10)
            .map(|s| WeatherStation::new(6_010_000, s))
            .find(|s| s.language() == "中文");
        let en = (0..10)
            .map(|s| WeatherStation::new(6_010_000, s))
            .find(|s| s.language() == "English");
        assert!(zh.is_some() && en.is_some());
        assert_ne!(zh.unwrap().transcript(), en.unwrap().transcript());
    }

    #[test]
    fn set_minute_refreshes_content_across_hours() {
        let mut changed = false;
        for seed in 0..20 {
            let mut st = WeatherStation::new(6_010_000, seed);
            let first = st.transcript().clone();
            st.set_minute(720); // 12:00 UTC
            if st.transcript() != first {
                changed = true;
            }
        }
        assert!(changed, "no seed changed content across hours");
    }

    #[test]
    fn gain_scales_linearly() {
        let mut a = WeatherStation::new(6_010_000, 0);
        let mut b = WeatherStation::new(6_010_000, 0);
        let mut ia = vec![Complex32::ZERO; 480];
        let mut ib = vec![Complex32::ZERO; 480];
        a.render(6_010_000, 1.0, &mut ia);
        b.render(6_010_000, 2.0, &mut ib);
        let pa = ia.iter().map(|z| z.norm()).fold(0.0, f32::max);
        let pb = ib.iter().map(|z| z.norm()).fold(0.0, f32::max);
        assert!(pa > 0.01, "pa={pa}");
        assert!((pb / pa - 2.0).abs() < 0.1, "ratio={}", pb / pa);
    }
}
