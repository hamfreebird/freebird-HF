//! Audio output: a lock-free SPSC ring between the DSP thread and the cpal
//! callback. The cpal stream lives on its own thread so Bevy never has to hold
//! a non-Send stream handle.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};

const TARGET_SAMPLE_RATE: u32 = 48_000;
const RING_CAPACITY: usize = 16_384; // ~341 ms at 48 kHz

struct SharedRing {
    data: Box<[UnsafeCell<f32>]>,
    mask: usize,
    read: AtomicUsize,
    write: AtomicUsize,
}

// Safety: single producer / single consumer; indices use acquire/release.
unsafe impl Sync for SharedRing {}
unsafe impl Send for SharedRing {}

pub struct Producer {
    shared: Arc<SharedRing>,
}

pub struct Consumer {
    shared: Arc<SharedRing>,
}

pub fn ring() -> (Producer, Consumer) {
    let capacity = RING_CAPACITY.next_power_of_two();
    let data = (0..capacity)
        .map(|_| UnsafeCell::new(0.0f32))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let shared = Arc::new(SharedRing {
        data,
        mask: capacity - 1,
        read: AtomicUsize::new(0),
        write: AtomicUsize::new(0),
    });
    (
        Producer {
            shared: shared.clone(),
        },
        Consumer { shared },
    )
}

impl Producer {
    /// Push one mono sample. Returns false when the ring is full.
    pub fn push(&mut self, sample: f32) -> bool {
        let write = self.shared.write.load(Ordering::Relaxed);
        let read = self.shared.read.load(Ordering::Acquire);
        if write.wrapping_sub(read) >= self.shared.data.len() {
            return false;
        }
        // Safety: only this producer writes at `write`.
        unsafe {
            *self.shared.data[write & self.shared.mask].get() = sample;
        }
        self.shared
            .write
            .store(write.wrapping_add(1), Ordering::Release);
        true
    }

    pub fn push_slice(&mut self, samples: &[f32]) -> usize {
        let mut pushed = 0;
        for &s in samples {
            if !self.push(s) {
                break;
            }
            pushed += 1;
        }
        pushed
    }
}

impl Consumer {
    fn pop(&mut self) -> Option<f32> {
        let read = self.shared.read.load(Ordering::Relaxed);
        let write = self.shared.write.load(Ordering::Acquire);
        if read == write {
            return None;
        }
        // Safety: only this consumer reads at `read`.
        let sample = unsafe { *self.shared.data[read & self.shared.mask].get() };
        self.shared
            .read
            .store(read.wrapping_add(1), Ordering::Release);
        Some(sample)
    }
}

#[derive(Default)]
pub struct AudioStats {
    pub underruns: AtomicU64,
    pub peak: AtomicU32,
    pub frames: AtomicU64,
}

impl AudioStats {
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0.0f32.to_bits(), Ordering::Relaxed))
    }
}

#[derive(Clone)]
pub struct OutputInfo {
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub ok: bool,
    pub stats: Arc<AudioStats>,
    receiver_muted: Arc<AtomicBool>,
    pause_muted: Arc<AtomicBool>,
}

