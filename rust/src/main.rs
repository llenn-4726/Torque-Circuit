//! Torque Circuit (Rust / macroquad): a rally and circuit racing game with
//! AI opponents, a garage with upgrades, long stages with hills, and online
//! races over WebSockets.

// a release build on Windows opens no console window next to the game
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod ai;
mod app;
mod audio;
mod bench;
mod cars;
mod gfx;
mod gpu;
mod hud;
mod input;
mod maps;
mod net;
mod physics;
mod profile;
mod race;
mod referee;
mod replay;
mod track;
mod ui;
mod world;

use macroquad::prelude::*;

fn window_conf() -> Conf {
    let p = profile::Profile::peek();
    let (w, h) = profile::RESOLUTIONS[p.settings.resolution];
    Conf {
        window_title: "Torque Circuit".to_owned(),
        window_width: w,
        window_height: h,
        fullscreen: p.settings.fullscreen,
        sample_count: if p.settings.quality >= 1 { 4 } else { 1 },
        window_resizable: true,
        // the benchmark runs without vsync, to see how fast a frame really is
        platform: miniquad::conf::Platform { swap_interval: Some(if bench_seconds().is_some() { 0 } else { 1 }), ..Default::default() },
        ..Default::default()
    }
}

/// TORQUE_BENCH=seconds: frame times of a race on every circuit and of the garage.
fn bench_seconds() -> Option<f32> {
    std::env::var("TORQUE_BENCH").ok().map(|v| v.parse().unwrap_or(10.0))
}

#[macroquad::main(window_conf)]
async fn main() {
    gfx::load_font();
    let (profile, warning) = profile::Profile::load();
    let mut app = app::App::new(profile, warning);
    let opaque = gfx::OpaqueAlpha::new();
    // TORQUE_SHOT=/some/prefix: scripted tour of the game, saving screenshots
    let shot = std::env::var("TORQUE_SHOT").ok();
    if shot.is_some() {
        app.autopilot = Some(ai::AiDriver::new(0.95, 0.0));
    }
    let mut bench = bench_seconds().map(bench::Bench::new);
    let mut frame = 0u32;
    loop {
        let start = std::time::Instant::now();
        app.frame();
        opaque.apply();
        if let Some(b) = bench.as_mut() {
            if b.tick(&mut app, start.elapsed()) {
                break;
            }
        }
        if let Some(prefix) = &shot {
            match app.script(frame) {
                Some("end") => break,
                Some(label) => get_screen_data().export_png(&format!("{prefix}-{label}.png")),
                None => {}
            }
        }
        if app.quit {
            break;
        }
        frame += 1;
        next_frame().await;
    }
}
