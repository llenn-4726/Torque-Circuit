//! Race HUD: position, laps and times, standings, minimap, speedometer,
//! countdown and short messages.
//! Port twin: ../csharp/Hud.cs.

use crate::cars::{all_specs, paint};
use crate::gfx::{fmt_time, panel, text, text_center, text_right, with_alpha};
use crate::race::{gear_and_rpm, Driver, Mode, Race, RaceEvent};
use crate::world::map_accent;
use macroquad::prelude::*;
use std::f32::consts::PI;

const GOLD: Color = Color::new(1.0, 0.82, 0.25, 1.0);
const GREEN: Color = Color::new(0.4, 1.0, 0.55, 1.0);
const RED: Color = Color::new(1.0, 0.3, 0.25, 1.0);

struct Popup {
    text: String,
    color: Color,
    age: f32,
}

pub struct Hud {
    popups: Vec<Popup>,
    go_timer: f32,
    /// training: highest speed reached (km/h)
    top_speed: f32,
}

/// "1er", "2e", "3e"...
pub fn ordinal(n: usize) -> String {
    if n == 1 { "1er".into() } else { format!("{n}e") }
}

impl Hud {
    pub fn new() -> Hud {
        Hud { popups: Vec::new(), go_timer: 0.0, top_speed: 0.0 }
    }

    fn popup(&mut self, text: impl Into<String>, color: Color) {
        self.popups.push(Popup { text: text.into(), color, age: 0.0 });
        if self.popups.len() > 3 {
            self.popups.remove(0);
        }
    }

