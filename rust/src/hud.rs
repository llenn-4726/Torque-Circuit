//! Race HUD: position, laps and times, sectors and live gap to the best lap,
//! standings, braking hint, weather, minimap, speedometer, countdown and
//! short messages; on a rally stage the stage clock, the medal times, the
//! splits and the co-driver's pace notes.

use crate::cars::{all_specs, body_rgb};
use crate::gfx::{fmt_time, panel, text, text_center, text_right, with_alpha};
use crate::race::{gear_and_rpm, Driver, Mode, Race, RaceEvent, SECTORS, WEATHERS};
use crate::stage::{medal, note, MEDALS, PENALTY};
use crate::world::map_accent;
use macroquad::prelude::*;
use std::f32::consts::PI;

const GOLD: Color = Color::new(1.0, 0.82, 0.25, 1.0);
const GREEN: Color = Color::new(0.4, 1.0, 0.55, 1.0);
const RED: Color = Color::new(1.0, 0.3, 0.25, 1.0);
/// Best sector of the session.
const PURPLE: Color = Color::new(0.78, 0.45, 1.0, 1.0);
/// The stage medals: bronze, silver, gold.
pub const MEDAL_COLORS: [Color; 3] = [Color::new(0.85, 0.52, 0.26, 1.0), Color::new(0.8, 0.83, 0.88, 1.0), Color::new(1.0, 0.82, 0.25, 1.0)];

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

/// What the results show of a rally stage.
pub struct StageResult {
    /// the stage time, penalties included (None: not finished)
    pub time: Option<f32>,
    /// 0 none, 1 bronze, 2 silver, 3 gold
    pub medal: usize,
    /// bronze, silver and gold times
    pub targets: Option<[f32; 3]>,
    /// seconds of penalty
    pub penalty: f32,
    /// the time is the new record of the stage
    pub record: bool,
    /// length of the stage (m)
    pub metres: f32,
}

/// "1er", "2e", "3e"...
pub fn ordinal(n: usize) -> String {
    if n == 1 { "1er".into() } else { format!("{n}e") }
}

