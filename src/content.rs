//! Local content library (M5). Public builds fall back to synthesized audio;
//! local PCM is loaded from gitignored `local_assets/` for demos.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::log::info;

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub samples: Arc<Vec<f32>>,
}

#[derive(Default)]
pub struct ContentLibrary {
    pub music: Vec<Track>,
    pub news: Vec<Track>,
    pub qso: Vec<Track>,
}

impl ContentLibrary {
    pub fn new() -> Self {
        let library = Self {
            music: scan(&[
                "local_assets/audio/music",
                "local_assets/audio/music/library",
            ]),
            news: scan(&["local_assets/audio/news"]),
            qso: scan(&["local_assets/audio/ssb"]),
        };
        info!(
            "content: {} music, {} news, {} qso",
            library.music.len(),
            library.news.len(),
            library.qso.len()
        );
        library
    }

    pub fn choose<'a>(&'a self, kind: &str, seed: u32) -> Option<&'a Track> {
        let tracks = match kind {
            "music" => &self.music,
            "news" => &self.news,
            "qso" => &self.qso,
            _ => return None,
        };
        if tracks.is_empty() {
            None
        } else {
            Some(&tracks[seed as usize % tracks.len()])
        }
    }
}

fn scan(dirs: &[&str]) -> Vec<Track> {
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let path = Path::new(dir);
        let Ok(entries) = fs::read_dir(path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            if path.extension().is_some_and(|ext| ext == "pcm")
                && let Some(track) = Track::load(&path, &mut seen)
            {
                tracks.push(track);
            }
        }
    }
    tracks.sort_by(|a, b| a.title.cmp(&b.title));
    tracks
}

impl Track {
    fn load(path: &Path, seen: &mut std::collections::HashSet<PathBuf>) -> Option<Self> {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if !seen.insert(canonical) {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        let (chunks, _) = bytes.as_chunks::<2>();
        let mut samples: Vec<f32> = chunks
            .iter()
            .map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0)
            .collect();
        if samples.len() < 12_000 {
            return None;
        }
        normalize(&mut samples);
        let title = fs::read_to_string(path.with_extension("title"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("Local Program")
                    .replace(['_', '-'], " ")
            });
        Some(Self {
            title,
            samples: Arc::new(samples),
        })
    }
}

fn normalize(samples: &mut [f32]) {
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    if rms < 1e-6 {
        return;
    }
    let gain = 0.12 / rms;
    for sample in samples {
        *sample = (*sample * gain).clamp(-0.9, 0.9);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_loads() {
        let library = ContentLibrary::new();
        assert!(library.music.len() < 10_000);
        assert!(library.news.len() < 10_000);
        assert!(library.qso.len() < 10_000);
    }
}
