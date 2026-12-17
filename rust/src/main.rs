//! Torque Circuit (Rust / macroquad port): a racing game with three cars,
//! three maps, AI opponents, a garage with upgrades, and online races over
//! WebSockets. Shares its rules, tables and network protocol with the C#
//! port in ../csharp, so both versions play the same and can race together.

// a release build on Windows opens no console window next to the game
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod ai;
mod app;
mod audio;
mod cars;
mod gfx;
mod hud;
mod input;
mod maps;
mod net;
mod physics;
mod profile;
mod race;
mod referee;
mod replay;
mod parity;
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
        platform: miniquad::conf::Platform { swap_interval: Some(1), ..Default::default() },
        ..Default::default()
    }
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
    let mut frame = 0u32;
    loop {
        app.frame();
        opaque.apply();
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
