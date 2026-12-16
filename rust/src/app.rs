//! The game's screens and how they lead to each other: main menu over a demo
//! race, solo setup, garage, settings, online (host / join / lobby), the race
//! itself with its pause menu, and the results with the prize money.
//! Port twin: ../csharp/App.cs.

use crate::ai::AiDriver;
use crate::audio::{Audio, Sfx};
use crate::cars::{all_specs, build_params, measure, Handling, Levels, Stats, MAX_LEVEL, PAINTS, PAINT_NAMES, PART_COUNT, PART_EFFECTS, PART_NAMES, PART_PRICES};
use crate::gfx::{fmt_money, fmt_time, panel, text, text_center, text_right, with_alpha, Batch, Billboards, Light};
use crate::hud::{ordinal, Hud};
use crate::input::{Controls, Nav};
use crate::maps::all_maps;
use crate::net::{lan_ip, Client, Host, Msg, Net, NetEvent, PlayerInfo, PORT};
use crate::physics::Input;
use crate::profile::{clean_name, Profile};
use crate::race::{gear_and_rpm, race_prize, Driver, EntrantSetup, Mode, NetState, Race, RaceEvent, RaceSetup};
use crate::ui::{wrap, draw_map_preview, draw_stats, draw_turntable, hint, scale, shade_left, title, toast, Action, Menu, Row, ACCENT, DIM};
use macroquad::prelude::*;
use std::collections::HashMap;

/// (name, AI skill, AI parts level, prize factor). Normal is about as fast as a
/// good player in a stock car; Difficile needs upgrades (see balance_report in ai.rs).
pub const DIFFICULTIES: [(&str, f32, usize, f32); 3] = [("Facile", 0.86, 0, 0.7), ("Normal", 0.93, 0, 1.0), ("Difficile", 0.985, 2, 1.4)];
/// Windows asks before letting other computers reach a game that hosts.
const WINDOWS_FIREWALL: &str = "Windows : autorisez le jeu dans le pare-feu, ou lancez autoriser-pare-feu.bat";
const AI_NAMES: [&str; 5] = ["Marco", "Yuki", "Sofia", "Kofi", "Lena"];
const QUALITY: [&str; 3] = ["Basse", "Moyenne", "Haute"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Main,
    Solo,
    Garage,
    Settings,
    Multi,
    Lobby,
    Race,
    Results,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Name,
    Host,
}

/// Choices of the solo setup screen, kept between races.
struct SoloSetup {
    mode: Mode,
    map: usize,
    opponents: usize,
    difficulty: usize,
    laps: usize,
}

/// Results of the last race, as shown on the results screen.
struct ResultRow {
    name: String,
    car: usize,
    paint: usize,
    time: Option<f32>,
    best: Option<f32>,
    mine: bool,
}

struct Outcome {
    rows: Vec<ResultRow>,
    position: usize,
    prize: u32,
    lines: Vec<String>,
}

pub struct App {
    profile: Profile,
    audio: Audio,
    controls: Controls,
    screen: Screen,
    menu: Menu,
    batch: Batch,
    glows: Billboards,
    sprite: Texture2D,
    hud: Hud,
    demo: Race,
    demo_map: usize,
    race: Option<Race>,
    paused: bool,
    pause_menu: Menu,
    solo: SoloSetup,
    garage_car: usize,
    garage_cursor: [usize; PART_COUNT],
    stats_cache: HashMap<(usize, Levels), Stats>,
    editing: Option<Field>,
    net: Option<Net>,
    lobby_players: Vec<PlayerInfo>,
    lobby_map: usize,
    lobby_laps: usize,
    send_timer: f32,
    finish_wait: f32,
    outcome: Option<Outcome>,
    lap_record: bool,
    message: (String, f32),
    turn: f32,
    lan_ip: Option<String>,
    /// screenshot / demo mode: the AI drives the player's car
    pub autopilot: Option<AiDriver>,
    pub quit: bool,
    /// message the player must acknowledge (a broken save found at start-up)
    alert: Option<String>,
}

fn demo_setup(map: usize, quality: usize) -> RaceSetup {
    RaceSetup {
        map,
        laps: 99,
        mode: Mode::Race,
        entrants: (0..6)
            .map(|k| EntrantSetup { name: AI_NAMES[k % 5].into(), car: k % 3, paint: [0, 4, 3, 1, 2, 8][k], levels: [1; PART_COUNT], driver: Driver::Ai, skill: 0.9 + 0.015 * k as f32, net_id: 0 })
            .collect(),
        handling: Handling::default(),
        quality,
    }
}

impl App {
    pub fn new(profile: Profile, alert: Option<String>) -> App {
        let audio = Audio::new();
        let s = &profile.settings;
        audio.set_volumes(s.master_volume, s.engine_volume, s.effects_volume);
        let demo = Race::new(&demo_setup(0, s.quality));
        let car = profile.car;
        App {
            audio,
            controls: Controls::new(),
            screen: Screen::Main,
            menu: Menu::new(),
            batch: Batch::new(Light::studio()),
            glows: Billboards::new(),
            sprite: crate::gfx::soft_sprite(),
            hud: Hud::new(),
            demo,
            demo_map: 0,
            race: None,
            paused: false,
            pause_menu: Menu::new(),
            solo: SoloSetup { mode: Mode::Race, map: 0, opponents: 5, difficulty: 1, laps: 3 },
            garage_car: car,
            garage_cursor: profile.garage[car].equipped,
            stats_cache: HashMap::new(),
            editing: None,
            net: None,
            lobby_players: Vec::new(),
            lobby_map: 0,
            lobby_laps: 3,
            send_timer: 0.0,
            finish_wait: 0.0,
            outcome: None,
            lap_record: false,
            message: (String::new(), 99.0),
            turn: 0.6,
            lan_ip: lan_ip(),
            autopilot: None,
            quit: false,
            alert,
            profile,
        }
    }

    /// Saves the profile; a failure is shown instead of being lost.
    fn save(&mut self) {
        if let Err(e) = self.profile.save() {
            self.say(format!("Sauvegarde impossible : {e}"));
        }
    }

    fn say(&mut self, msg: impl Into<String>) {
        self.message = (msg.into(), 0.0);
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.menu = Menu::new();
        self.editing = None;
    }

