//! Freebird HF — a realtime shortwave SDR listening simulator.
//!
//! M4: window + CJK egui UI + cpal output + 96 kHz IQ + scheduled world +
//! panadapter/waterfall + AM/SSB/CW demodulation.

mod audio;
mod calendar;
mod content;
mod dsp;
mod game;
mod identify;
mod keymap;
mod radio;
mod station;
mod ui;
mod world;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};

fn main() -> anyhow::Result<()> {
    let radio_state = radio::RadioState::new_shared();
    apply_cli(&radio_state);
    let snapshot = Arc::new(Mutex::new(dsp::Snapshot::default()));

    let station = station::StationWorld::new();
    let world = world::World::new();
    let (producer, consumer) = audio::ring();
    let (sfx_producer, sfx_consumer) = audio::ring();
    let output = audio::start_output(consumer, sfx_consumer);
    let out_rate = output.info.sample_rate;
    let cat_sfx = audio::SfxPlayer::load(sfx_producer, "assets/sfx/cat_meow_12k.pcm", out_rate);
    dsp::spawn(
        radio_state.clone(),
        snapshot.clone(),
        producer,
        out_rate,
        station,
        world,
    );
    // Let the DSP prefetch ~100 ms before starting the stream, so startup is clean.
    std::thread::sleep(Duration::from_millis(150));
    output.start();

    let window = WindowPlugin {
        primary_window: Some(Window {
            title: "Freebird HF".into(),
            resolution: (1600u32, 900u32).into(),
            resizable: true,
            ..default()
        }),
        ..default()
    };

    App::new()
        .add_plugins(DefaultPlugins.set(window).set(render_plugin()))
        .insert_resource(ClearColor(Color::srgb(0.008, 0.012, 0.02)))
        .add_plugins(EguiPlugin::default())
        .insert_resource(ui::UiState::new(
            radio_state,
            snapshot,
            output.info,
            cat_sfx,
        ))
        .add_systems(Startup, ui::setup)
        .add_systems(EguiPrimaryContextPass, ui::ui_system)
        .run();

    Ok(())
}

fn apply_cli(state: &radio::RadioState) {
    let args: Vec<String> = std::env::args().collect();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--debug-tone" => state.set_debug_tone(true),
            "--freq" => {
                if let Some(value) = args.get(index + 1).and_then(|v| v.parse::<u64>().ok()) {
                    state.set_freq_hz(value);
                    index += 1;
                }
            }
            "--mode" => {
                if let Some(value) = args.get(index + 1) {
                    let mode = match value.to_ascii_lowercase().as_str() {
                        "am" => Some(radio::Mode::Am),
                        "usb" => Some(radio::Mode::Usb),
                        "lsb" => Some(radio::Mode::Lsb),
                        "cw" => Some(radio::Mode::Cw),
                        "fm" => Some(radio::Mode::Fm),
                        _ => None,
                    };
                    if let Some(mode) = mode {
                        state.set_mode(mode);
                        index += 1;
                    }
                }
            }
            _ => {}
        }
        index += 1;
    }
}
fn render_plugin() -> RenderPlugin {
    #[cfg(target_os = "windows")]
    let settings = WgpuSettings {
        backends: Some(Backends::DX12),
        ..default()
    };
    #[cfg(not(target_os = "windows"))]
    let settings = WgpuSettings::default();

    RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(settings)),
        ..default()
    }
}
