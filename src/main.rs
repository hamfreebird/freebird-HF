//! Freebird HF — a realtime shortwave SDR listening simulator.
//!
//! M1 skeleton: window + CJK egui UI + cpal output + 96 kHz noise IQ +
//! panadapter/waterfall + tuning. Stations and demodulation arrive in M2/M4.

mod audio;
mod dsp;
mod radio;
mod station;
mod ui;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};

fn main() -> anyhow::Result<()> {
    let radio_state = radio::RadioState::new_shared();
    if std::env::args().any(|arg| arg == "--debug-tone") {
        radio_state.set_debug_tone(true);
    }
    let snapshot = Arc::new(Mutex::new(dsp::Snapshot::default()));

    let station = station::Station::new();
    let (producer, consumer) = audio::ring();
    let output = audio::start_output(consumer);
    let out_rate = output.info.sample_rate;
    dsp::spawn(
        radio_state.clone(),
        snapshot.clone(),
        producer,
        out_rate,
        station,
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
        .insert_resource(ui::UiState::new(radio_state, snapshot, output.info))
        .add_systems(Startup, ui::setup)
        .add_systems(EguiPrimaryContextPass, ui::ui_system)
        .run();

    Ok(())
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