    fn stats(&mut self, car: usize, levels: Levels) -> Stats {
        *self.stats_cache.entry((car, levels)).or_insert_with(|| measure(&build_params(&all_specs()[car], &levels, Handling::default())))
    }

    // ================================================================ frame

    pub fn frame(&mut self) {
        let dt = get_frame_time().min(0.1);
        self.controls.poll(self.profile.settings.deadzone);
        self.message.1 += dt;
        self.turn += dt * 0.35;
        if is_key_pressed(KeyCode::F11) {
            self.profile.settings.fullscreen = !self.profile.settings.fullscreen;
            set_fullscreen(self.profile.settings.fullscreen);
            self.save();
        }
        self.poll_net(dt);

        let nav = if self.editing.is_some() || self.alert.is_some() { Nav::default() } else { self.controls.nav() };
        if self.editing.is_some() {
            self.edit_text();
        }
        if nav.up || nav.down || nav.left || nav.right || nav.ok {
            self.audio.play(Sfx::Click);
        }

        match self.screen {
            Screen::Race => self.race_frame(dt),
            Screen::Garage => {
                draw_turntable(&mut self.batch, self.garage_car, self.profile.garage[self.garage_car].color, self.turn, false);
                self.garage(nav);
            }
            _ => {
                self.update_demo(dt);
                self.demo.draw(&mut self.batch, &mut self.glows, &self.sprite);
                shade_left(screen_width() * 0.75);
                match self.screen {
                    Screen::Main => self.main_menu(nav),
                    Screen::Solo => self.solo_menu(nav),
                    Screen::Settings => self.settings(nav),
                    Screen::Multi => self.multi(nav),
                    Screen::Lobby => self.lobby(nav),
                    Screen::Results => self.results(nav),
                    _ => {}
                }
            }
        }
        if self.screen != Screen::Race {
            self.audio.set_car(false, 0.0, 0.0, 0.0);
        }
        toast(&self.message.0, self.message.1);
        self.alert_box();
    }

