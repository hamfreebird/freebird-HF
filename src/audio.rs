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
    muted: Arc<AtomicBool>,
}

impl OutputInfo {
    fn silent() -> Self {
        Self {
            device: "（未找到音频设备）".to_string(),
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 2,
            ok: false,
            stats: Arc::new(AudioStats::default()),
            muted: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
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
pub fn start_output(consumer: Consumer) -> Output {
    let (tx, rx) = mpsc::channel();
    let (start_tx, start_rx) = mpsc::channel();
    thread::Builder::new()
        .name("freebird-audio".into())
        .spawn(move || {
            match open_stream(consumer) {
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

fn open_stream(mut consumer: Consumer) -> anyhow::Result<(OutputInfo, cpal::Stream)> {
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
    let muted = Arc::new(AtomicBool::new(false));

    let err_stats = stats.clone();
    let err_fn = move |err| {
        eprintln!("audio stream error: {err}");
        err_stats.underruns.fetch_add(1, Ordering::Relaxed);
    };

    let data_stats = stats.clone();
    let data_muted = muted.clone();
    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream::<f32, _, _>(
            &config,
            move |data: &mut [f32], _| {
                fill_f32(data, &mut consumer, &data_stats, &data_muted, channels);
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_output_stream::<i16, _, _>(
            &config,
            move |data: &mut [i16], _| {
                fill_i16(data, &mut consumer, &data_stats, &data_muted, channels);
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
        muted,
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
    consumer: &mut Consumer,
    stats: &AudioStats,
    muted: &AtomicBool,
    channels: usize,
) {
    stats
        .frames
        .fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
    let silent = muted.load(Ordering::Relaxed);
    let mut peak = 0.0f32;
    for frame in data.chunks_mut(channels.max(1)) {
        let sample = consumer.pop().unwrap_or_else(|| {
            stats.underruns.fetch_add(1, Ordering::Relaxed);
            0.0
        });
        let sample = if silent { 0.0 } else { sample };
        peak = peak.max(sample.abs());
        for out in frame.iter_mut() {
            *out = sample;
        }
    }
    stats.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
}

fn fill_i16(
    data: &mut [i16],
    consumer: &mut Consumer,
    stats: &AudioStats,
    muted: &AtomicBool,
    channels: usize,
) {
    stats
        .frames
        .fetch_add((data.len() / channels.max(1)) as u64, Ordering::Relaxed);
    let silent = muted.load(Ordering::Relaxed);
    let mut peak = 0.0f32;
    for frame in data.chunks_mut(channels.max(1)) {
        let sample = consumer.pop().unwrap_or_else(|| {
            stats.underruns.fetch_add(1, Ordering::Relaxed);
            0.0
        });
        let sample = if silent { 0.0 } else { sample };
        peak = peak.max(sample.abs());
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        for out in frame.iter_mut() {
            *out = value;
        }
    }
    stats.peak.fetch_max(peak.to_bits(), Ordering::Relaxed);
}