    /// Turns race events into messages; `record` is true when the lap beat the saved record.
    pub fn on_events(&mut self, race: &Race, dt: f32, record: bool) {
        for p in &mut self.popups {
            p.age += dt;
        }
        self.popups.retain(|p| p.age < 2.2);
        self.go_timer += dt;
        let Some(me) = race.player else { return };
        self.top_speed = self.top_speed.max(race.entrants[me].car.speed() * 3.6);
        for ev in &race.events {
            match ev {
                RaceEvent::Go => self.go_timer = 0.0,
                RaceEvent::Lap { entrant, time, best } if *entrant == me => {
                    let e = &race.entrants[me];
                    if record {
                        self.popup(format!("RECORD DU TOUR  {}", fmt_time(*time)), Color::new(1.0, 0.4, 0.9, 1.0));
                    } else if *best {
                        self.popup(format!("MEILLEUR TOUR  {}", fmt_time(*time)), GREEN);
                    } else {
                        self.popup(format!("TOUR  {}", fmt_time(*time)), WHITE);
                    }
                    if e.finish_time.is_none() && e.laps_done + 1 == race.laps && race.laps > 1 {
                        self.popup("DERNIER TOUR", GOLD);
                    }
                }
                RaceEvent::Finish { entrant, .. } if *entrant == me => {
                    if race.mode == Mode::TimeTrial {
                        self.popup("SESSION TERMINÉE", GOLD);
                    } else {
                        self.popup(format!("ARRIVÉE : {}", ordinal(race.position_of(me))), GOLD);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn draw(&self, race: &Race, record: Option<f32>, show_fps: bool) {
        let (w, h) = (screen_width(), screen_height());
        let s = (h / 900.0).clamp(0.7, 1.6);
        let Some(me) = race.player else { return };
        let e = &race.entrants[me];
        let accent = map_accent(race.world.map);

        let pw = 300.0 * s;
        if race.mode == Mode::Training {
            self.draw_training(race, me, accent, s, pw);
            self.draw_minimap(race, w - 250.0 * s, 16.0 * s, 234.0 * s);
            self.draw_speedometer(race, w - 160.0 * s, h - 150.0 * s, 125.0 * s);
            if e.wrong_way {
                text_center("SENS INVERSE", w * 0.5, h * 0.6, 46.0 * s, RED);
            } else if e.off_road && e.car.speed() > 3.0 && !race.world.map.barriers {
                text_center("HORS PISTE", w * 0.5, h * 0.6, 36.0 * s, GOLD);
            }
            text(&format!("Échap : menu   {} : caméra ({})   {} : replacer", race.key_hints.0, crate::race::CAMERA_NAMES[race.cam_mode], race.key_hints.1), 18.0 * s, h - 16.0 * s, 16.0 * s, with_alpha(WHITE, 0.55));
            if show_fps {
                text_right(&format!("{} i/s", get_fps()), w - 18.0 * s, h - 290.0 * s, 18.0 * s, with_alpha(WHITE, 0.6));
            }
            return;
        }

        // --- top left: position, lap, times
        panel(16.0 * s, 16.0 * s, pw, 170.0 * s, 0.55);
        let x = 30.0 * s;
        if race.mode == Mode::TimeTrial {
            text("CONTRE-LA-MONTRE", x, 50.0 * s, 24.0 * s, accent);
        } else {
            let pos = race.position_of(me);
            text(&ordinal(pos), x, 72.0 * s, 56.0 * s, if pos == 1 { GOLD } else { WHITE });
            text(&format!("/ {}", race.entrants.len()), x + 95.0 * s, 70.0 * s, 26.0 * s, LIGHTGRAY);
        }
        let lap = (e.laps_done + 1).min(race.laps);
        text_right(&format!("TOUR {lap}/{}", race.laps), 16.0 * s + pw - 14.0 * s, 50.0 * s, 24.0 * s, WHITE);
        let now = if race.clock < 0.0 { 0.0 } else if let Some(t) = e.finish_time { t - e.lap_start.min(t) } else { race.clock - e.lap_start };
        let rows = [
            ("TEMPS", fmt_time(if let Some(t) = e.finish_time { t } else { race.clock.max(0.0) }), WHITE),
            ("TOUR", fmt_time(now), WHITE),
            ("MEILLEUR", e.best_lap.map_or("-:--.---".into(), fmt_time), GREEN),
            ("RECORD", record.map_or("-:--.---".into(), fmt_time), Color::new(1.0, 0.55, 0.9, 1.0)),
        ];
        for (k, (label, value, c)) in rows.iter().enumerate() {
            let y = (102.0 + k as f32 * 22.0) * s;
            text(label, x, y, 18.0 * s, with_alpha(*c, 0.75));
            text_right(value, 16.0 * s + pw - 14.0 * s, y, 20.0 * s, *c);
        }

        // --- left: standings
        if race.mode != Mode::TimeTrial {
            let order = race.standings();
            let row_h = 26.0 * s;
            let top = 200.0 * s;
            panel(16.0 * s, top, pw, row_h * order.len() as f32 + 14.0 * s, 0.45);
            for (k, &i) in order.iter().enumerate() {
                let en = &race.entrants[i];
                let y = top + 7.0 * s + row_h * (k as f32 + 0.75);
                let mine = i == me;
                if mine {
                    draw_rectangle(16.0 * s, y - row_h * 0.75, pw, row_h, with_alpha(accent, 0.25));
                }
                let (r, g, b) = paint(en.setup.paint);
                draw_rectangle(26.0 * s, y - 14.0 * s, 6.0 * s, 16.0 * s, Color::from_rgba(r, g, b, 255));
                text(&format!("{}", k + 1), 40.0 * s, y, 18.0 * s, if k == 0 { GOLD } else { WHITE });
                let name = if en.setup.driver == Driver::Remote { format!("{} ⇄", en.setup.name) } else { en.setup.name.clone() };
                text(&name, 66.0 * s, y, 18.0 * s, if mine { WHITE } else { LIGHTGRAY });
                let right = 16.0 * s + pw - 12.0 * s;
                if let Some(t) = en.finish_time {
                    if t < f32::MAX {
                        text_right(&fmt_time(t), right, y, 16.0 * s, GREEN);
                    }
                } else {
                    text_right(all_specs()[en.setup.car].name, right, y, 15.0 * s, with_alpha(LIGHTGRAY, 0.7));
                }
            }
        }

        self.draw_minimap(race, w - 250.0 * s, 16.0 * s, 234.0 * s);
        self.draw_speedometer(race, w - 160.0 * s, h - 150.0 * s, 125.0 * s);

        // --- countdown and GO
        if race.clock < 0.0 {
            let c = (-race.clock).ceil() as i32;
            if c <= 3 {
                let f = -race.clock - (c - 1) as f32;
                text_center(&c.to_string(), w * 0.5, h * 0.36, (90.0 + 50.0 * f) * s, with_alpha(WHITE, f.clamp(0.3, 1.0)));
            } else {
                text_center("PRÊT ?", w * 0.5, h * 0.36, 60.0 * s, WHITE);
            }
        } else if self.go_timer < 1.2 && race.clock < 2.0 {
            let a = 1.0 - self.go_timer / 1.2;
            text_center("GO !", w * 0.5, h * 0.36, (110.0 + 40.0 * self.go_timer) * s, with_alpha(GREEN, a));
        }

        // --- messages
        for (i, p) in self.popups.iter().enumerate() {
            let a = (1.0 - p.age / 2.2).clamp(0.0, 1.0) * (p.age * 6.0).min(1.0);
            text_center(&p.text, w * 0.5, h * 0.27 + i as f32 * 42.0 * s - p.age * 18.0 * s, 34.0 * s, with_alpha(p.color, a));
        }
        if e.finish_time.is_none() && race.clock > 0.0 {
            if e.wrong_way {
                text_center("SENS INVERSE", w * 0.5, h * 0.6, 46.0 * s, RED);
            } else if e.off_road && e.car.speed() > 3.0 && !race.world.map.barriers {
                text_center("HORS PISTE", w * 0.5, h * 0.6, 36.0 * s, GOLD);
            }
        }
        if let Some(t) = e.finish_time {
            if race.mode != Mode::TimeTrial {
                let msg = format!("ARRIVÉE  {}  ·  {}", ordinal(race.position_of(me)), fmt_time(t));
                text_center(&msg, w * 0.5, h * 0.2, 44.0 * s, GOLD);
                text_center("Les autres pilotes terminent...  (Entrée : résultats)", w * 0.5, h * 0.2 + 36.0 * s, 20.0 * s, LIGHTGRAY);
            }
        }

        text(&format!("Échap : pause   {} : caméra ({})   {} : replacer", race.key_hints.0, crate::race::CAMERA_NAMES[race.cam_mode], race.key_hints.1), 18.0 * s, h - 16.0 * s, 16.0 * s, with_alpha(WHITE, 0.55));
        if show_fps {
            text_right(&format!("{} i/s", get_fps()), w - 18.0 * s, h - 290.0 * s, 18.0 * s, with_alpha(WHITE, 0.6));
        }
    }

    /// Training: no clock, only what helps to feel the car.
    fn draw_training(&self, race: &Race, me: usize, accent: Color, s: f32, pw: f32) {
        let e = &race.entrants[me];
        panel(16.0 * s, 16.0 * s, pw, 170.0 * s, 0.55);
        let x = 30.0 * s;
        text("ENTRAÎNEMENT", x, 50.0 * s, 24.0 * s, accent);
        let rows = [
            ("VITESSE", format!("{:.0} km/h", e.car.speed() * 3.6)),
            ("VITESSE MAX", format!("{:.0} km/h", self.top_speed)),
            ("DÉRIVE", format!("{:.0}°", if e.car.speed() > 3.0 { e.car.slip_angle().abs().to_degrees() } else { 0.0 })),
            ("ACCÉL. LATÉRALE", format!("{:.2} g", e.car.accel_lat.abs() / 9.81)),
        ];
        for (k, (label, value)) in rows.iter().enumerate() {
            let y = (102.0 + k as f32 * 22.0) * s;
            text(label, x, y, 18.0 * s, with_alpha(WHITE, 0.75));
            text_right(value, 16.0 * s + pw - 14.0 * s, y, 20.0 * s, WHITE);
        }
    }

    /// Map seen from above, matching the world (x to the right, z down the screen flipped).
    fn draw_minimap(&self, race: &Race, x0: f32, y0: f32, size: f32) {
        panel(x0, y0, size, size, 0.5);
        let world = &race.world;
        let span = world.max - world.min;
        let sc = (size - 28.0) / span.x.max(span.y);
        let off = vec2((size - span.x * sc) * 0.5, (size - span.y * sc) * 0.5);
        // world -x is screen right with this camera convention, as in the race view
        let map = |p: Vec2| vec2(x0 + off.x + (world.max.x - p.x) * sc, y0 + off.y + (world.max.y - p.y) * sc);
        let n = world.track.len();
        let road_w = (world.track.width * sc).clamp(3.0, 8.0);
        for i in 0..n {
            let a = map(world.track.center[i]);
            let b = map(world.track.center[(i + 1) % n]);
            draw_line(a.x, a.y, b.x, b.y, road_w + 2.0, Color::new(0.0, 0.0, 0.0, 0.6));
        }
        for i in 0..n {
            let a = map(world.track.center[i]);
            let b = map(world.track.center[(i + 1) % n]);
            draw_line(a.x, a.y, b.x, b.y, road_w, Color::new(0.85, 0.86, 0.9, 0.95));
        }
        let s0 = map(world.track.center[0]);
        let s1 = map(world.track.lateral(0, world.track.width * 0.5));
        let s2 = map(world.track.lateral(0, -world.track.width * 0.5));
        draw_line(s1.x, s1.y, s2.x, s2.y, 3.0, BLACK);
        draw_circle(s0.x, s0.y, 2.0, WHITE);
        let me = race.player;
        for (i, e) in race.entrants.iter().enumerate().rev() {
            let (r, g, b) = paint(e.setup.paint);
            let c = map(e.car.pos);
            let mine = Some(i) == me;
            let rad = if mine { 6.5 } else { 4.5 };
            draw_circle(c.x, c.y, rad + 1.5, if mine { WHITE } else { BLACK });
            draw_circle(c.x, c.y, rad, Color::from_rgba(r, g, b, 255));
        }
    }

    /// Round gauge: needle, speed in digits, gear, rev bar.
    fn draw_speedometer(&self, race: &Race, cx: f32, cy: f32, r: f32) {
        let Some(me) = race.player else { return };
        let e = &race.entrants[me];
        let kmh = e.car.speed() * 3.6;
        let max = ((e.top_kmh * 1.1) / 20.0).ceil() * 20.0;
        draw_circle(cx, cy, r + 10.0, Color::new(0.02, 0.03, 0.06, 0.6));
        draw_circle_lines(cx, cy, r + 10.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.15));
        // dial from 225° (0) to -45° (max), clockwise
        let angle = |v: f32| PI * 1.25 - (v / max).clamp(0.0, 1.0) * PI * 1.5;
        let ticks = (max / 20.0) as usize;
        for k in 0..=ticks {
            let a = angle(k as f32 * 20.0);
            let (s, c) = a.sin_cos();
            let major = k % 2 == 0;
            let r0 = if major { r * 0.80 } else { r * 0.87 };
            draw_line(cx + c * r0, cy - s * r0, cx + c * r * 0.95, cy - s * r * 0.95, if major { 3.0 } else { 1.5 }, Color::new(1.0, 1.0, 1.0, 0.8));
            if major {
                let label = format!("{}", k * 20);
                let lr = r * 0.66;
                text_center(&label, cx + c * lr, cy - s * lr + 6.0, r * 0.13, with_alpha(WHITE, 0.75));
            }
        }
        // red zone near the top speed
        let (gear, rpm) = gear_and_rpm(kmh, e.top_kmh, e.car.wheelspin);
        let a = angle(kmh);
        let (s, c) = a.sin_cos();
        draw_line(cx, cy, cx + c * r * 0.9, cy - s * r * 0.9, 4.0, RED);
        draw_circle(cx, cy, r * 0.09, Color::new(0.15, 0.15, 0.18, 1.0));
        text_center(&format!("{:.0}", kmh), cx, cy + r * 0.5, r * 0.36, WHITE);
        text_center("km/h", cx, cy + r * 0.68, r * 0.13, LIGHTGRAY);
        let (vx, _) = e.car.local_velocity();
        let g = if vx < -0.5 { "R".to_string() } else { gear.to_string() };
        text_center(&g, cx + r * 0.55, cy + r * 0.12, r * 0.3, GOLD);
        // rev bar under the dial
        let bw = r * 1.6;
        let bx = cx - bw * 0.5;
        let by = cy + r + 20.0;
        draw_rectangle(bx, by, bw, 8.0, Color::new(1.0, 1.0, 1.0, 0.15));
        draw_rectangle(bx, by, bw * rpm, 8.0, if rpm > 0.9 { RED } else { GOLD });
    }
}