    /// The alert on top of everything; Entrée, Échap or a click closes it.
    fn alert_box(&mut self) {
        let Some(msg) = &self.alert else { return };
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.6));
        let bw = (760.0 * s).min(w - 40.0);
        let lines = wrap(msg, 20.0 * s, bw - 60.0 * s);
        let bh = 150.0 * s + lines.len() as f32 * 28.0 * s;
        let (x, y) = ((w - bw) * 0.5, (h - bh) * 0.5);
        panel(x, y, bw, bh, 0.95);
        draw_rectangle(x, y, bw, 4.0 * s, ACCENT);
        text("Attention", x + 30.0 * s, y + 52.0 * s, 30.0 * s, WHITE);
        for (k, l) in lines.iter().enumerate() {
            text(l, x + 30.0 * s, y + 96.0 * s + k as f32 * 28.0 * s, 20.0 * s, DIM);
        }
        text_center("OK  (Entrée)", w * 0.5, y + bh - 26.0 * s, 20.0 * s, ACCENT);
        let n = self.controls.nav();
        if n.ok || n.back || is_mouse_button_pressed(MouseButton::Left) {
            self.alert = None;
        }
    }

    fn update_demo(&mut self, dt: f32) {
        self.demo.update(dt, Input::default());
        if self.demo.clock > 80.0 {
            self.demo_map = (self.demo_map + 1) % 3;
            self.demo = Race::new(&demo_setup(self.demo_map, self.profile.settings.quality));
            self.demo.clock = 0.0;
        }
    }

    fn money_corner(&self) {
        let s = scale();
        let w = screen_width();
        panel(w - 260.0 * s, 20.0 * s, 240.0 * s, 56.0 * s, 0.7);
        text_right(&fmt_money(self.profile.money), w - 36.0 * s, 58.0 * s, 28.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
    }

    // ================================================================ menus

    fn main_menu(&mut self, nav: Nav) {
        let s = scale();
        text("TORQUE", 60.0 * s, 150.0 * s, 96.0 * s, WHITE);
        text("CIRCUIT", 60.0 * s, 238.0 * s, 96.0 * s, ACCENT);
        text("Course automobile · solo, IA et en ligne", 64.0 * s, 276.0 * s, 20.0 * s, DIM);
        self.money_corner();
        let rows = vec![Row::button("Solo"), Row::button("Multijoueur"), Row::button("Garage"), Row::button("Paramètres"), Row::button("Quitter")];
        let car = &all_specs()[self.profile.car];
        if let Some((i, a)) = self.menu.run(&rows, 60.0 * s, 330.0 * s, 420.0 * s, nav) {
            match (i, a) {
                (0, Action::Activate) => self.go(Screen::Solo),
                (1, Action::Activate) => self.go(Screen::Multi),
                (2, Action::Activate) => {
                    self.garage_car = self.profile.car;
                    self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                    self.go(Screen::Garage);
                }
                (3, Action::Activate) => self.go(Screen::Settings),
                (4, Action::Activate) => self.quit = true,
                _ => {}
            }
        }
        text(&format!("Voiture : {}  ·  {}", car.name, car.class), 60.0 * s, 610.0 * s, 20.0 * s, WHITE);
        hint("Flèches / ZQSD / manette : naviguer   ·   Entrée : valider   ·   Échap : retour   ·   F11 : plein écran");
    }

    fn solo_menu(&mut self, nav: Nav) {
        let s = scale();
        title("Solo", "Course contre l'IA ou contre-la-montre");
        self.money_corner();
        let tt = self.solo.mode == Mode::TimeTrial;
        let car = self.profile.car;
        let rows = vec![
            Row::value("Mode", if tt { "Contre-la-montre" } else { "Course contre l'IA" }),
            Row::value("Circuit", all_maps()[self.solo.map].name),
            Row::value("Voiture", all_specs()[car].name),
            Row::value("Adversaires", self.solo.opponents.to_string()).disabled(tt),
            Row::value("Difficulté", DIFFICULTIES[self.solo.difficulty].0).disabled(tt),
            Row::value("Tours", self.solo.laps.to_string()),
            Row::button("Lancer la course"),
            Row::button("Retour"),
        ];
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 520.0 * s, nav);
        let w = screen_width();
        let pw = (w - 700.0 * s).clamp(300.0 * s, 620.0 * s);
        let record = self.profile.record(self.solo.map, car);
        draw_map_preview(self.solo.map, w - pw - 40.0 * s, 110.0 * s, pw, 460.0 * s, record);
        let st = self.stats(car, self.profile.garage[car].equipped);
        panel(w - pw - 40.0 * s, 590.0 * s, pw, 240.0 * s, 0.7);
        text(&format!("{} · {}", all_specs()[car].name, all_specs()[car].class), w - pw - 20.0 * s, 624.0 * s, 20.0 * s, WHITE);
        draw_stats(&st, None, w - pw - 20.0 * s, 636.0 * s, pw - 40.0 * s);
        if !tt {
            let prize = race_prize(1, DIFFICULTIES[self.solo.difficulty].3, self.solo.laps);
            text(&format!("Victoire : {}", fmt_money(prize)), 60.0 * s, 580.0 * s, 20.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        } else {
            text(&format!("Récompense : {} + 500 $ si record", fmt_money(300 + 50 * self.solo.laps as u32)), 60.0 * s, 580.0 * s, 20.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        }
        let Some((i, a)) = action else { return };
        let d = match a {
            Action::Adjust(d) => d,
            _ => 0,
        };
        match (i, a) {
            (_, Action::Back) | (7, Action::Activate) => self.go(Screen::Main),
            (0, _) => self.solo.mode = if tt { Mode::Race } else { Mode::TimeTrial },
            (1, _) => self.solo.map = (self.solo.map as i32 + d).rem_euclid(3) as usize,
            (2, _) => {
                self.profile.car = (car as i32 + d).rem_euclid(3) as usize;
                self.save();
            }
            (3, _) => self.solo.opponents = (self.solo.opponents as i32 + d).clamp(1, 5) as usize,
            (4, _) => self.solo.difficulty = (self.solo.difficulty as i32 + d).clamp(0, 2) as usize,
            (5, _) => self.solo.laps = (self.solo.laps as i32 + d).clamp(1, 10) as usize,
            (6, Action::Activate) => self.start_solo(),
            _ => {}
        }
    }

    fn garage(&mut self, nav: Nav) {
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        let car = self.garage_car;
        let spec = &all_specs()[car];
        title("Garage", "Améliorations et peinture");
        self.money_corner();
        text(spec.name, 60.0 * s, h - 150.0 * s, 44.0 * s, WHITE);
        text(spec.class, 60.0 * s, h - 118.0 * s, 22.0 * s, ACCENT);
        text(spec.description, 60.0 * s, h - 88.0 * s, 18.0 * s, DIM);
        if self.profile.car == car {
            text("✔ Voiture de course", 60.0 * s, h - 60.0 * s, 18.0 * s, Color::new(0.4, 1.0, 0.55, 1.0));
        }

        let save = self.profile.garage[car].clone();
        let mut rows = vec![Row::value("Voiture", spec.name)];
        for p in 0..PART_COUNT {
            let c = self.garage_cursor[p];
            let state = if c == save.equipped[p] {
                if c == 0 { "Série".to_string() } else { format!("Niv. {c} monté") }
            } else if c <= save.levels[p] {
                format!("Niv. {c} : monter")
            } else if c == save.levels[p] + 1 {
                format!("Niv. {c} : {}", fmt_money(PART_PRICES[p][c - 1]))
            } else {
                format!("Niv. {c} : bloqué")
            };
            rows.push(Row::value(PART_NAMES[p], state));
        }
        rows.push(Row::value("Peinture", PAINT_NAMES[save.color]));
        rows.push(Row::button(if self.profile.car == car { "Retour" } else { "Choisir cette voiture" }));
        rows.push(Row::button("Retour").disabled(self.profile.car == car));

        let px = w - 660.0 * s;
        // Entrée on a part buys or fits the level under the cursor
        let mut nav = nav;
        if nav.ok && (1..=PART_COUNT).contains(&self.menu.sel) {
            self.apply_part(self.menu.sel - 1);
            nav.ok = false;
        }
        let action = self.menu.run(&rows, px, 170.0 * s, 620.0 * s, nav);
        // level pips next to each part
        for p in 0..PART_COUNT {
            let ry = 170.0 * s + (p + 1) as f32 * 46.0 * s;
            for l in 1..=MAX_LEVEL {
                let x = px + 282.0 * s + l as f32 * 22.0 * s;
                let c = if l <= save.equipped[p] {
                    ACCENT
                } else if l <= save.levels[p] {
                    Color::new(1.0, 1.0, 1.0, 0.7)
                } else {
                    Color::new(1.0, 1.0, 1.0, 0.15)
                };
                draw_rectangle(x, ry + 15.0 * s, 16.0 * s, 12.0 * s, c);
                if l == self.garage_cursor[p] && l != save.equipped[p] {
                    draw_rectangle_lines(x - 2.0, ry + 13.0 * s, 16.0 * s + 4.0, 12.0 * s + 4.0, 2.0, WHITE);
                }
            }
        }
        let sel = self.menu.sel;
        if (1..=PART_COUNT).contains(&sel) {
            text(PART_EFFECTS[sel - 1], px + 20.0 * s, 170.0 * s + rows.len() as f32 * 46.0 * s + 16.0 * s, 18.0 * s, DIM);
        }
        // swatches
        let sy = 170.0 * s + 6.0 * 46.0 * s;
        for (k, (r, g, b)) in PAINTS.iter().enumerate() {
            let x = px + 230.0 * s + k as f32 * 20.0 * s;
            if k == save.color {
                draw_rectangle(x - 2.0, sy + 6.0 * s, 18.0 * s + 4.0, 30.0 * s + 4.0, WHITE);
            }
            draw_rectangle(x, sy + 8.0 * s, 18.0 * s, 30.0 * s, Color::from_rgba(*r, *g, *b, 255));
        }

        // stats with the selected change previewed
        let st = self.stats(car, save.equipped);
        let mut preview = save.equipped;
        if (1..=PART_COUNT).contains(&sel) {
            preview[sel - 1] = self.garage_cursor[sel - 1];
        }
        let pv = if preview != save.equipped { Some(self.stats(car, preview)) } else { None };
        let sy = 170.0 * s + rows.len() as f32 * 46.0 * s + 30.0 * s;
        panel(px, sy, 620.0 * s, 226.0 * s, 0.7);
        draw_stats(&st, pv.as_ref(), px + 20.0 * s, sy + 4.0 * s, 580.0 * s);
        hint("Gauche / droite : choisir un niveau ou une couleur   ·   Entrée : acheter / monter   ·   Échap : retour");

        let Some((i, a)) = action else { return };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        match (i, a) {
            (_, Action::Back) => {
                self.save();
                self.go(Screen::Main);
            }
            (0, _) => {
                self.garage_car = (car as i32 + d).rem_euclid(3) as usize;
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
            }
            (p @ 1..=5, Action::Adjust(d)) => {
                // a click on the price side of a changed part buys or fits it
                if is_mouse_button_pressed(MouseButton::Left) && d == 1 && self.garage_cursor[p - 1] != save.equipped[p - 1] {
                    self.apply_part(p - 1);
                } else {
                    self.garage_cursor[p - 1] = (self.garage_cursor[p - 1] as i32 + d).clamp(0, MAX_LEVEL as i32) as usize;
                }
            }
            (6, _) => {
                let g = &mut self.profile.garage[car];
                g.color = (g.color as i32 + d).rem_euclid(PAINTS.len() as i32) as usize;
                self.save();
            }
            (7, Action::Activate) => {
                if self.profile.car == car {
                    self.save();
                    self.go(Screen::Main);
                } else {
                    self.profile.car = car;
                    self.save();
                    self.say(format!("{} sera votre voiture de course", spec.name));
                }
            }
            (8, Action::Activate) => {
                self.save();
                self.go(Screen::Main);
            }
            _ => {}
        }
    }

    /// Buys or fits the level under the cursor of part `p`.
    fn apply_part(&mut self, p: usize) {
        let car = self.garage_car;
        let c = self.garage_cursor[p];
        let g = &mut self.profile.garage[car];
        if c <= g.levels[p] {
            g.equipped[p] = c;
            self.save();
            self.say(if c == 0 { format!("{} : pièce d'origine remontée", PART_NAMES[p]) } else { format!("{} niv. {c} monté", PART_NAMES[p]) });
        } else if c == g.levels[p] + 1 {
            let price = PART_PRICES[p][c - 1];
            if self.profile.money >= price {
                self.profile.money -= price;
                let g = &mut self.profile.garage[car];
                g.levels[p] = c;
                g.equipped[p] = c;
                self.save();
                self.audio.play(Sfx::Cash);
                self.say(format!("{} niv. {c} acheté : -{}", PART_NAMES[p], fmt_money(price)));
            } else {
                self.say(format!("Pas assez d'argent : il manque {}", fmt_money(price - self.profile.money)));
            }
        } else {
            let next = g.levels[p] + 1;
            self.say(format!("Achetez d'abord le niveau {next}"));
        }
    }

    fn settings(&mut self, nav: Nav) {
        let s = scale();
        title("Paramètres", "Son, graphismes et commandes");
        let st = &self.profile.settings;
        let pct = |v: f32| format!("{:.0} %", v * 100.0);
        let name = if self.editing == Some(Field::Name) { format!("{}_", self.profile.name) } else { self.profile.name.clone() };
        let rows = vec![
            Row::value("Volume général", pct(st.master_volume)),
            Row::value("Volume moteur", pct(st.engine_volume)),
            Row::value("Volume effets", pct(st.effects_volume)),
            Row::value("Qualité graphique", QUALITY[st.quality]),
            Row::value("Plein écran", if st.fullscreen { "Oui" } else { "Non" }),
            Row::value("Afficher les i/s", if st.show_fps { "Oui" } else { "Non" }),
            Row::value("Direction à haute vitesse", match (st.steer_sensitivity * 4.0).round() as i32 { 0 => "Très douce", 1 => "Douce", 2 => "Normale", 3 => "Vive", _ => "Très vive" }),
            Row::value("Aide au contre-braquage", pct(st.assist)),
            Row::value("Zone morte manette", pct(st.deadzone)),
            Row::button(format!("Nom du pilote : {name}")),
            Row::button("Retour"),
        ];
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 620.0 * s, nav);
        let help = [
            "Direction : à quel point elle reste vive à haute vitesse (progressive).",
            "Aide : contre-braque un peu pour vous quand l'arrière glisse.",
            "Commandes : Z/W/↑ accélérer, S/↓ freiner et reculer, Q/A/D/←/→ tourner,",
            "Espace frein à main, C caméra, R replacer la voiture, Échap pause.",
            "Manette : gâchettes RT/LT, stick gauche, A frein à main, Y caméra.",
        ];
        for (k, l) in help.iter().enumerate() {
            text(l, 60.0 * s, 720.0 * s + k as f32 * 24.0 * s, 17.0 * s, DIM);
        }
        let Some((i, a)) = action else { return };
        let d = if let Action::Adjust(d) = a { d as f32 } else { 0.0 };
        let st = &mut self.profile.settings;
        match (i, a) {
            (_, Action::Back) | (10, Action::Activate) => {
                self.save();
                self.go(Screen::Main);
                return;
            }
            (0, _) => st.master_volume = (st.master_volume + d * 0.1).clamp(0.0, 1.0),
            (1, _) => st.engine_volume = (st.engine_volume + d * 0.1).clamp(0.0, 1.0),
            (2, _) => st.effects_volume = (st.effects_volume + d * 0.1).clamp(0.0, 1.0),
            (3, _) => {
                st.quality = (st.quality as i32 + d as i32).clamp(0, 2) as usize;
                self.demo = Race::new(&demo_setup(self.demo_map, st.quality));
                self.demo.clock = 0.0;
            }
            (4, _) => {
                st.fullscreen = !st.fullscreen;
                set_fullscreen(st.fullscreen);
            }
            (5, _) => st.show_fps = !st.show_fps,
            (6, _) => st.steer_sensitivity = (st.steer_sensitivity + d * 0.25).clamp(0.0, 1.0),
            (7, _) => st.assist = (st.assist + d * 0.25).clamp(0.0, 1.0),
            (8, _) => st.deadzone = (st.deadzone + d * 0.02).clamp(0.0, 0.4),
            (9, Action::Activate) => self.editing = Some(Field::Name),
            _ => {}
        }
        let st = &self.profile.settings;
        self.audio.set_volumes(st.master_volume, st.engine_volume, st.effects_volume);
        self.save();
    }

    fn edit_text(&mut self) {
        let field = self.editing.unwrap();
        let target = match field {
            Field::Name => &mut self.profile.name,
            Field::Host => &mut self.profile.last_host,
        };
        while let Some(c) = get_char_pressed() {
            if !c.is_control() && target.chars().count() < if field == Field::Name { 16 } else { 60 } {
                target.push(c);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            target.pop();
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) || is_key_pressed(KeyCode::Escape) || is_mouse_button_pressed(MouseButton::Left) {
            if field == Field::Name {
                self.profile.name = clean_name(&self.profile.name);
            } else {
                self.profile.last_host = self.profile.last_host.trim().to_string();
            }
            self.save();
            self.editing = None;
        }
    }

    // ================================================================ online

    fn multi(&mut self, nav: Nav) {
        let s = scale();
        title("Multijoueur", "En ligne par WebSocket : un joueur héberge, les autres rejoignent");
        let name = if self.editing == Some(Field::Name) { format!("{}_", self.profile.name) } else { self.profile.name.clone() };
        let host = if self.editing == Some(Field::Host) { format!("{}_", self.profile.last_host) } else { self.profile.last_host.clone() };
        let rows = vec![
            Row::button(format!("Nom du pilote : {name}")),
            Row::button("Héberger une partie"),
            Row::button(format!("Adresse de l'hôte : {host}")),
            Row::button("Rejoindre"),
            Row::button("Retour"),
        ];
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 620.0 * s, nav);
        let ip = self.lan_ip.clone().unwrap_or_else(|| "inconnue".into());
        let mut lines = vec![
            format!("Votre adresse sur le réseau local : {ip}   (port {PORT})"),
            "Pour jouer par Internet, l'hôte doit ouvrir ce port (TCP) sur sa box.".to_string(),
            format!("Voiture : {} (changez-la au garage)", all_specs()[self.profile.car].name),
            "Jusqu'à 6 joueurs ; les versions Rust et C# du jeu peuvent jouer ensemble.".to_string(),
        ];
        if cfg!(windows) {
            lines.push(WINDOWS_FIREWALL.to_string());
        }
        for (k, l) in lines.iter().enumerate() {
            text(l, 60.0 * s, 460.0 * s + k as f32 * 28.0 * s, 19.0 * s, if k == 0 { WHITE } else { DIM });
        }
        let Some((i, a)) = action else { return };
        match (i, a) {
            (_, Action::Back) | (4, Action::Activate) => self.go(Screen::Main),
            (0, Action::Activate) => self.editing = Some(Field::Name),
            (2, Action::Activate) => self.editing = Some(Field::Host),
            (1, Action::Activate) => {
                let me = PlayerInfo { id: 0, name: self.profile.name.clone(), car: self.profile.car, color: self.profile.garage[self.profile.car].color };
                match Host::start(me, self.lobby_map, self.lobby_laps, PORT) {
                    Ok(h) => {
                        self.lobby_players = h.players();
                        self.net = Some(Net::Host(h));
                        self.go(Screen::Lobby);
                    }
                    Err(e) => self.say(format!("Impossible d'héberger : {e}")),
                }
            }
            (3, Action::Activate) => {
                let car = self.profile.car;
                match Client::connect(&self.profile.last_host, &self.profile.name, car, self.profile.garage[car].color) {
                    Ok(c) => {
                        self.save();
                        self.lobby_players.clear();
                        self.net = Some(Net::Client(c));
                        self.go(Screen::Lobby);
                    }
                    Err(e) => self.say(e),
                }
            }
            _ => {}
        }
    }

    fn leave_online(&mut self, why: Option<String>) {
        self.net = None;
        self.race = None;
        self.paused = false;
        self.go(Screen::Multi);
        if let Some(w) = why {
            self.say(w);
        }
    }

    fn lobby(&mut self, nav: Nav) {
        let s = scale();
        let is_host = matches!(self.net, Some(Net::Host(_)));
        title("Salon en ligne", if is_host { "Vous hébergez : choisissez le circuit puis lancez" } else { "En attente du lancement par l'hôte" });
        let rows = if is_host {
            vec![
                Row::value("Circuit", all_maps()[self.lobby_map].name),
                Row::value("Tours", self.lobby_laps.to_string()),
                Row::button("Lancer la course"),
                Row::button("Fermer la partie"),
            ]
        } else {
            vec![Row::button("Quitter le salon")]
        };
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 520.0 * s, nav);
        // players
        let top = 400.0 * s;
        panel(60.0 * s, top, 520.0 * s, 40.0 * s + 34.0 * s * self.lobby_players.len().max(1) as f32, 0.7);
        text(&format!("Joueurs ({}/6)", self.lobby_players.len()), 80.0 * s, top + 30.0 * s, 20.0 * s, ACCENT);
        for (k, p) in self.lobby_players.iter().enumerate() {
            let y = top + 64.0 * s + k as f32 * 34.0 * s;
            let (r, g, b) = PAINTS[p.color % PAINTS.len()];
            draw_rectangle(80.0 * s, y - 16.0 * s, 8.0 * s, 20.0 * s, Color::from_rgba(r, g, b, 255));
            let me = self.net.as_ref().and_then(|n| n.my_id()) == Some(p.id);
            text(&format!("{}{}", p.name, if p.id == 0 { "  (hôte)" } else { "" }), 100.0 * s, y, 19.0 * s, if me { WHITE } else { DIM });
            text_right(all_specs()[p.car.min(2)].name, 560.0 * s, y, 17.0 * s, DIM);
        }
        if self.lobby_players.is_empty() {
            text("Connexion...", 80.0 * s, top + 64.0 * s, 19.0 * s, DIM);
        }
        let w = screen_width();
        let pw = (w - 700.0 * s).clamp(300.0 * s, 620.0 * s);
        draw_map_preview(self.lobby_map, w - pw - 40.0 * s, 110.0 * s, pw, 460.0 * s, self.profile.record(self.lobby_map, self.profile.car));
        if is_host {
            let ip = self.lan_ip.clone().unwrap_or_else(|| "?".into());
            text(&format!("Les autres joueurs rejoignent avec l'adresse : {ip}"), 60.0 * s, 370.0 * s, 19.0 * s, WHITE);
            if cfg!(windows) {
                text(WINDOWS_FIREWALL, 60.0 * s, 398.0 * s, 17.0 * s, DIM);
            }
        }
        let Some((i, a)) = action else { return };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        if a == Action::Back {
            self.leave_online(None);
            return;
        }
        if !is_host {
            if (i, a) == (0, Action::Activate) {
                self.leave_online(None);
            }
            return;
        }
        match (i, a) {
            (0, _) => self.lobby_map = (self.lobby_map as i32 + d).rem_euclid(3) as usize,
            (1, _) => self.lobby_laps = (self.lobby_laps as i32 + d).clamp(1, 10) as usize,
            (2, Action::Activate) => {
                let mut players = None;
                if let Some(Net::Host(h)) = &mut self.net {
                    h.map = self.lobby_map;
                    h.laps = self.lobby_laps;
                    h.start_race();
                    players = Some(h.players());
                }
                if let Some(players) = players {
                    self.start_online(players, self.lobby_map, self.lobby_laps);
                }
                return;
            }
            (3, Action::Activate) => {
                self.leave_online(None);
                return;
            }
            _ => {}
        }
        if let Some(Net::Host(h)) = &mut self.net {
            h.map = self.lobby_map;
            h.laps = self.lobby_laps;
            h.send_lobby();
            self.lobby_players = h.players();
        }
    }

    fn poll_net(&mut self, dt: f32) {
        let Some(net) = self.net.as_mut() else { return };
        let events = net.poll();
        let my_id = net.my_id();
        for ev in events {
            match ev {
                NetEvent::Lobby { players, map, laps } => {
                    self.lobby_players = players;
                    if !matches!(self.net, Some(Net::Host(_))) {
                        self.lobby_map = map;
                        self.lobby_laps = laps;
                    }
                }
                NetEvent::Joined(id) => {
                    if Some(id) == my_id && !matches!(self.net, Some(Net::Host(_))) {
                        self.say("Connecté au salon");
                    }
                }
                NetEvent::Start { players, map, laps } => {
                    if self.screen == Screen::Lobby || self.screen == Screen::Results {
                        self.lobby_map = map;
                        self.lobby_laps = laps;
                        self.start_online(players, map, laps);
                    }
                }
                NetEvent::State(Msg::State { id, x, z, h, vx, vz, yaw, steer, cp, brake, slide }) => {
                    if let Some(r) = self.race.as_mut() {
                        r.apply_remote(id, NetState { pos: vec2(x, z), vel: vec2(vx, vz), heading: h, yaw_rate: yaw, steer, braking: brake, slide, progress: cp, age: 0.0 });
                    }
                }
                NetEvent::State(_) => {}
                NetEvent::Finish { id, time } => {
                    if let Some(r) = self.race.as_mut() {
                        r.confirm_finish(id, time);
                    }
                }
                NetEvent::Left(id) => {
                    if let Some(r) = self.race.as_mut() {
                        r.remote_left(id);
                    }
                    self.lobby_players.retain(|p| p.id != id);
                }
                NetEvent::Rejected(reason) => {
                    self.leave_online(Some(format!("Refusé par l'hôte : {reason}")));
                    return;
                }
                NetEvent::Disconnected(reason) => {
                    self.leave_online(Some(format!("Déconnecté : {reason}")));
                    return;
                }
            }
        }
        // send our car 20 times a second
        if let (Some(net), Some(race)) = (self.net.as_ref(), self.race.as_ref()) {
            self.send_timer += dt;
            if self.send_timer >= 0.05 {
                self.send_timer = 0.0;
                if let (Some(id), Some(st)) = (net.my_id(), race.local_state()) {
                    net.send(&Msg::State { id, x: st.pos.x, z: st.pos.y, h: st.heading, vx: st.vel.x, vz: st.vel.y, yaw: st.yaw_rate, steer: st.steer, cp: st.progress, brake: st.braking, slide: st.slide });
                }
            }
        }
    }

    // ================================================================ race

    fn me(&self, driver: Driver) -> EntrantSetup {
        let car = self.profile.car;
        EntrantSetup {
            name: self.profile.name.clone(),
            car,
            paint: self.profile.garage[car].color,
            levels: self.profile.garage[car].equipped,
            driver,
            skill: 0.95,
            net_id: self.net.as_ref().and_then(|n| n.my_id()).unwrap_or(0),
        }
    }

    fn start_solo(&mut self) {
        let mut entrants = Vec::new();
        let tt = self.solo.mode == Mode::TimeTrial;
        let me = self.me(Driver::Player);
        let my_paint = me.paint;
        if !tt {
            let (_, skill, level, _) = DIFFICULTIES[self.solo.difficulty];
            let mut paints = (0..PAINTS.len()).filter(|&p| p != my_paint);
            for k in 0..self.solo.opponents {
                entrants.push(EntrantSetup {
                    name: AI_NAMES[k].into(),
                    car: (self.profile.car + 1 + k) % 3,
                    paint: paints.next().unwrap_or(k),
                    levels: [level; PART_COUNT],
                    driver: Driver::Ai,
                    skill: skill - 0.012 * (k % 3) as f32,
                    net_id: 0,
                });
            }
        }
        // the player starts at the back of the grid
        entrants.push(me);
        let setup = RaceSetup { map: self.solo.map, laps: self.solo.laps, mode: self.solo.mode, entrants, handling: self.profile.settings.handling(), quality: self.profile.settings.quality };
        self.begin(Race::new(&setup));
    }

    fn start_online(&mut self, players: Vec<PlayerInfo>, map: usize, laps: usize) {
        let my_id = self.net.as_ref().and_then(|n| n.my_id());
        let entrants = players
            .iter()
            .map(|p| {
                if Some(p.id) == my_id {
                    self.me(Driver::Player)
                } else {
                    EntrantSetup { name: p.name.clone(), car: p.car.min(2), paint: p.color % PAINTS.len(), levels: [0; PART_COUNT], driver: Driver::Remote, skill: 0.0, net_id: p.id }
                }
            })
            .collect();
        let setup = RaceSetup { map, laps, mode: Mode::Online, entrants, handling: self.profile.settings.handling(), quality: self.profile.settings.quality };
        self.begin(Race::new(&setup));
    }

    fn begin(&mut self, race: Race) {
        self.race = Some(race);
        self.hud = Hud::new();
        self.paused = false;
        self.finish_wait = 0.0;
        self.outcome = None;
        self.go(Screen::Race);
    }

    fn race_frame(&mut self, dt: f32) {
        let keys = self.controls.race_keys();
        let online = self.net.is_some();
        let Some(race) = self.race.as_mut() else {
            self.go(Screen::Main);
            return;
        };
        if keys.pause {
            self.paused = !self.paused;
            self.pause_menu = Menu::new();
        }
        if !self.paused {
            if keys.camera {
                race.cam_mode = (race.cam_mode + 1) % crate::race::CAMERA_NAMES.len();
            }
            if keys.respawn && race.started() {
                if let Some(p) = race.player {
                    race.respawn(p);
                }
            }
        }
        let mut input = if self.paused { Input { brake: 1.0, ..Default::default() } } else { self.controls.drive() };
        if let (Some(ai), Some(p)) = (self.autopilot.as_mut(), race.player) {
            let e = &race.entrants[p];
            let grip = crate::ai::road_grip(&e.car.params, race.world.map.road);
            input = ai.drive(&race.world.track, &e.car, &e.tp, grip, &[], dt);
        }
        // offline races stop while paused; online the world keeps going
        if !self.paused || online {
            race.update(dt, input);
        } else {
            race.events.clear();
        }

        // records, sounds, network finish
        let mut record = false;
        let map = race.world.map;
        let map_index = all_maps().iter().position(|m| std::ptr::eq(m, map)).unwrap_or(0);
        let me = race.player;
        for ev in race.events.clone() {
            match ev {
                RaceEvent::Light(_) => self.audio.play(Sfx::Beep { high: false }),
                RaceEvent::Go => self.audio.play(Sfx::Beep { high: true }),
                RaceEvent::Hit(s) => self.audio.play(Sfx::Hit(s)),
                RaceEvent::Lap { entrant, time, .. } if Some(entrant) == me && self.autopilot.is_none() => {
                    let car = race.entrants[entrant].setup.car;
                    if self.profile.offer_record(map_index, car, time) {
                        record = true;
                        self.lap_record = true;
                        if let Err(e) = self.profile.save() {
                            self.message = (format!("Sauvegarde impossible : {e}"), 0.0);
                        }
                    }
                }
                RaceEvent::Finish { entrant, time } if Some(entrant) == me => {
                    self.audio.play(Sfx::Cash);
                    if let Some(net) = &self.net {
                        if let Some(id) = net.my_id() {
                            net.send(&Msg::Finish { id, time });
                        }
                    }
                }
                _ => {}
            }
        }
        self.hud.on_events(race, dt, record);

        // engine sound of the player's car
        if let Some(p) = race.player {
            let e = &race.entrants[p];
            let (_, rpm) = gear_and_rpm(e.car.speed() * 3.6, e.top_kmh, e.car.wheelspin);
            let skid = (((e.car.rear_slide - 1.5) / 5.0).clamp(0.0, 1.0) + e.car.wheelspin.min(1.0) * 0.6).min(1.0);
            let skid = if e.off_road || race.world.map.road.loose > 0.5 { skid * 0.3 } else { skid };
            let idle = if race.started() { rpm } else { 0.15 + e.input.throttle * 0.3 };
            self.audio.set_car(!self.paused || online, idle, if race.started() { e.input.throttle } else { 0.2 }, skid);
        }

        race.draw(&mut self.batch, &mut self.glows, &self.sprite);
        let record_time = race.player.and_then(|p| self.profile.record(map_index, race.entrants[p].setup.car));
        self.hud.draw(race, record_time, self.profile.settings.show_fps);

        // end of the race: results when everybody is in, or on demand
        if race.player_finished() {
            self.finish_wait += dt;
            let everyone = race.all_finished();
            let timeout = self.finish_wait > if online { 30.0 } else { 45.0 };
            let skip = self.finish_wait > 1.0 && (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter));
            if (everyone && self.finish_wait > 2.5) || timeout || skip {
                self.finish_race(map_index);
                return;
            }
        }
        if self.paused {
            self.pause_overlay(online);
        }
    }

    fn pause_overlay(&mut self, online: bool) {
        let s = scale();
        draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.55));
        text_center("PAUSE", screen_width() * 0.5, 230.0 * s, 64.0 * s, WHITE);
        if online {
            text_center("En ligne, la course continue pendant la pause", screen_width() * 0.5, 268.0 * s, 18.0 * s, DIM);
        }
        let rows = vec![Row::button("Reprendre"), Row::button("Recommencer").disabled(online), Row::button(if online { "Quitter la partie" } else { "Abandonner" })];
        let nav = self.controls.nav();
        let w = 420.0 * s;
        // Échap is read by race_keys to close the pause, not as "back" here
        let nav = Nav { back: false, ..nav };
        if let Some((i, a)) = self.pause_menu.run(&rows, (screen_width() - w) * 0.5, 320.0 * s, w, nav) {
            match (i, a) {
                (0, Action::Activate) => self.paused = false,
                (1, Action::Activate) => {
                    self.paused = false;
                    if self.race.as_ref().is_some_and(|r| r.mode == Mode::TimeTrial || r.mode == Mode::Race) {
                        self.start_solo();
                    }
                }
                (2, Action::Activate) => {
                    if online {
                        self.leave_online(None);
                    } else {
                        self.race = None;
                        self.paused = false;
                        self.go(Screen::Solo);
                    }
                }
                _ => {}
            }
        }
    }

    /// Ranks everybody, pays the prize and opens the results screen.
    fn finish_race(&mut self, map_index: usize) {
        let Some(race) = self.race.take() else { return };
        let order = race.standings();
        let me = race.player.unwrap_or(0);
        let position = order.iter().position(|&i| i == me).unwrap_or(0) + 1;
        let mut lines = Vec::new();
        let prize = match race.mode {
            Mode::TimeTrial => {
                let mut p = 300 + 50 * race.laps as u32;
                lines.push(format!("Session terminée : {}", fmt_money(p)));
                if self.lap_record {
                    p += 500;
                    lines.push(format!("Nouveau record du tour : +{}", fmt_money(500)));
                }
                p
            }
            Mode::Race => {
                let p = race_prize(position, DIFFICULTIES[self.solo.difficulty].3, race.laps);
                lines.push(format!("{} place ({}) : {}", ordinal(position), DIFFICULTIES[self.solo.difficulty].0, fmt_money(p)));
                p
            }
            Mode::Online => {
                if race.entrants.len() >= 2 {
                    let p = race_prize(position, 1.0, race.laps);
                    lines.push(format!("{} place en ligne : {}", ordinal(position), fmt_money(p)));
                    p
                } else {
                    lines.push("Course en ligne seul : pas de prime".into());
                    0
                }
            }
        };
        let prize = if self.autopilot.is_some() { 0 } else { prize };
        self.profile.money += prize;
        if self.lap_record && race.mode != Mode::TimeTrial {
            lines.push("Nouveau record du tour !".into());
        }
        self.save();
        let rows = order
            .iter()
            .map(|&i| {
                let e = &race.entrants[i];
                ResultRow { name: e.setup.name.clone(), car: e.setup.car, paint: e.setup.paint, time: e.finish_time.filter(|t| *t < f32::MAX), best: e.best_lap, mine: i == me }
            })
            .collect();
        let _ = map_index;
        self.lap_record = false;
        self.outcome = Some(Outcome { rows, position, prize, lines });
        if let Some(Net::Host(h)) = &mut self.net {
            h.end_race();
        }
        self.demo.clock = self.demo.clock.min(60.0);
        self.go(Screen::Results);
    }

    fn results(&mut self, nav: Nav) {
        let s = scale();
        let online = self.net.is_some();
        let Some(o) = &self.outcome else {
            self.go(Screen::Main);
            return;
        };
        title("Résultats", &format!("Vous terminez {}", ordinal(o.position)));
        self.money_corner();
        let w = 860.0 * s;
        let x = 60.0 * s;
        let top = 180.0 * s;
        panel(x, top, w, 50.0 * s + 40.0 * s * o.rows.len() as f32, 0.75);
        let cols = [("POS", 20.0), ("PILOTE", 90.0), ("VOITURE", 360.0), ("TEMPS", 560.0), ("MEILLEUR TOUR", 700.0)];
        for (label, cx) in cols {
            text(label, x + cx * s, top + 32.0 * s, 16.0 * s, ACCENT);
        }
        for (k, r) in o.rows.iter().enumerate() {
            let y = top + 74.0 * s + k as f32 * 40.0 * s;
            if r.mine {
                draw_rectangle(x, y - 26.0 * s, w, 36.0 * s, with_alpha(ACCENT, 0.25));
            }
            let (pr, pg, pb) = PAINTS[r.paint % PAINTS.len()];
            draw_rectangle(x + 64.0 * s, y - 18.0 * s, 8.0 * s, 22.0 * s, Color::from_rgba(pr, pg, pb, 255));
            text(&ordinal(k + 1), x + 20.0 * s, y, 20.0 * s, if k == 0 { Color::new(1.0, 0.82, 0.25, 1.0) } else { WHITE });
            text(&r.name, x + 90.0 * s, y, 20.0 * s, WHITE);
            text(all_specs()[r.car].name, x + 360.0 * s, y, 18.0 * s, DIM);
            text(&r.time.map_or("—".into(), fmt_time), x + 560.0 * s, y, 19.0 * s, WHITE);
            text(&r.best.map_or("—".into(), fmt_time), x + 700.0 * s, y, 19.0 * s, DIM);
        }
        let ly = top + 80.0 * s + 40.0 * s * o.rows.len() as f32;
        for (k, l) in o.lines.iter().enumerate() {
            text(l, x, ly + 30.0 * s + k as f32 * 28.0 * s, 21.0 * s, WHITE);
        }
        text(&format!("Gain total : +{}", fmt_money(o.prize)), x, ly + 30.0 * s + o.lines.len() as f32 * 28.0 * s + 10.0 * s, 30.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        let rows = if online {
            vec![Row::button("Retour au salon"), Row::button("Quitter la partie")]
        } else {
            vec![Row::button("Continuer"), Row::button("Recommencer"), Row::button("Garage")]
        };
        let my = screen_height() - 200.0 * s;
        if let Some((i, a)) = self.menu.run(&rows, x, my, 420.0 * s, nav) {
            match (online, i, a) {
                (true, 0, Action::Activate) => self.go(Screen::Lobby),
                (true, 1, Action::Activate) | (true, _, Action::Back) => self.leave_online(None),
                (false, 0, Action::Activate) | (false, _, Action::Back) => self.go(Screen::Solo),
                (false, 1, Action::Activate) => self.start_solo(),
                (false, 2, Action::Activate) => {
                    self.garage_car = self.profile.car;
                    self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                    self.go(Screen::Garage);
                }
                _ => {}
            }
        }
    }

    // ================================================================ screenshots

    /// Scripted tour for TORQUE_SHOT: returns the label of a frame to save.
    pub fn script(&mut self, frame: u32) -> Option<&'static str> {
        match frame {
            90 => Some("menu"),
            100 => {
                self.garage_car = 1;
                self.garage_cursor = [2, 1, 0, 0, 0];
                self.go(Screen::Garage);
                self.menu.sel = 1;
                None
            }
            160 => Some("garage"),
            170 => {
                self.go(Screen::Solo);
                self.solo.map = 1;
                None
            }
            210 => Some("solo"),
            220 => {
                self.solo.map = 0;
                self.start_solo();
                None
            }
            520 => Some("race-night-start"),
            900 => Some("race-night"),
            910 => {
                self.solo.map = 1;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = 1;
                }
                None
            }
            1400 => Some("race-mountain"),
            1410 => {
                self.solo.map = 2;
                self.start_solo();
                None
            }
            1900 => Some("race-canyon"),
            1910 => {
                let idx = self.race.as_ref().map(|r| all_maps().iter().position(|m| std::ptr::eq(m, r.world.map)).unwrap_or(0));
                if let Some(idx) = idx {
                    self.finish_race(idx);
                }
                None
            }
            1960 => Some("results"),
            1970 => Some("end"),
            _ => None,
        }
    }
}