/// The same before "place" (feminine): "1re", "2e"...
pub fn ordinal_place(n: usize) -> String {
    if n == 1 { "1re".into() } else { format!("{n}e") }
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
                RaceEvent::Lap { entrant, time, .. } if *entrant == me && race.mode == Mode::Stage => {
                    if record {
                        self.popup(format!("RECORD DE LA SPÉCIALE  {}", fmt_time(*time)), Color::new(1.0, 0.4, 0.9, 1.0));
                    }
                }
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
                // the split times of a stage, against the reference run
                RaceEvent::Split { sector, delta } => {
                    let e = &race.entrants[me];
                    match delta {
                        Some(d) => self.popup(format!("INTER {}  {}{:.2}", sector + 1, if *d <= 0.0 { "−" } else { "+" }, d.abs()), if *d <= 0.0 { GREEN } else { RED }),
                        None => self.popup(format!("INTER {}  {}", sector + 1, fmt_time(race.clock - e.lap_start)), WHITE),
                    }
                }
                RaceEvent::Penalty(p) => self.popup(format!("REPLACEMENT  +{p:.0} s"), RED),
                RaceEvent::Finish { entrant, time } if *entrant == me => {
                    if race.mode == Mode::Stage {
                        match race.targets.map_or(0, |t| medal(*time, &t)) {
                            0 => self.popup("ARRIVÉE", GOLD),
                            m => self.popup(format!("MÉDAILLE {}", MEDALS[m - 1].to_uppercase()), MEDAL_COLORS[m - 1]),
                        }
                    } else if race.mode == Mode::TimeTrial {
                        self.popup("SESSION TERMINÉE", GOLD);
                    } else {
                        self.popup(format!("ARRIVÉE : {}", ordinal(race.position_of(me))), GOLD);
                    }
                }
                _ => {}
            }
        }
    }

    /// The end-of-race film: black bars that close in, the finish card, the
    /// standings as they come in, and how to go on.
    pub fn draw_film(&self, race: &Race, t: f32) {
        let s = (screen_height() / 900.0).max(0.5);
        let (w, h) = (screen_width(), screen_height());
        let bars = (t / 0.8).min(1.0) * 0.11 * h;
        draw_rectangle(0.0, 0.0, w, bars, BLACK);
        draw_rectangle(0.0, h - bars, w, bars, BLACK);
        let Some(p) = race.player else { return };
        let e = &race.entrants[p];
        let order = race.standings();
        let position = order.iter().position(|&i| i == p).unwrap_or(0) + 1;
        // the card slides in from the left
        let a = ((t - 0.4) / 0.6).clamp(0.0, 1.0);
        let x = 60.0 * s - (1.0 - a) * 420.0 * s;
        let y = h * 0.6;
        panel(x, y, 380.0 * s, 150.0 * s, 0.75 * a);
        let colour = if position == 1 { GOLD } else { WHITE };
        let title = match race.mode {
            Mode::TimeTrial => "SESSION TERMINÉE".to_string(),
            Mode::Stage => "SPÉCIALE TERMINÉE".to_string(),
            _ if position == 1 => "VICTOIRE !".to_string(),
            _ => format!("{position}E PLACE"),
        };
        text(&title, x + 22.0 * s, y + 48.0 * s, 38.0 * s, with_alpha(colour, a));
        if race.mode == Mode::Stage {
            // alone on the road: the time and the medal, no standings
            let time = e.finish_time.filter(|t| *t < f32::MAX);
            text(&format!("Temps  {}", time.map_or("—".into(), fmt_time)), x + 22.0 * s, y + 86.0 * s, 22.0 * s, with_alpha(WHITE, a));
            let m = match (time, race.targets) {
                (Some(t), Some(g)) => medal(t, &g),
                _ => 0,
            };
            if m > 0 {
                text(&format!("Médaille {}", MEDALS[m - 1].to_lowercase()), x + 22.0 * s, y + 116.0 * s, 20.0 * s, with_alpha(MEDAL_COLORS[m - 1], a));
            } else if race.penalty > 0.0 {
                text(&format!("Pénalités  +{:.0} s", race.penalty), x + 22.0 * s, y + 116.0 * s, 20.0 * s, with_alpha(RED, a));
            }
            if t > 1.0 {
                let blink = 0.55 + 0.45 * (t * 3.0).sin().abs();
                text_center("Entrée : résultats", w * 0.5, h - bars * 0.45, 20.0 * s, with_alpha(WHITE, blink));
            }
            return;
        }
        if let Some(total) = e.finish_time.filter(|t| *t < f32::MAX) {
            text(&format!("Temps  {}", fmt_time(total)), x + 22.0 * s, y + 86.0 * s, 22.0 * s, with_alpha(WHITE, a));
        }
        if let Some(best) = e.best_lap {
            text(&format!("Meilleur tour  {}", fmt_time(best)), x + 22.0 * s, y + 116.0 * s, 20.0 * s, with_alpha(GREEN, a));
        }
        // the others as they cross the line
        let done: Vec<usize> = order.iter().copied().filter(|&i| race.entrants[i].finish_time.is_some_and(|t| t < f32::MAX)).collect();
        let rx = w - 360.0 * s;
        for (k, &i) in done.iter().enumerate().take(6) {
            let en = &race.entrants[i];
            let yy = h * 0.15 + 30.0 + k as f32 * 30.0 * s;
            let (r, g, b) = body_rgb(en.setup.paint, &en.setup.livery);
            draw_rectangle(rx, yy - 18.0 * s, 6.0 * s, 22.0 * s, Color::from_rgba(r, g, b, (255.0 * a) as u8));
            let c = if i == p { GOLD } else { WHITE };
            text(&format!("{}  {}", k + 1, en.setup.name), rx + 16.0 * s, yy, 19.0 * s, with_alpha(c, a));
            text_right(&en.finish_time.map(fmt_time).unwrap_or_default(), w - 40.0 * s, yy, 18.0 * s, with_alpha(LIGHTGRAY, a));
        }
        if t > 1.0 {
            let blink = 0.55 + 0.45 * (t * 3.0).sin().abs();
            text_center("Entrée : résultats", w * 0.5, h - bars * 0.45, 20.0 * s, with_alpha(WHITE, blink));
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
            self.draw_weather(race, w - 250.0 * s, 262.0 * s, 234.0 * s);
            self.draw_speedometer(race, w - 160.0 * s, h - 150.0 * s, 125.0 * s);
            if race.opts.markers {
                self.draw_corner_hint(race, w * 0.5, h - 130.0 * s, s);
            }
            if e.wrong_way {
                text_center("SENS INVERSE", w * 0.5, h * 0.6, 46.0 * s, RED);
            } else if e.off_road && e.car.speed() > 3.0 && !race.world.map.barriers {
                text_center("HORS PISTE", w * 0.5, h * 0.6, 36.0 * s, GOLD);
            }
            text(&format!("Échap : menu   {} : caméra ({})   {} : replacer", race.key_hints.0, crate::race::CAMERA_NAMES[race.cam_mode], race.key_hints.1), 18.0 * s, h - 16.0 * s, 16.0 * s, with_alpha(WHITE, 0.55));
            if show_fps {
                let (shown, all) = race.world.drawn.get();
            text_right(&format!("{} i/s · {shown}/{all} blocs", get_fps()), w - 18.0 * s, h - 290.0 * s, 18.0 * s, with_alpha(WHITE, 0.6));
            }
            return;
        }

        if race.mode == Mode::Stage {
            self.draw_stage(race, me, accent, s, pw, record);
        } else {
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
            let timed = race.opts.minutes > 0;
            let lap_label = if timed { format!("TOUR {}", e.laps_done + 1) } else { format!("TOUR {}/{}", (e.laps_done + 1).min(race.laps), race.laps) };
            text_right(&lap_label, 16.0 * s + pw - 14.0 * s, 50.0 * s, 24.0 * s, WHITE);
            let now = if race.clock < 0.0 { 0.0 } else if let Some(t) = e.finish_time { t - e.lap_start.min(t) } else { race.clock - e.lap_start };
            // a timed race shows the time left, then "last lap" once the flag is out
            let clock_row = if timed && e.finish_time.is_none() {
                let left = race.opts.minutes as f32 * 60.0 - race.clock.max(0.0);
                if left > 0.0 { ("RESTE", fmt_time(left), WHITE) } else { ("DERNIER TOUR", "--".into(), GOLD) }
            } else {
                ("TEMPS", fmt_time(if let Some(t) = e.finish_time { t } else { race.clock.max(0.0) }), WHITE)
            };
            let rows = [
                clock_row,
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
                    let (r, g, b) = body_rgb(en.setup.paint, &en.setup.livery);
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

        }

        self.draw_minimap(race, w - 250.0 * s, 16.0 * s, 234.0 * s);
        self.draw_weather(race, w - 250.0 * s, 262.0 * s, 234.0 * s);
        self.draw_speedometer(race, w - 160.0 * s, h - 150.0 * s, 125.0 * s);
        self.draw_sectors(race, w * 0.5, 16.0 * s, s);
        let stage = race.mode == Mode::Stage;
        if stage && e.finish_time.is_none() && race.started() {
            self.draw_pace_notes(race, w * 0.5, h - 130.0 * s, s);
        }
        if race.opts.markers && e.finish_time.is_none() && race.started() {
            // on a stage the pace notes take the place of the braking hint
            self.draw_corner_hint(race, w * 0.5, h - if stage { 210.0 } else { 130.0 } * s, s);
        }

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
        if let (Some(t), true) = (e.finish_time, race.mode == Mode::Stage) {
            text_center(&format!("ARRIVÉE  ·  {}", fmt_time(t)), w * 0.5, h * 0.2, 44.0 * s, GOLD);
            text_center("Entrée : résultats", w * 0.5, h * 0.2 + 36.0 * s, 20.0 * s, LIGHTGRAY);
        } else if let Some(t) = e.finish_time {
            if race.mode != Mode::TimeTrial {
                let msg = format!("ARRIVÉE  {}  ·  {}", ordinal(race.position_of(me)), fmt_time(t));
                text_center(&msg, w * 0.5, h * 0.2, 44.0 * s, GOLD);
                text_center("Les autres pilotes terminent...  (Entrée : résultats)", w * 0.5, h * 0.2 + 36.0 * s, 20.0 * s, LIGHTGRAY);
            }
        }

        text(&format!("Échap : pause   {} : caméra ({})   {} : replacer", race.key_hints.0, crate::race::CAMERA_NAMES[race.cam_mode], race.key_hints.1), 18.0 * s, h - 16.0 * s, 16.0 * s, with_alpha(WHITE, 0.55));
        if show_fps {
            let (shown, all) = race.world.drawn.get();
            text_right(&format!("{} i/s · {shown}/{all} blocs", get_fps()), w - 18.0 * s, h - 290.0 * s, 18.0 * s, with_alpha(WHITE, 0.6));
        }
    }

    /// Rally stage: the stage clock (penalties included), the record and the
    /// road left (top left), and under it the medal times still within reach.
    fn draw_stage(&self, race: &Race, me: usize, accent: Color, s: f32, pw: f32, record: Option<f32>) {
        let e = &race.entrants[me];
        let track = &race.world.track;
        panel(16.0 * s, 16.0 * s, pw, 170.0 * s, 0.55);
        let (x, right) = (30.0 * s, 16.0 * s + pw - 14.0 * s);
        // the road's name under the title: a long one would run into it
        text("SPÉCIALE", x, 42.0 * s, 20.0 * s, accent);
        text_right(if track.open && race.opts.layout.reverse { "B vers A" } else { "A vers B" }, right, 42.0 * s, 15.0 * s, with_alpha(WHITE, 0.7));
        text(race.world.map.name, x, 61.0 * s, 15.0 * s, with_alpha(WHITE, 0.7));
        // the clock runs from the start line; a replacement pushes it on
        let time = match e.finish_time {
            Some(t) => t,
            None if e.started => race.clock - e.lap_start,
            None => 0.0,
        };
        text(&fmt_time(time), x, 104.0 * s, 42.0 * s, if e.finish_time.is_some() { GOLD } else { WHITE });
        let pen = if race.penalty > 0.0 { format!("+{:.0} s", race.penalty) } else { "—".into() };
        let rows = [("PÉNALITÉS", pen, if race.penalty > 0.0 { RED } else { WHITE }), ("RECORD", record.map_or("-:--.---".into(), fmt_time), Color::new(1.0, 0.55, 0.9, 1.0))];
        for (k, (label, value, c)) in rows.iter().enumerate() {
            let y = (126.0 + k as f32 * 22.0) * s;
            text(label, x, y, 16.0 * s, with_alpha(*c, 0.75));
            text_right(value, right, y, 18.0 * s, *c);
        }
        // how far along the road: start to finish
        let span = (track.finish - track.start).max(1) as f32;
        let done = if e.finish_time.is_some() { 1.0 } else if e.started { ((e.tp.index as f32 + e.tp.t - track.start as f32) / span).clamp(0.0, 1.0) } else { 0.0 };
        let (bx, by, bw) = (x, 172.0 * s, pw - 28.0 * s);
        draw_rectangle(bx, by, bw, 5.0 * s, Color::new(1.0, 1.0, 1.0, 0.15));
        draw_rectangle(bx, by, bw * done, 5.0 * s, accent);
        for k in 1..SECTORS {
            draw_rectangle(bx + bw * k as f32 / SECTORS as f32 - 1.0 * s, by - 3.0 * s, 2.0 * s, 11.0 * s, with_alpha(WHITE, 0.6));
        }
        draw_circle(bx + bw * done, by + 2.5 * s, 5.0 * s, WHITE);

        // --- the medal times: lit while still within reach, ticked once won
        let Some(targets) = race.targets else { return };
        let (top, row_h) = (200.0 * s, 30.0 * s);
        panel(16.0 * s, top, pw, row_h * 3.0 + 14.0 * s, 0.45);
        for k in (0..3).rev() {
            let y = top + 7.0 * s + row_h * ((2 - k) as f32 + 0.75);
            let won = e.finish_time.is_some_and(|t| t <= targets[k]);
            let lost = time > targets[k];
            let c = if lost { with_alpha(MEDAL_COLORS[k], 0.35) } else { MEDAL_COLORS[k] };
            draw_circle(36.0 * s, y - 6.0 * s, 8.0 * s, c);
            text(&MEDALS[k].to_uppercase(), 54.0 * s, y, 17.0 * s, if lost { with_alpha(WHITE, 0.4) } else { WHITE });
            let label = format!("{}{}", if won { "✔ " } else { "" }, fmt_time(targets[k]));
            text_right(&label, right, y, 18.0 * s, if won { GREEN } else if lost { with_alpha(WHITE, 0.35) } else { WHITE });
            if lost && !won {
                let tw = crate::gfx::text_width(&label, 18.0 * s);
                draw_line(right - tw, y - 6.0 * s, right, y - 6.0 * s, 1.5 * s, with_alpha(WHITE, 0.45));
            }
        }
    }

    /// The co-driver: the next corner graded like a pace note and how far it
    /// is, then the one that follows when it comes close behind.
    fn draw_pace_notes(&self, race: &Race, cx: f32, y: f32, s: f32) {
        let notes = race.corners_ahead(300.0, 2);
        let Some(&(dist, left, radius)) = notes.first() else { return };
        let pw = 340.0 * s;
        panel(cx - pw * 0.5, y, pw, 62.0 * s, 0.5);
        let arrow = if left { "◀" } else { "▶" };
        // tighter corners in warmer colours
        let g = crate::stage::grade(radius);
        let c = match g {
            0 | 1 => RED,
            2 | 3 => GOLD,
            _ => WHITE,
        };
        let label = if left { format!("{arrow}  {}", note(left, radius).to_uppercase()) } else { format!("{}  {arrow}", note(left, radius).to_uppercase()) };
        text(&label, cx - pw * 0.5 + 18.0 * s, y + 28.0 * s, 24.0 * s, c);
        text_right(&format!("{:.0} m", (dist / 10.0).round() * 10.0), cx + pw * 0.5 - 18.0 * s, y + 28.0 * s, 22.0 * s, WHITE);
        let then = match notes.get(1) {
            Some(&(d2, l2, r2)) if d2 - dist < 40.0 => format!("et {}", note(l2, r2).to_lowercase()),
            Some(&(d2, l2, r2)) if d2 - dist < 120.0 => format!("puis {} à {:.0} m", note(l2, r2).to_lowercase(), ((d2 - dist) / 10.0).round() * 10.0),
            _ => String::new(),
        };
        if !then.is_empty() {
            text(&then, cx - pw * 0.5 + 18.0 * s, y + 52.0 * s, 17.0 * s, with_alpha(WHITE, 0.7));
        }
    }

    /// Sector times of the lap in progress (or the last one), coloured against
    /// the reference lap, and the live gap to it.
    fn draw_sectors(&self, race: &Race, cx: f32, y: f32, s: f32) {
        let Some(me) = race.player else { return };
        let e = &race.entrants[me];
        if !e.started {
            return;
        }
        let reference = race.reference();
        let ghost = reference.map(|g| race.ghost_sectors(g));
        // just after the line the new lap has no sector yet: show the last lap's
        let fresh = race.sectors.iter().all(|t| t.is_none());
        let shown = if fresh || e.finish_time.is_some() { race.last_sectors } else { race.sectors };
        let bw = 118.0 * s;
        let x0 = cx - bw * SECTORS as f32 * 0.5;
        panel(x0, y, bw * SECTORS as f32, 52.0 * s, 0.5);
        for k in 0..SECTORS {
            let x = x0 + bw * k as f32;
            text(&format!("S{}", k + 1), x + 10.0 * s, y + 20.0 * s, 15.0 * s, with_alpha(WHITE, 0.6));
            let Some(t) = shown[k] else {
                text_right("--.---", x + bw - 10.0 * s, y + 42.0 * s, 20.0 * s, with_alpha(WHITE, 0.4));
                continue;
            };
            let best = race.best_sectors[k].is_some_and(|b| (b - t).abs() < 1e-4);
            let col = match ghost.and_then(|g| g[k]) {
                _ if best && !fresh => PURPLE,
                Some(g) if t <= g => GREEN,
                Some(_) => GOLD,
                None => WHITE,
            };
            let col = if fresh { with_alpha(col, 0.55) } else { col };
            text_right(&format!("{t:.3}"), x + bw - 10.0 * s, y + 42.0 * s, 20.0 * s, col);
        }
        if let (Some(d), Some(g)) = (race.live_delta(), reference) {
            let col = if d <= 0.0 { GREEN } else { RED };
            let what = if race.record_ghost.as_ref().is_some_and(|r| std::ptr::eq(r, g)) { "record" } else if race.mode == Mode::Stage { "meilleur temps" } else { "meilleur tour" };
            text_center(&format!("{}{:.2}", if d <= 0.0 { "−" } else { "+" }, d.abs()), cx, y + 92.0 * s, 34.0 * s, col);
            text_center(&format!("écart au {what}"), cx, y + 112.0 * s, 15.0 * s, with_alpha(WHITE, 0.6));
        }
    }

    /// Next corner: distance, advised speed, and "FREINEZ" when it is time.
    fn draw_corner_hint(&self, race: &Race, cx: f32, y: f32, s: f32) {
        let Some(c) = race.corner_hint() else { return };
        let Some(me) = race.player else { return };
        let kmh = race.entrants[me].car.speed() * 3.6;
        if c.dist > 260.0 || c.dist < 0.0 {
            return;
        }
        let pw = 300.0 * s;
        panel(cx - pw * 0.5, y, pw, 62.0 * s, 0.5);
        let arrow = if c.left { "◀" } else { "▶" };
        text_center(&format!("{arrow}  {:.0} m  ·  {:.0} km/h", c.dist, c.kmh), cx, y + 26.0 * s, 22.0 * s, WHITE);
        let (msg, col) = if kmh > c.kmh + 5.0 && c.brake_in <= 0.0 {
            ("FREINEZ", RED)
        } else if kmh > c.kmh + 5.0 && c.brake_in < 40.0 {
            ("freinage dans", GOLD)
        } else {
            ("", WHITE)
        };
        if msg == "freinage dans" {
            text_center(&format!("{msg} {:.0} m", c.brake_in), cx, y + 52.0 * s, 20.0 * s, col);
        } else if !msg.is_empty() {
            text_center(msg, cx, y + 52.0 * s, 24.0 * s, col);
        }
    }

    /// Weather and how much grip the road has now, under the minimap.
    fn draw_weather(&self, race: &Race, x: f32, y: f32, w: f32) {
        let wt = &race.weather;
        if wt.kind == 0 {
            return;
        }
        let s = (screen_height() / 900.0).clamp(0.7, 1.6);
        panel(x, y, w, 70.0 * s, 0.5);
        let loose = race.world.map.road.loose > 0.5;
        let state = if wt.rain > 0.05 { "pluie" } else if wt.wet > 0.5 { "piste mouillée" } else if wt.wet > 0.1 { "piste humide" } else { "piste sèche" };
        text(&format!("{} · {state}", WEATHERS[wt.kind.min(WEATHERS.len() - 1)]), x + 12.0 * s, y + 21.0 * s, 16.0 * s, WHITE);
        let line = wt.grip(true, loose);
        let off = wt.grip(false, loose);
        text(&format!("Adhérence trajectoire : {:.0} %", line * 100.0), x + 12.0 * s, y + 42.0 * s, 14.0 * s, with_alpha(WHITE, 0.7));
        text(&format!("Adhérence ailleurs : {:.0} %", off * 100.0), x + 12.0 * s, y + 61.0 * s, 14.0 * s, with_alpha(WHITE, 0.7));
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
        let track = &world.track;
        let road_w = (track.width * sc).clamp(3.0, 8.0);
        for i in 0..track.segments() {
            let a = map(track.center[i]);
            let b = map(track.center[track.next(i)]);
            draw_line(a.x, a.y, b.x, b.y, road_w + 2.0, Color::new(0.0, 0.0, 0.0, 0.6));
        }
        for i in 0..track.segments() {
            let a = map(track.center[i]);
            let b = map(track.center[track.next(i)]);
            draw_line(a.x, a.y, b.x, b.y, road_w, Color::new(0.85, 0.86, 0.9, 0.95));
        }
        let lines = if track.open { vec![track.start, track.finish] } else { vec![0] };
        for k in lines {
            let s0 = map(track.center[k]);
            let s1 = map(track.lateral(k, track.width * 0.5));
            let s2 = map(track.lateral(k, -track.width * 0.5));
            draw_line(s1.x, s1.y, s2.x, s2.y, 3.0, BLACK);
            draw_circle(s0.x, s0.y, 2.0, WHITE);
        }
        let me = race.player;
        for (i, e) in race.entrants.iter().enumerate().rev() {
            let (r, g, b) = body_rgb(e.setup.paint, &e.setup.livery);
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
        let (gear, rpm) = e.car.gear_and_rpm().map_or_else(|| gear_and_rpm(kmh, e.top_kmh, e.car.wheelspin), |(g, r)| (g as u32, r.min(1.0)));
        let manual = e.car.gearbox.as_ref().is_some_and(|g| g.manual);
        let a = angle(kmh);
        let (s, c) = a.sin_cos();
        draw_line(cx, cy, cx + c * r * 0.9, cy - s * r * 0.9, 4.0, RED);
        draw_circle(cx, cy, r * 0.09, Color::new(0.15, 0.15, 0.18, 1.0));
        // the speed low in the dial, clear of the labels at both ends of the sweep
        text_center(&format!("{:.0}", kmh), cx, cy + r * 0.68, r * 0.3, WHITE);
        text_center("km/h", cx, cy + r * 0.84, r * 0.12, LIGHTGRAY);
        let (vx, _) = e.car.local_velocity();
        let g = if vx < -0.5 { "R".to_string() } else { gear.to_string() };
        // the gear, in the middle of the dial above the hub, clear of the
        // speed labels; it flashes red near the limiter with a manual
        // gearbox: time to shift up
        let flash = manual && rpm > 0.92 && (get_time() * 10.0) as i64 % 2 == 0;
        text_center(&g, cx, cy - r * 0.2, r * 0.3, if flash { RED } else { GOLD });
        if manual {
            text_center("M", cx + r * 0.2, cy - r * 0.2, r * 0.11, LIGHTGRAY);
        }
        // rev bar under the dial
        let bw = r * 1.6;
        let bx = cx - bw * 0.5;
        let by = cy + r + 20.0;
        draw_rectangle(bx, by, bw, 8.0, Color::new(1.0, 1.0, 1.0, 0.15));
        draw_rectangle(bx, by, bw * rpm, 8.0, if rpm > 0.9 { RED } else { GOLD });
    }
}

/// The results of a rally stage: the time and its medal, the medal times,
/// and the details of the run.
pub fn draw_stage_card(st: &StageResult, x: f32, y: f32, w: f32) {
    let s = crate::ui::scale();
    panel(x, y, w, 270.0 * s, 0.75);
    text("TEMPS DE LA SPÉCIALE", x + 24.0 * s, y + 40.0 * s, 16.0 * s, with_alpha(WHITE, 0.6));
    text(&st.time.map_or("Non terminée".into(), fmt_time), x + 24.0 * s, y + 104.0 * s, 64.0 * s, WHITE);
    if st.record {
        text("NOUVEAU RECORD", x + 24.0 * s, y + 126.0 * s, 16.0 * s, Color::new(1.0, 0.4, 0.9, 1.0));
    }
    // the medal won
    let (cx, cy, r) = (x + w - 90.0 * s, y + 82.0 * s, 50.0 * s);
    if st.medal > 0 {
        let c = MEDAL_COLORS[st.medal - 1];
        draw_circle(cx, cy, r + 4.0 * s, Color::new(0.0, 0.0, 0.0, 0.4));
        draw_circle(cx, cy, r, c);
        draw_circle_lines(cx, cy, r * 0.8, 2.0 * s, Color::new(1.0, 1.0, 1.0, 0.5));
        text_center(&MEDALS[st.medal - 1].to_uppercase(), cx, cy + 8.0 * s, 20.0 * s, Color::new(0.1, 0.08, 0.05, 1.0));
    } else {
        draw_circle_lines(cx, cy, r, 3.0 * s, with_alpha(WHITE, 0.3));
        text_center("—", cx, cy + 10.0 * s, 30.0 * s, with_alpha(WHITE, 0.4));
    }
    // the medal times
    let pw = (w - 48.0 * s) / 3.0;
    if let Some(targets) = st.targets {
        for k in 0..3 {
            let got = st.medal > k;
            let px = x + 24.0 * s + pw * k as f32;
            draw_rectangle(px, y + 138.0 * s, pw - 10.0 * s, 40.0 * s, if got { with_alpha(MEDAL_COLORS[k], 0.3) } else { Color::new(1.0, 1.0, 1.0, 0.06) });
            let label = format!("{}{}  {}", if got { "✔ " } else { "" }, MEDALS[k], fmt_time(targets[k]));
            text(&label, px + 12.0 * s, y + 164.0 * s, 18.0 * s, if got { MEDAL_COLORS[k] } else { with_alpha(WHITE, 0.5) });
        }
    }
    // the details
    let replacements = (st.penalty / PENALTY).round() as usize;
    let average = st.time.filter(|t| *t > 1.0).map_or("—".into(), |t| format!("{:.0} km/h", st.metres / t * 3.6));
    let details = [
        format!("Distance  {:.2} km", st.metres / 1000.0),
        format!("Moyenne  {average}"),
        if replacements > 0 { format!("Pénalités  +{:.0} s", st.penalty) } else { "Sans pénalité".into() },
    ];
    for (k, l) in details.iter().enumerate() {
        text(l, x + 24.0 * s + pw * k as f32, y + 216.0 * s, 18.0 * s, if k == 2 && replacements > 0 { RED } else { WHITE });
    }
    let more = if replacements > 0 { format!("{replacements} replacement{} sur la route, {PENALTY:.0} s chacun", if replacements > 1 { "s" } else { "" }) } else { "Aucun replacement sur la route".into() };
    text(&more, x + 24.0 * s, y + 248.0 * s, 17.0 * s, with_alpha(WHITE, 0.65));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::Handling;
    use crate::physics::Input;
    use crate::race::{EntrantSetup, RaceOptions, RaceSetup};

    /// A replacement on a stage shows its penalty, the frame after.
    #[test]
    fn a_replacement_shows_its_penalty() {
        let me = EntrantSetup { name: "Moi".into(), car: 0, paint: 0, livery: Default::default(), levels: [0; crate::cars::PART_COUNT], driver: Driver::Player, skill: 0.95, net_id: 0, tune: 0, style: 0 };
        let setup = RaceSetup { map: crate::maps::MAP_COUNT, laps: 1, mode: Mode::Stage, entrants: vec![me], handling: Handling::default(), quality: 0, opts: RaceOptions::default(), ghost: None };
        let mut race = Race::new(&setup);
        let mut hud = Hud::new();
        let throttle = Input { throttle: 1.0, ..Default::default() };
        while !race.entrants[0].started {
            race.update(1.0 / 60.0, throttle);
        }
        race.respawn(0);
        race.update(1.0 / 60.0, Input::default());
        hud.on_events(&race, 1.0 / 60.0, false);
        let texts: Vec<&str> = hud.popups.iter().map(|p| p.text.as_str()).collect();
        assert!(texts.iter().any(|t| t.starts_with("REPLACEMENT")), "popups: {texts:?}");
    }
}