impl OutputInfo {
    fn silent() -> Self {
        Self {
            device: "（未找到音频设备）".to_string(),
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 2,
            ok: false,
            stats: Arc::new(AudioStats::default()),
            receiver_muted: Arc::new(AtomicBool::new(false)),
            pause_muted: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Mute only the receiver, leaving one-shot SFX (cat meow) audible.
    pub fn set_receiver_muted(&self, muted: bool) {
        self.receiver_muted.store(muted, Ordering::Relaxed);
    }

    /// Mute everything, including SFX; used by the pause screen.
    pub fn set_pause_muted(&self, muted: bool) {
        self.pause_muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.receiver_muted.load(Ordering::Relaxed) || self.pause_muted.load(Ordering::Relaxed)
    }
}

/// Handle returned before the stream starts. Call start() once the DSP ring
/// has been prefilled to avoid a burst of startup underruns.
pub struct Output {
    pub info: OutputInfo,
    start_tx: mpsc::Sender<()>,
}

impl Output {
    pub fn start(&self) {
        let _ = self.start_tx.send(());
    }
}

/// Open the default output device on a dedicated thread and keep the stream
/// alive for the lifetime of the process.
pub fn start_output(consumer: Consumer, sfx: Consumer) -> Output {
    let (tx, rx) = mpsc::channel();
    let (start_tx, start_rx) = mpsc::channel();
    thread::Builder::new()
        .name("freebird-audio".into())
        .spawn(move || {
            match open_stream(consumer, sfx) {
                Ok((info, stream)) => {
                    let _ = tx.send(info);
                    // Wait for the DSP thread to prefill the ring, then start audio.
                    let _ = start_rx.recv();
                    let _ = stream.play();
                    let _stream = stream;
                    loop {
                        thread::sleep(Duration::from_secs(1));
                    }
                }
                Err(err) => {
                    eprintln!("audio: {err:#}");
                    let _ = tx.send(OutputInfo::silent());
                }
            }
        })
        .expect("spawn audio thread");

    let info = rx
        .recv_timeout(Duration::from_secs(6))
        .unwrap_or_else(|_| OutputInfo::silent());
    Output { info, start_tx }
}

fn open_stream(
    mut consumer: Consumer,
    mut sfx: Consumer,
) -> anyhow::Result<(OutputInfo, cpal::Stream)> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow::anyhow!("no default output device"))?;
    let name = device
        .description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|_| "unknown".into());

    let default = device.default_output_config()?;
    let chosen = pick_config(&device, &default).unwrap_or(default);
    let sample_format = chosen.sample_format();
    let config: StreamConfig = chosen.config();
    let channels = config.channels as usize;
    let stats = Arc::new(AudioStats::default());
    let receiver_muted = Arc::new(AtomicBool::new(false));
    let pause_muted = Arc::new(AtomicBool::new(false));

    let err_stats = stats.clone();
    let err_fn = move |err| {
        eprintln!("audio stream error: {err}");
        err_stats.underruns.fetch_add(1, Ordering::Relaxed);
    };

    let data_stats = stats.clone();
    let data_receiver_muted = receiver_muted.clone();
    let data_pause_muted = pause_muted.clone();
    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
            &config,
            move |data: &mut [f32], _| {
                fill_f32(
                    data,
                    &mut consumer,
                    &mut sfx,
                    &data_stats,
                    &data_receiver_muted,
                    &data_pause_muted,
                    channels,
                );
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
            &config,
            move |data: &mut [i16], _| {
                fill_i16(
                    data,
                    &mut consumer,
                    &mut sfx,
                    &data_stats,
                    &data_receiver_muted,
                    &data_pause_muted,
                    channels,
                );
            },
            err_fn,
            None,
        )?,
        other => anyhow::bail!("unsupported sample format {other:?}"),
    };

    let info = OutputInfo {
        device: name,
        sample_rate: config.sample_rate,
        channels: config.channels,
        ok: true,
        stats,
        receiver_muted,
        pause_muted,
    };

    Ok((info, stream))
}

fn pick_config(
    device: &cpal::Device,
    default: &cpal::SupportedStreamConfig,
) -> Option<cpal::SupportedStreamConfig> {
    if default.sample_rate() == TARGET_SAMPLE_RATE && default.channels() >= 2 {
        return Some(default.clone());
    }
    let ranges = device.supported_output_configs().ok()?;
    let mut fallback = None;
    for range in ranges {
        if range.channels() < 2 {
            continue;
        }
        if range.min_sample_rate() > TARGET_SAMPLE_RATE
            || range.max_sample_rate() < TARGET_SAMPLE_RATE
        {
            continue;
        }
        let candidate = range.with_sample_rate(TARGET_SAMPLE_RATE);
        if candidate.sample_format() == SampleFormat::F32 {
            return Some(candidate);
        }
        fallback.get_or_insert(candidate);
    }
    fallback
}

