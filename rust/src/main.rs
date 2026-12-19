//! Torque Circuit (Rust / macroquad): a rally and circuit racing game with
//! AI opponents, a garage with upgrades, long stages with hills, and online
//! races over WebSockets.

// a release build on Windows opens no console window next to the game
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod ai;
mod app;
mod audio;
mod bench;
mod carmesh;
mod cars;
mod stage;
mod gfx;
mod gpu;
mod hud;
mod input;
mod maps;
mod models;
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

/// Pictures of the car models in the studio, from six angles (the last two at night).
async fn model_pictures(prefix: &str, opaque: &gfx::OpaqueAlpha) {
    use std::f32::consts::PI;
    let only: Option<usize> = std::env::var("TORQUE_MODELS_CAR").ok().and_then(|v| v.parse().ok());
    let design: usize = std::env::var("TORQUE_MODELS_DESIGN").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let views: [(&str, f32, f32, f32, bool, bool); 6] = [
        ("avant", 0.62, 0.2, 6.2, false, false),
        ("cote", PI * 0.5, 0.06, 6.6, false, false),
        ("arriere", PI * 1.22, 0.22, 6.2, false, false),
        ("dessus", -0.5, 0.75, 6.8, false, false),
        ("nuit-avant", -0.55, 0.14, 6.4, true, false),
        ("nuit-arriere", PI * 0.85, 0.16, 6.4, true, true),
    ];
    let mut batch = gfx::Batch::new(gfx::Light::studio());
    for car in 0..cars::CAR_COUNT {
        if only.is_some_and(|o| o != car) {
            continue;
        }
        let spec = &cars::all_specs()[car];
        // TORQUE_MODELS_PARTS=wing,kit,tyres,calipers
        let parts: Vec<usize> = std::env::var("TORQUE_MODELS_PARTS").unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect();
        let part = |i: usize| parts.get(i).copied().unwrap_or(0);
        let mut livery = cars::Livery { design, number: 7, wing: part(0), kit: part(1), tyres: part(2), calipers: part(3), ..Default::default() };
        // TORQUE_MODELS_LIVERY={"bonnet":1,"finish":3,...}: any livery (JSON), over the one above
        if let Some(l) = std::env::var("TORQUE_MODELS_LIVERY").ok().and_then(|j| serde_json::from_str::<cars::Livery>(&j).map_err(|e| eprintln!("TORQUE_MODELS_LIVERY : {e}")).ok()) {
            livery = cars::Livery { number: if l.number == 0 { 7 } else { l.number }, ..l };
        }
        for (name, yaw, pitch, dist, night, braking) in views {
            ui::draw_showroom(&mut batch, car, spec.default_paint, &livery, yaw, pitch, dist, night, braking);
            opaque.apply();
            let file = format!("{prefix}{}-{name}.png", spec.name.replace(' ', "_"));
            get_screen_data().export_png(&file);
            next_frame().await;
        }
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
        // the script counts frames: 60 of them make a second of the game
        app.fixed_dt = Some(1.0 / 60.0);
    }
    // TORQUE_MODELS=/some/prefix: every car from several angles, saved as
    // pictures (TORQUE_MODELS_CAR=index for one car, TORQUE_MODELS_DESIGN=n,
    // TORQUE_MODELS_PARTS=wing,kit,tyres,calipers, TORQUE_MODELS_LIVERY=json)
    if let Ok(prefix) = std::env::var("TORQUE_MODELS") {
        model_pictures(&prefix, &opaque).await;
        gpu::shutdown();
        return;
    }
    let mut bench = bench_seconds().map(bench::Bench::new);
    // TORQUE_SHOT_FROM=n: the tour starts at frame n (the scenes before it are skipped)
    let mut frame = std::env::var("TORQUE_SHOT_FROM").ok().and_then(|f| f.parse::<u32>().ok()).filter(|_| shot.is_some()).unwrap_or(0);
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
    drop(app);
    gpu::shutdown();
}