fn fill_f32(
    data: &mut [f32],
    receiver: &mut Consumer,
    sfx: &mut Consumer,
    stats: &AudioStats,
    receiver_muted: &AtomicBool,
    pause_muted: &AtomicBool,
    channels: usize,
) {
    stats
        .frames
        .fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
    let receiver_silent = receiver_muted.load(Ordering::Relaxed);
    let all_silent = pause_muted.load(Ordering::Relaxed);
    let mut peak = 0.0f32;
    for frame in data.chunks_mut(channels.max(1)) {
        let rx = match receiver.pop() {
            Some(sample) => sample,
            None => {
                if !all_silent && !receiver_silent {
                    stats.underruns.fetch_add(1, Ordering::Relaxed);
                }
                0.0
            }
        };
        let fx = sfx.pop().unwrap_or(0.0);
        let sample = if all_silent {
            0.0
        } else {
            (if receiver_silent { 0.0 } else { rx } + fx).clamp(-1.0, 1.0)
        };
        peak = peak.max(sample.abs());
        for out in frame.iter_mut() {
            *out = sample;
        }
    }
    stats.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
}

fn fill_i16(
    data: &mut [i16],
    receiver: &mut Consumer,
    sfx: &mut Consumer,
    stats: &AudioStats,
    receiver_muted: &AtomicBool,
    pause_muted: &AtomicBool,
    channels: usize,
) {
    stats
        .frames
        .fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
    let receiver_silent = receiver_muted.load(Ordering::Relaxed);
    let all_silent = pause_muted.load(Ordering::Relaxed);
    let mut peak = 0.0f32;
    for frame in data.chunks_mut(channels.max(1)) {
        let rx = match receiver.pop() {
            Some(sample) => sample,
            None => {
                if !all_silent && !receiver_silent {
                    stats.underruns.fetch_add(1, Ordering::Relaxed);
                }
                0.0
            }
        };
        let fx = sfx.pop().unwrap_or(0.0);
        let sample = if all_silent {
            0.0
        } else {
            (if receiver_silent { 0.0 } else { rx } + fx).clamp(-1.0, 1.0)
        };
        peak = peak.max(sample.abs());
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        for out in frame.iter_mut() {
            *out = value;
        }
    }
    stats.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
}

/// One-shot SFX player feeding the independent SFX ring. The UI pushes a
/// small chunk each frame so the ring never overflows.
pub struct SfxPlayer {
    producer: Producer,
    samples: Vec<f32>,
    offset: usize,
    active: bool,
}

impl SfxPlayer {
    pub fn load(producer: Producer, path: &str, out_rate: u32) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let mut source = Vec::with_capacity(bytes.len() / 4);
        for chunk in bytes.as_chunks::<4>().0 {
            source.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        if source.len() < 2 {
            return None;
        }
        let rms =
            (source.iter().map(|sample| sample * sample).sum::<f32>() / source.len() as f32).sqrt();
        let gain = if rms > 1e-6 { 0.16 / rms } else { 1.0 };
        for sample in &mut source {
            *sample = (*sample * gain).clamp(-0.8, 0.8);
        }
        let samples = if out_rate == 12_000 {
            source
        } else {
            let ratio = out_rate as f64 / 12_000.0;
            let length = (source.len() as f64 * ratio).round() as usize;
            let mut resampled = Vec::with_capacity(length);
            for index in 0..length {
                let pos = index as f64 / ratio;
                let base = pos.floor() as usize;
                let frac = (pos - base as f64) as f32;
                let a = source[base.min(source.len() - 1)];
                let b = source[(base + 1).min(source.len() - 1)];
                resampled.push(a + (b - a) * frac);
            }
            resampled
        };
        // Keep the one-shot short enough for the SPSC ring.
        let max_len = (out_rate as usize / 2).max(1);
        let samples = samples.into_iter().take(max_len).collect();
        Some(Self {
            producer,
            samples,
            offset: 0,
            active: false,
        })
    }

    pub fn play(&mut self) {
        self.offset = 0;
        self.active = true;
    }

    pub fn tick(&mut self) -> usize {
        if !self.active {
            return 0;
        }
        let end = (self.offset + 1024).min(self.samples.len());
        let pushed = self.producer.push_slice(&self.samples[self.offset..end]);
        self.offset += pushed;
        if self.offset >= self.samples.len() {
            self.active = false;
        }
        pushed
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cc0_cat_meow_loads_and_plays() {
        let (producer, _consumer) = ring();
        let mut player = SfxPlayer::load(producer, "assets/sfx/cat_meow_12k.pcm", 48_000)
            .expect("CC0 cat meow PCM");
        assert!(player.samples.len() > 1_000);
        player.play();
        assert!(player.active);
        assert!(player.tick() > 0);
    }
}
