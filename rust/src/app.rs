//! The game's screens and how they lead to each other: main menu over a demo
//! race, solo setup (race, time trial, training, championship) and its
//! options, garage with loadouts, settings, leaderboards, online (host /
//! join / lobby, LAN list), the race with its pause menu, the results, the
//! championship table and the replay.

use crate::ai::{lap_time, road_grip, AiDriver, STYLES};
use crate::audio::{Audio, Sfx};
use crate::cars::{all_specs, build_tuned, fit_parts, CALIPERS, ENGINES, INTERIORS, KITS, TYRE_STYLES, WHEELS, WINGS, measure, Handling, Levels, Livery, Stats, CAR_COUNT, DESIGNS, LIGHTS, MAX_LEVEL, MAX_NUMBER, PAINTS, PAINT_NAMES, PART_COUNT, PART_EFFECTS, PART_NAMES, PART_PRICES, RIM_COLORS, RIM_STYLES, TUNES, TUNE_EFFECTS};
use crate::stage::{medal, targets, MEDALS, PENALTY};
use crate::gfx::{fmt_money, fmt_time, panel, text, text_center, text_right, with_alpha, Batch, Billboards, Light};
use crate::hud::{draw_stage_card, StageResult, ordinal, ordinal_place, Hud};
use crate::input::{button_label, default_buttons, default_keys, key_label, pressed_key_name, Controls, Nav, ACTIONS, AXES, MAX_BUTTONS, MAX_KEYS};
use crate::maps::{all_maps, MAP_COUNT, ROAD_COUNT};
use crate::net::{lan_ip, Client, Finder, Host, Msg, Net, NetEvent, NetOptions, PlayerInfo, PORT, SEND_EVERY};
use crate::physics::{Input, Shift};
use crate::profile::{clean_name, Profile, Score, LOADOUTS, RESOLUTIONS};
use crate::race::{gear_and_rpm, race_prize, Driver, EntrantSetup, Mode, NetState, Race, RaceEvent, RaceOptions, RaceSetup, WEATHERS};
use crate::replay::{downloads_dir, import_from, list_replays, short_date, Ghost, ReplayEntry, ReplayFile, REPLAY_EXT};
use crate::track::{track_key, Layout, Track};
use crate::ui::{wrap, draw_map_preview, draw_stats, draw_turntable, hint, scale, shade_left, speed_line, title, toast, Action, Menu, Row, ACCENT, DIM};
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};

/// (name, AI skill, AI parts level, prize factor). Normal is about as fast as a
/// good player in a stock car; Difficile needs upgrades (see balance_report in ai.rs).
pub const DIFFICULTIES: [(&str, f32, usize, f32); 3] = [("Facile", 0.86, 0, 0.7), ("Normal", 0.93, 0, 1.0), ("Difficile", 0.985, 2, 1.4)];
/// Windows asks before letting other computers reach a game that hosts.
const WINDOWS_FIREWALL: &str = "Windows : autorisez le jeu dans le pare-feu, ou lancez autoriser-pare-feu.bat";
pub const AI_NAMES: [&str; 5] = ["Marco", "Yuki", "Sofia", "Kofi", "Lena"];
/// Personality of each AI driver (index in `ai::STYLES`), in the order of AI_NAMES.
pub const AI_STYLES: [usize; 5] = [3, 1, 2, 0, 3];
const QUALITY: [&str; 3] = ["Basse", "Moyenne", "Haute"];
const VIEW_DISTANCES: [&str; 3] = ["Courte", "Moyenne", "Longue"];
const SETTINGS_PAGES: [&str; 7] = ["Graphismes", "Audio", "Conduite et manette", "Volant et vibrations", "Touches du clavier", "Boutons de la manette", "Profil"];
/// Settings page of the keys (1-based, as `settings_page`).
const KEYS_PAGE: usize = 5;
/// Settings page of the gamepad buttons.
const PAD_PAGE: usize = 6;
/// Settings page of the profile.
const PROFILE_PAGE: usize = 7;
/// Solo modes in the order the "Mode" row cycles through them.
const SOLO_MODES: [&str; 5] = ["Course contre l'IA", "Contre-la-montre", "Entraînement", "Championnat", "Spéciale"];
const RACE: usize = 0;
const TIME_TRIAL: usize = 1;
const TRAINING: usize = 2;
const CHAMPIONSHIP: usize = 3;
const STAGE: usize = 4;
/// Rally stage prize: no medal, bronze, silver, gold (a record adds 500).
const STAGE_PRIZES: [u32; 4] = [150, 400, 800, 1500];
/// Layouts of the "Tracé" row: (reverse, alternative section, label).
const TRACES: [(bool, bool, &str); 4] = [(false, false, "Normal"), (true, false, "Inversé"), (false, true, "Variante"), (true, true, "Inversé + variante")];
const WIDTHS: [&str; 3] = ["Étroite", "Normale", "Large"];
/// Race lengths: (laps, minutes); one of them is 0.
pub const DURATIONS: [(usize, usize); 13] = [(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (0, 5), (0, 10), (0, 15)];
const ASSISTS: [&str; 4] = ["Aucune", "Repères de freinage", "ABS + antipatinage", "Toutes"];
/// Championship points by finishing position, and the final bonus of the
/// first three (times the difficulty's prize factor).
pub const CHAMP_POINTS: [u32; 6] = [10, 8, 6, 5, 4, 3];
pub const CHAMP_BONUS: [u32; 3] = [3000, 1500, 800];
/// Replay speeds.
const REPLAY_SPEEDS: [f32; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Screen {
    Main,
    Solo,
    SoloOptions,
    Garage,
    /// the car's looks: paints, design, rims, headlights
    Paint,
    /// wing, body kit, tyres, engine swap, callipers, steering wheel, interior
    Parts,
    Settings,
    Leaderboards,
    Multi,
    Lobby,
    Race,
    Results,
    Championship,
    Replay,
    /// saved replays: watch, export, delete, import
    Replays,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Name,
    Host,
}

/// Choices of the solo setup screen, kept between races.
struct SoloSetup {
    /// index in SOLO_MODES
    kind: usize,
    map: usize,
    /// index in TRACES
    trace: usize,
    /// -1 narrow, 0 normal, +1 wide
    width: i32,
    opponents: usize,
    difficulty: usize,
    /// index in DURATIONS
    duration: usize,
    rolling: bool,
    collisions: bool,
    weather: usize,
    /// index in ASSISTS
    assists: usize,
    ghost: bool,
    /// championship: one round per circuit, or twice as many (and the reversed layouts)
    rounds: usize,
    /// rally stage: the open road (0..ROAD_COUNT) and whether it is driven from B to A
    road: usize,
    road_reverse: bool,
}

impl SoloSetup {
    fn mode(&self) -> Mode {
        match self.kind {
            TIME_TRIAL => Mode::TimeTrial,
            TRAINING => Mode::Training,
            STAGE => Mode::Stage,
            _ => Mode::Race,
        }
    }

    /// The map driven: a circuit, or on a rally stage an open road.
    fn map_index(&self) -> usize {
        if self.kind == STAGE { MAP_COUNT + self.road } else { self.map }
    }

    /// The layout driven: of an open road only the direction and the width.
    fn track_layout(&self) -> Layout {
        if self.kind == STAGE { Layout { reverse: self.road_reverse, width: self.width, alt: false } } else { self.layout() }
    }

    fn layout(&self) -> Layout {
        let (reverse, alt, _) = TRACES[self.trace];
        Layout { reverse, width: self.width, alt }
    }

    fn laps(&self) -> usize {
        DURATIONS[self.duration].0.max(1)
    }

    fn opts(&self) -> RaceOptions {
        let (laps, minutes) = DURATIONS[self.duration];
        let _ = laps;
        RaceOptions {
            layout: self.layout(),
            weather: self.weather,
            rolling: self.rolling,
            collisions: self.collisions,
            // timed races are for races against the AI only
            minutes: if self.kind == RACE { minutes } else { 0 },
            markers: matches!(self.assists, 1 | 3),
            abs: self.assists >= 2,
            tc: self.assists >= 2,
            ghost: self.ghost,
        }
    }

    /// "3 tours" or "10 min".
    fn length_label(&self) -> String {
        match DURATIONS[self.duration] {
            (0, m) => format!("{m} min"),
            (1, _) => "1 tour".into(),
            (l, _) => format!("{l} tours"),
        }
    }
}

/// One driver in the championship table.
#[derive(Clone, Debug)]
struct ChampRow {
    name: String,
    car: usize,
    paint: usize,
    points: u32,
    wins: usize,
    /// points scored in the last round
    last: u32,
    mine: bool,
}

/// A series of races against the same field; points after each round.
struct Championship {
    rounds: Vec<(usize, Layout)>,
    /// rounds driven so far
    round: usize,
    table: Vec<ChampRow>,
    entrants: Vec<EntrantSetup>,
    difficulty: usize,
    laps: usize,
    opts: RaceOptions,
    /// a round is being raced
    live: bool,
}

impl Championship {
    fn done(&self) -> bool {
        self.round >= self.rounds.len()
    }

    /// The table, best first (points, then wins).
    fn ranked(&self) -> Vec<ChampRow> {
        let mut t = self.table.clone();
        t.sort_by(|a, b| b.points.cmp(&a.points).then(b.wins.cmp(&a.wins)));
        t
    }
}

/// What a choice of an on-screen question does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum PromptAct {
    /// close the question, carry on
    Dismiss,
    /// host: end the race, everybody back to the lobby
    ToLobby,
    /// host: go on without a player who does not answer
    Kick(u8),
    /// client: try to reach the host again
    Reconnect,
    /// leave the online game
    Leave,
    /// client: stop racing, wait for the others on the results screen
    Abandon,
}

/// A question shown over the screen (a player left, the host is gone...).
struct Prompt {
    title: String,
    text: String,
    options: Vec<(String, PromptAct)>,
    menu: Menu,
}

/// Client: trying to reach a host that went away.
struct Reconnect {
    addr: String,
    /// seconds until the next try
    wait: f32,
    tries: u32,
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
    /// rally stage: the time, the medal, the medal times and the penalties
    stage: Option<StageResult>,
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
    /// the settings are open from the pause menu
    in_settings: bool,
    solo: SoloSetup,
    champ: Option<Championship>,
    garage_car: usize,
    garage_cursor: [usize; PART_COUNT],
    /// the paint shop shows the car at night (headlights)
    paint_night: bool,
    /// engine shown on the parts screen (`cars::ENGINES`), bought or not
    parts_engine: usize,
    /// circuit of the garage's lap estimate
    garage_map: usize,
    stats_cache: HashMap<(usize, Levels, usize, usize, usize), Stats>,
    /// garage estimates: (car, levels, tune, map) -> (lap time, speed in the tightest corner km/h)
    estimates: HashMap<EstimateKey, (f32, f32)>,
    /// ... worked out on another thread: a lap takes about 20 ms
    estimator: Estimator,
    /// the race just finished, kept for its replay
    finished: Option<Race>,
    replay_speed: usize,
    replay_paused: bool,
    /// 1 right after a change of screen, down to 0: the fade from black
    fade: f32,
    /// a replay from the library being watched (else the last race's)
    watching: Option<Race>,
    /// the saved replays, newest first, and what Entrée does on one
    replays: Vec<ReplayEntry>,
    replay_action: usize,
    /// the last race was saved as a replay
    replay_saved: bool,
    /// record key of the race in progress (circuit layout, car, parts)
    record_key: String,
    /// leaderboards screen: which board
    board: usize,
    /// rank of the last result in its leaderboard
    board_rank: Option<usize>,
    prompt: Option<Prompt>,
    reconnect: Option<Reconnect>,
    /// host: players already asked about (silent), until heard again
    silent_seen: HashSet<u8>,
    /// LAN search while on the online screen
    finder: Option<Finder>,
    /// vibration: what a knock adds, fading out
    knock: f32,
    editing: Option<Field>,
    net: Option<Net>,
    lobby_players: Vec<PlayerInfo>,
    lobby_map: usize,
    lobby_laps: usize,
    lobby_opts: NetOptions,
    send_timer: f32,
    finish_wait: f32,
    outcome: Option<Outcome>,
    lap_record: bool,
    message: (String, f32),
    turn: f32,
    lan_ip: Option<String>,
    /// screenshot / demo mode: the AI drives the player's car
    pub autopilot: Option<AiDriver>,
    /// screenshot tour: every frame advances the game by this much, whatever the frame rate
    pub fixed_dt: Option<f32>,
    /// reference time of each rally stage (AI at 0.95 in the player's car), by record key and weather
    stage_refs: HashMap<String, f32>,
    /// screenshot tour: the frame of the first split time of the stage
    tour_mark: Option<u32>,
    pub quit: bool,
    /// message the player must acknowledge (a broken save found at start-up)
    alert: Option<String>,
    /// settings: 0 = list of pages, then one page per entry of SETTINGS_PAGES
    settings_page: usize,
    /// keys or buttons page: (action, slot) waiting for a key or button press
    binding: Option<(usize, usize)>,
    /// keys or buttons page: slot under the cursor (0..MAX_KEYS or MAX_BUTTONS)
    bind_slot: usize,
}

/// Green, yellow or red for a round trip in seconds.
fn ping_color(rtt: f32) -> Color {
    if rtt < 0.08 {
        Color::from_rgba(120, 220, 120, 255)
    } else if rtt < 0.16 {
        Color::from_rgba(240, 200, 80, 255)
    } else {
        Color::from_rgba(240, 90, 80, 255)
    }
}

fn demo_setup(map: usize, quality: usize) -> RaceSetup {
    RaceSetup {
        map,
        laps: 99,
        mode: Mode::Race,
        entrants: (0..6)
            .map(|k| EntrantSetup { name: AI_NAMES[k % 5].into(), car: k % CAR_COUNT, paint: [0, 4, 3, 1, 2, 8][k], livery: Livery::for_ai(k), levels: [1; PART_COUNT], driver: Driver::Ai, skill: 0.9 + 0.015 * k as f32, net_id: 0, tune: 0, style: AI_STYLES[k % 5] })
            .collect(),
        handling: Handling::default(),
        quality,
        opts: RaceOptions::default(),
        ghost: None,
    }
}

impl App {
    pub fn new(profile: Profile, alert: Option<String>) -> App {
        let audio = Audio::new();
        let s = &profile.settings;
        audio.set_volumes(s.master_volume, s.engine_volume, s.effects_volume);
        let demo = Race::new(&demo_setup(0, s.quality));
        let car = profile.car;
        let mut app = App {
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
            in_settings: false,
            solo: SoloSetup { kind: RACE, map: 0, trace: 0, width: 0, opponents: 5, difficulty: 1, duration: 2, rolling: false, collisions: true, weather: 0, assists: 0, ghost: true, rounds: MAP_COUNT, road: 0, road_reverse: false },
            champ: None,
            garage_car: car,
            garage_cursor: profile.garage[car].equipped,
            paint_night: false,
            parts_engine: 0,
            garage_map: 0,
            stats_cache: HashMap::new(),
            estimates: HashMap::new(),
            estimator: Estimator::new(),
            finished: None,
            replay_speed: 2,
            replay_paused: false,
            fade: 1.0,
            watching: None,
            replays: Vec::new(),
            replay_action: 0,
            replay_saved: false,
            record_key: String::new(),
            board: 0,
            board_rank: None,
            prompt: None,
            reconnect: None,
            silent_seen: HashSet::new(),
            finder: None,
            knock: 0.0,
            editing: None,
            net: None,
            lobby_players: Vec::new(),
            lobby_map: 0,
            lobby_laps: 3,
            lobby_opts: NetOptions::default(),
            send_timer: 0.0,
            finish_wait: 0.0,
            outcome: None,
            lap_record: false,
            message: (String::new(), 99.0),
            turn: 0.6,
            lan_ip: lan_ip(),
            autopilot: None,
            fixed_dt: None,
            stage_refs: HashMap::new(),
            tour_mark: None,
            quit: false,
            alert,
            settings_page: 0,
            binding: None,
            bind_slot: 0,
            profile,
        };
        app.controls.set_bindings(&app.profile.settings);
        app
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
        // a short fade from black on every change of screen
        if screen != self.screen {
            self.fade = 1.0;
        }
        self.screen = screen;
        self.menu = Menu::new();
        self.editing = None;
        // the LAN search runs only on the online screen
        if screen == Screen::Multi {
            self.finder.get_or_insert_with(Finder::new);
        } else {
            self.finder = None;
        }
    }

    /// Performance of a car as fitted (with its engine and wing).
    fn stats(&mut self, car: usize, levels: Levels, tune: usize) -> Stats {
        let l = self.profile.garage[car].livery;
        *self.stats_cache.entry((car, levels, tune, l.engine, l.wing)).or_insert_with(|| {
            let mut p = build_tuned(&all_specs()[car], &levels, tune, Handling::default());
            fit_parts(&mut p, &l);
            measure(&p)
        })
    }

    /// Estimated lap (AI at 0.95 on the standard layout) and speed in the
    /// tightest corner; `None` while it is being worked out.
    fn estimate(&mut self, car: usize, levels: Levels, tune: usize, map: usize) -> Option<(f32, f32)> {
        let e = &mut self.estimator;
        while let Ok((key, value)) = e.done.try_recv() {
            e.pending.remove(&key);
            self.estimates.insert(key, value);
        }
        let key = (car, levels, tune, map);
        if let Some(v) = self.estimates.get(&key) {
            return Some(*v);
        }
        if e.pending.insert(key) {
            let params = build_tuned(&all_specs()[car], &levels, tune, Handling::default());
            if let Err(job) = e.jobs.send((key, params)) {
                // no worker thread: work it out here
                let (key, params) = job.0;
                let v = estimate_lap(&Track::new(&all_maps()[map].shape, all_maps()[map].width), map, &params);
                e.pending.remove(&key);
                self.estimates.insert(key, v);
                return Some(v);
            }
        }
        None
    }

    /// Record key of the player's car as fitted now, on a circuit layout.
    fn my_record_key(&self, map: usize, layout: Layout) -> String {
        let c = &self.profile.garage[self.profile.car];
        Profile::record_key(&track_key(map, layout), self.profile.car, &c.equipped, c.tune()) + &Profile::parts_key(&c.livery)
    }

    // ================================================================ frame

    pub fn frame(&mut self) {
        let dt = self.fixed_dt.unwrap_or_else(get_frame_time).min(0.1);
        self.controls.poll(&self.profile.settings);
        if let Some(f) = self.finder.as_mut() {
            f.poll();
        }
        self.reconnect_tick(dt);
        self.message.1 += dt;
        self.turn += dt * 0.35;
        if is_key_pressed(KeyCode::F11) {
            self.profile.settings.fullscreen = !self.profile.settings.fullscreen;
            self.apply_window();
            self.save();
        }
        self.poll_net(dt);

        let nav = if self.editing.is_some() || self.alert.is_some() || self.prompt.is_some() { Nav::default() } else { self.controls.nav() };
        // a key being bound is not a menu move
        let nav = if self.binding.is_some() { Nav::default() } else { nav };
        if self.editing.is_some() {
            self.edit_text();
        }
        if nav.up || nav.down || nav.left || nav.right || nav.ok {
            self.audio.play(Sfx::Click);
        }

        match self.screen {
            Screen::Race => self.race_frame(dt, nav),
            Screen::Replay => self.replay_frame(dt, nav),
            Screen::Garage | Screen::Paint | Screen::Parts => {
                let g = &self.profile.garage[self.garage_car];
                let night = self.screen == Screen::Paint && self.paint_night;
                draw_turntable(&mut self.batch, self.garage_car, g.color, &g.livery, self.turn, night);
                match self.screen {
                    Screen::Garage => self.garage(nav),
                    Screen::Paint => self.paint_shop(nav),
                    _ => self.parts_shop(nav),
                }
            }
            _ => {
                self.update_demo(dt);
                self.demo.draw(&mut self.batch, &mut self.glows, &self.sprite);
                shade_left(screen_width() * 0.75);
                match self.screen {
                    Screen::Main => self.main_menu(nav),
                    Screen::Solo => self.solo_menu(nav),
                    Screen::SoloOptions => self.solo_options(nav),
                    Screen::Settings => self.settings(nav),
                    Screen::Leaderboards => self.leaderboards(nav),
                    Screen::Multi => self.multi(nav),
                    Screen::Lobby => self.lobby(nav),
                    Screen::Results => self.results(nav),
                    Screen::Championship => self.championship(nav),
                    Screen::Replays => self.replays_screen(nav),
                    _ => {}
                }
            }
        }
        if self.screen != Screen::Race {
            self.audio.set_car(false, 0.0, 0.0, 0.0);
            self.controls.set_rumble(0.0, 0.0);
        }
        // fade from black after a change of screen (not in the screenshot tour)
        if self.fade > 0.0 && self.autopilot.is_none() {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, self.fade.powf(1.5) * 0.85));
        }
        self.fade = (self.fade - dt * 4.5).max(0.0);
        self.prompt_box();
        toast(&self.message.0, self.message.1);
        self.alert_box();
    }

    /// The question on top of the screen, if any; its choices are acted on here.
    fn prompt_box(&mut self) {
        let Some(p) = self.prompt.as_mut() else { return };
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.5));
        let bw = (680.0 * s).min(w - 40.0);
        let lines = wrap(&p.text, 20.0 * s, bw - 60.0 * s);
        let bh = 110.0 * s + lines.len() as f32 * 28.0 * s + p.options.len() as f32 * 46.0 * s + 20.0 * s;
        let (x, y) = ((w - bw) * 0.5, (h - bh) * 0.5);
        panel(x, y, bw, bh, 0.95);
        draw_rectangle(x, y, bw, 4.0 * s, ACCENT);
        text(&p.title, x + 30.0 * s, y + 50.0 * s, 28.0 * s, WHITE);
        for (k, l) in lines.iter().enumerate() {
            text(l, x + 30.0 * s, y + 90.0 * s + k as f32 * 28.0 * s, 20.0 * s, DIM);
        }
        let rows: Vec<Row> = p.options.iter().map(|(l, _)| Row::button(l.clone())).collect();
        let my = y + 100.0 * s + lines.len() as f32 * 28.0 * s;
        let nav = if self.alert.is_some() { Nav::default() } else { self.controls.nav() };
        // Échap picks the first choice (carry on / wait)
        let picked = match p.menu.run(&rows, x + 30.0 * s, my, bw - 60.0 * s, nav) {
            Some((i, Action::Activate)) => Some(p.options[i].1),
            Some((_, Action::Back)) => Some(p.options[0].1),
            _ => None,
        };
        let Some(act) = picked else { return };
        self.prompt = None;
        match act {
            PromptAct::Dismiss => {}
            PromptAct::ToLobby => {
                if let Some(idx) = self.race.as_ref().map(|r| map_of(r)) {
                    self.finish_race(idx);
                }
                self.go(Screen::Lobby);
            }
            PromptAct::Kick(id) => {
                let events = match self.net.as_mut() {
                    Some(Net::Host(h)) => h.kick(id),
                    _ => Vec::new(),
                };
                for e in events {
                    if let NetEvent::Left(id) = e {
                        if let Some(r) = self.race.as_mut() {
                            r.remote_left(id);
                        }
                        self.lobby_players.retain(|p| p.id != id);
                    }
                }
            }
            PromptAct::Reconnect => {
                if let Some(r) = self.reconnect.as_mut() {
                    r.wait = 0.0;
                }
                self.go(Screen::Lobby);
            }
            PromptAct::Leave => {
                self.reconnect = None;
                self.leave_online(None);
            }
            PromptAct::Abandon => {
                if let Some(idx) = self.race.as_ref().map(|r| map_of(r)) {
                    self.finish_race(idx);
                }
            }
        }
    }

    fn ask(&mut self, title: impl Into<String>, text: impl Into<String>, options: Vec<(&str, PromptAct)>) {
        self.prompt = Some(Prompt { title: title.into(), text: text.into(), options: options.into_iter().map(|(l, a)| (l.to_string(), a)).collect(), menu: Menu::new() });
    }

    /// Client waiting for a host that went away: a new try every 3 seconds.
    fn reconnect_tick(&mut self, dt: f32) {
        if self.prompt.is_some() || self.net.is_some() {
            return;
        }
        let Some(r) = self.reconnect.as_mut() else { return };
        r.wait -= dt;
        if r.wait > 0.0 {
            return;
        }
        r.wait = 3.0;
        r.tries += 1;
        let addr = r.addr.clone();
        let car = self.profile.car;
        let c = Client::connect(&addr, &self.profile.name, car, self.profile.garage[car].color, self.profile.garage[car].livery);
        self.lobby_players.clear();
        self.net = Some(Net::Client(c));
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
            self.demo_map = (self.demo_map + 1) % MAP_COUNT;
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
        text("TORQUE", 60.0 * s, 132.0 * s, 88.0 * s, WHITE);
        text("CIRCUIT", 60.0 * s, 212.0 * s, 88.0 * s, ACCENT);
        speed_line(64.0 * s, 228.0 * s, 300.0 * s, s);
        text("Rallye, circuit et spéciales · solo, IA et en ligne", 64.0 * s, 262.0 * s, 19.0 * s, DIM);
        self.money_corner();
        const CARDS: [(&str, &str); 7] = [
            ("Solo", "Course, contre-la-montre, championnat, entraînement"),
            ("Spéciales", "Trois routes de A à B, seul contre le chrono"),
            ("Multijoueur", "En réseau local ou par IP, jusqu'à 6 joueurs"),
            ("Garage", "Améliorations, pièces, intérieur et apparence"),
            ("Replays", "Les courses enregistrées : revoir, exporter"),
            ("Paramètres", "Graphismes, son, conduite, boîte, touches"),
            ("Quitter", ""),
        ];
        if let Some((i, Action::Activate)) = self.menu.cards(&CARDS, 60.0 * s, 300.0 * s, 430.0 * s, nav) {
            match i {
                0 => {
                    if self.solo.kind == STAGE {
                        self.solo.kind = RACE;
                    }
                    self.go(Screen::Solo);
                }
                1 => {
                    self.solo.kind = STAGE;
                    self.go(Screen::Solo);
                }
                2 => self.go(Screen::Multi),
                3 => {
                    self.garage_car = self.profile.car;
                    self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                    self.go(Screen::Garage);
                }
                4 => self.open_replays(),
                5 => {
                    self.settings_page = 0;
                    self.go(Screen::Settings);
                }
                _ => self.quit = true,
            }
        }
        // the car in use
        let car = &all_specs()[self.profile.car];
        let (px, py, pw) = (60.0 * s, 740.0 * s, 470.0 * s);
        panel(px, py, pw, 66.0 * s, 0.72);
        text("VOITURE", px + 18.0 * s, py + 24.0 * s, 14.0 * s, with_alpha(DIM, 0.8));
        text(&format!("{}  ·  {}", car.name, car.class), px + 18.0 * s, py + 50.0 * s, 21.0 * s, WHITE);
        hint("Flèches / ZQSD / manette : naviguer   ·   Entrée : valider   ·   Échap : retour   ·   F11 : plein écran");
    }

    fn solo_menu(&mut self, nav: Nav) {
        #[derive(Clone, Copy, PartialEq)]
        enum R {
            Mode,
            Map,
            Trace,
            Road,
            Direction,
            Rounds,
            Car,
            Loadout,
            Opponents,
            Difficulty,
            Length,
            Options,
            Start,
            Boards,
            Back,
        }
        let s = scale();
        title("Solo", "Course, contre-la-montre, entraînement libre, championnat ou spéciale");
        self.money_corner();
        let kind = self.solo.kind;
        let car = self.profile.car;
        let save = &self.profile.garage[car];
        let racing = kind == RACE || kind == CHAMPIONSHIP;
        let stage = kind == STAGE;
        let mut rows: Vec<(R, Row)> = vec![(R::Mode, Row::value("Mode", SOLO_MODES[kind]))];
        if kind == CHAMPIONSHIP {
            rows.push((R::Rounds, Row::value("Manches", if self.solo.rounds > MAP_COUNT { format!("{} (dont {MAP_COUNT} inversées)", 2 * MAP_COUNT) } else { format!("{MAP_COUNT} (une par circuit)") })));
        } else if stage {
            rows.push((R::Road, Row::value("Route", all_maps()[MAP_COUNT + self.solo.road].name)));
            rows.push((R::Direction, Row::value("Sens", if self.solo.road_reverse { "De B vers A" } else { "De A vers B" })));
        } else {
            rows.push((R::Map, Row::value("Circuit", all_maps()[self.solo.map].name)));
            rows.push((R::Trace, Row::value("Tracé", TRACES[self.solo.trace].2)));
        }
        rows.push((R::Car, Row::value("Voiture", all_specs()[car].name)));
        rows.push((R::Loadout, Row::value("Réglage", format!("{} ({})", save.loadouts[save.active].name, TUNES[save.tune()]))));
        if racing {
            rows.push((R::Opponents, Row::value("Adversaires", self.solo.opponents.to_string())));
            rows.push((R::Difficulty, Row::value("Difficulté", DIFFICULTIES[self.solo.difficulty].0)));
        }
        if kind != TRAINING && !stage {
            let label = if kind == RACE { self.solo.length_label() } else { format!("{} tour{}", self.solo.laps(), if self.solo.laps() > 1 { "s" } else { "" }) };
            rows.push((R::Length, Row::value(if kind == RACE { "Durée" } else { "Tours" }, label)));
        }
        rows.push((R::Options, Row::button("Options de course...")));
        rows.push((R::Start, Row::button(match kind {
            TRAINING => "Lancer l'entraînement",
            CHAMPIONSHIP => "Lancer le championnat",
            STAGE => "Lancer la spéciale",
            _ => "Lancer la course",
        })));
        rows.push((R::Boards, Row::button("Classements et records")));
        rows.push((R::Back, Row::button("Retour")));
        let plain: Vec<Row> = rows.iter().map(|(_, r)| Row { label: r.label.clone(), value: r.value.clone(), enabled: r.enabled }).collect();
        let action = self.menu.run(&plain, 60.0 * s, 170.0 * s, 520.0 * s, nav);
        let w = screen_width();
        let pw = (w - 700.0 * s).clamp(300.0 * s, 620.0 * s);
        // on a rally stage the record is the stage time, kept like a lap record
        let (rmap, layout) = (self.solo.map_index(), self.solo.track_layout());
        let record_key = self.my_record_key(rmap, layout);
        let record = self.profile.record(&record_key);
        if kind == CHAMPIONSHIP {
            panel(w - pw - 40.0 * s, 110.0 * s, pw, 460.0 * s, 0.7);
            text("Championnat", w - pw - 20.0 * s, 150.0 * s, 30.0 * s, WHITE);
            for (k, (m, l)) in champ_rounds(self.solo.rounds, self.solo.layout()).iter().enumerate() {
                text(&format!("Manche {} : {} · {}", k + 1, all_maps()[*m].name, l.label()), w - pw - 20.0 * s, 196.0 * s + k as f32 * 30.0 * s, 19.0 * s, DIM);
            }
            let pts: Vec<String> = CHAMP_POINTS.iter().map(|p| p.to_string()).collect();
            text(&format!("Points : {}", pts.join(" · ")), w - pw - 20.0 * s, 400.0 * s, 18.0 * s, WHITE);
            let f = DIFFICULTIES[self.solo.difficulty].3;
            let bonus: Vec<String> = CHAMP_BONUS.iter().map(|b| fmt_money((*b as f32 * f).round() as u32)).collect();
            text(&format!("Bonus final : {}", bonus.join(" / ")), w - pw - 20.0 * s, 430.0 * s, 18.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        } else {
            draw_map_preview(rmap, layout, w - pw - 40.0 * s, 110.0 * s, pw, 460.0 * s, record.map_or("aucun".into(), fmt_time));
        }
        let st = self.stats(car, self.profile.garage[car].equipped, self.profile.garage[car].tune());
        panel(w - pw - 40.0 * s, 590.0 * s, pw, 240.0 * s, 0.7);
        text(&format!("{} · {}", all_specs()[car].name, all_specs()[car].class), w - pw - 20.0 * s, 624.0 * s, 20.0 * s, WHITE);
        draw_stats(&st, None, w - pw - 20.0 * s, 636.0 * s, pw - 40.0 * s);
        let gold = Color::new(1.0, 0.85, 0.3, 1.0);
        let ty = 170.0 * s + plain.len() as f32 * 46.0 * s + 20.0 * s;
        match kind {
            TRAINING => text("Conduite libre : ni chrono, ni adversaires, ni gain.", 60.0 * s, ty, 20.0 * s, DIM),
            TIME_TRIAL => text(&format!("Récompense : {} + 500 $ si record", fmt_money(300 + 50 * self.solo.laps() as u32)), 60.0 * s, ty, 20.0 * s, gold),
            STAGE => {
                let metres = crate::ui::preview_track(rmap, layout).stage();
                let goal = match self.stage_refs.get(&format!("{record_key}|{}", self.solo.weather)) {
                    Some(r) => {
                        let t = targets(*r);
                        format!("Temps cibles : bronze {} · argent {} · or {}", fmt_time(t[0]), fmt_time(t[1]), fmt_time(t[2]))
                    }
                    None => "Temps cibles : calculés au départ, selon la voiture et ses pièces".into(),
                };
                text(&goal, 60.0 * s, ty, 20.0 * s, gold);
                text(&format!("Prime : {} sans médaille, {} / {} / {} avec, + 500 $ si record", fmt_money(STAGE_PRIZES[0]), fmt_money(STAGE_PRIZES[1]), fmt_money(STAGE_PRIZES[2]), fmt_money(STAGE_PRIZES[3])), 60.0 * s, ty + 26.0 * s, 17.0 * s, DIM);
                text(&format!("{:.1} km, seul sur la route, départ arrêté : le chrono tourne de la ligne de départ à l'arrivée.", metres / 1000.0), 60.0 * s, ty + 52.0 * s, 17.0 * s, DIM);
                text(&format!("Le copilote annonce les virages. Un replacement sur la route coûte {PENALTY:.0} s de pénalité."), 60.0 * s, ty + 74.0 * s, 17.0 * s, DIM);
            }
            _ => {
                let prize = race_prize(1, DIFFICULTIES[self.solo.difficulty].3, self.solo.laps());
                let per = if kind == CHAMPIONSHIP { " par manche" } else if DURATIONS[self.solo.duration].1 > 0 { " (× tours du vainqueur / 3)" } else { "" };
                text(&format!("Victoire : {}{per}", fmt_money(prize)), 60.0 * s, ty, 20.0 * s, gold);
                let names: Vec<String> = (0..self.solo.opponents).map(|k| format!("{} ({})", AI_NAMES[k], STYLES[AI_STYLES[k]].0)).collect();
                for (k, l) in wrap(&format!("Face à : {}", names.join(", ")), 17.0 * s, 520.0 * s).iter().enumerate() {
                    text(l, 60.0 * s, ty + 26.0 * s + k as f32 * 22.0 * s, 17.0 * s, DIM);
                }
            }
        }
        // records are kept per set of parts: the best of them all, if it is another one
        if kind != TRAINING {
            if let Some(b) = self.profile.best_record(&track_key(rmap, layout), car).filter(|b| Some(*b) != record) {
                text(&format!("{} de cette voiture ici, toutes pièces confondues : {}", if stage { "Meilleur temps" } else { "Meilleur tour" }, fmt_time(b)), 60.0 * s, ty + 100.0 * s, 17.0 * s, DIM);
            }
        }
        let Some((i, a)) = action else { return };
        let id = rows[i].0;
        let d = match a {
            Action::Adjust(d) => d,
            _ => 0,
        };
        let cyc = |v: usize, n: usize| (v as i32 + d).rem_euclid(n as i32) as usize;
        match (id, a) {
            (_, Action::Back) | (R::Back, Action::Activate) => self.go(Screen::Main),
            (R::Mode, _) => self.solo.kind = cyc(kind, SOLO_MODES.len()),
            (R::Map, _) => self.solo.map = cyc(self.solo.map, MAP_COUNT),
            (R::Trace, _) => self.solo.trace = cyc(self.solo.trace, TRACES.len()),
            (R::Road, _) => self.solo.road = cyc(self.solo.road, ROAD_COUNT),
            (R::Direction, _) => self.solo.road_reverse = !self.solo.road_reverse,
            (R::Rounds, _) => self.solo.rounds = if self.solo.rounds > MAP_COUNT { MAP_COUNT } else { 2 * MAP_COUNT },
            (R::Car, _) => {
                self.profile.car = cyc(car, CAR_COUNT);
                self.save();
            }
            (R::Loadout, _) => {
                let g = &mut self.profile.garage[car];
                let k = cyc(g.active, LOADOUTS);
                g.select(k);
                self.save();
            }
            (R::Opponents, _) => self.solo.opponents = (self.solo.opponents as i32 + d).clamp(1, 5) as usize,
            (R::Difficulty, _) => self.solo.difficulty = (self.solo.difficulty as i32 + d).clamp(0, 2) as usize,
            (R::Length, _) => {
                // time trials and championships count laps only
                let n = if kind == RACE { DURATIONS.len() } else { 10 };
                self.solo.duration = cyc(self.solo.duration.min(n - 1), n);
            }
            (R::Options, Action::Activate) => self.go(Screen::SoloOptions),
            (R::Start, Action::Activate) => {
                if kind == CHAMPIONSHIP {
                    self.start_championship();
                } else {
                    self.start_solo();
                }
            }
            (R::Boards, Action::Activate) => {
                self.board = 0;
                self.go(Screen::Leaderboards);
            }
            _ => {}
        }
    }

    /// Options of the solo races: width, start, contact, weather, assists, ghost.
    fn solo_options(&mut self, nav: Nav) {
        let s = scale();
        title("Options de course", "Largeur de la piste, départ, contacts, météo et aides");
        let yes = |b: bool| if b { "Oui" } else { "Non" };
        let o = &self.solo;
        let rows = vec![
            Row::value("Largeur de piste", WIDTHS[(o.width + 1) as usize]),
            Row::value("Départ", if o.rolling { "Lancé (derrière une limite de vitesse)" } else { "Arrêté (sur la grille)" }),
            Row::value("Collisions entre voitures", yes(o.collisions)),
            Row::value("Météo", WEATHERS[o.weather]),
            Row::value("Aides au pilotage", ASSISTS[o.assists]),
            Row::value("Fantôme du record (contre-la-montre, spéciale)", yes(o.ghost)),
            Row::button("Retour"),
        ];
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 760.0 * s, nav);
        let help = [
            "Variable : une averse arrive au bout d'une minute environ, puis la piste sèche (la trajectoire d'abord).",
            "Humide : la piste sèche peu à peu. Pluie : elle reste mouillée. Sur la terre, l'eau gêne moins que sur le bitume.",
            "Repères : distance et vitesse conseillée du prochain virage, et une bande là où il faut freiner.",
            "ABS : les roues ne bloquent pas au freinage. Antipatinage : moins de gaz quand les roues patinent.",
        ];
        for (k, l) in help.iter().enumerate() {
            text(l, 60.0 * s, 560.0 * s + k as f32 * 26.0 * s, 17.0 * s, DIM);
        }
        let Some((i, a)) = action else { return };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        let o = &mut self.solo;
        match (i, a) {
            (_, Action::Back) | (6, Action::Activate) => self.go(Screen::Solo),
            (0, _) => o.width = (o.width + d).clamp(-1, 1),
            (1, _) => o.rolling = !o.rolling,
            (2, _) => o.collisions = !o.collisions,
            (3, _) => o.weather = (o.weather as i32 + d).rem_euclid(WEATHERS.len() as i32) as usize,
            (4, _) => o.assists = (o.assists as i32 + d).rem_euclid(ASSISTS.len() as i32) as usize,
            (5, _) => o.ghost = !o.ghost,
            _ => {}
        }
    }

    /// Every leaderboard and the lap records, one page each (left / right).
    fn leaderboards(&mut self, nav: Nav) {
        let s = scale();
        // pages: the lap records of each circuit layout, then each leaderboard
        let mut tracks: Vec<String> = self.profile.records.keys().filter_map(|k| k.split('-').next().map(str::to_string)).collect();
        tracks.sort();
        tracks.dedup();
        let boards: Vec<String> = self.profile.leaderboards.keys().cloned().collect();
        let pages = tracks.len() + boards.len();
        title("Classements", "Records du tour, temps des spéciales et meilleurs résultats, par circuit et par configuration");
        let x = 60.0 * s;
        let top = 200.0 * s;
        let w = (screen_width() - 120.0 * s).min(1100.0 * s);
        if pages == 0 {
            text("Aucun résultat pour l'instant : terminez une course, un tour chronométré ou une spéciale.", x, top, 22.0 * s, DIM);
        } else {
            self.board = self.board.min(pages - 1);
            let page = self.board;
            if page < tracks.len() {
                let tk = &tracks[page];
                let (map, layout) = parse_track_key(tk);
                // an open road keeps the time of the whole stage
                let road = map >= MAP_COUNT;
                let what = if road { format!("Spéciale · {} · {}", all_maps()[map].name, if layout.reverse { "B vers A" } else { "A vers B" }) } else { format!("Records du tour · {} · {}", all_maps()[map].name, layout.label()) };
                text(&format!("{what}   ({}/{pages})", page + 1), x, top - 20.0 * s, 24.0 * s, WHITE);
                let mut list: Vec<(&String, &f32)> = self.profile.records.iter().filter(|(k, _)| k.split('-').next() == Some(tk.as_str())).collect();
                list.sort_by(|a, b| a.1.total_cmp(b.1));
                panel(x, top, w, 50.0 * s + 34.0 * s * list.len().min(12) as f32, 0.75);
                for (label, cx) in [("#", 20.0), ("VOITURE", 70.0), ("PIÈCES (MOT TUR PNE FRE SUS)", 300.0), ("PRÉPARATION", 640.0), (if road { "TEMPS" } else { "TOUR" }, 860.0)] {
                    text(label, x + cx * s, top + 32.0 * s, 15.0 * s, ACCENT);
                }
                for (k, (key, t)) in list.iter().take(12).enumerate() {
                    let y = top + 70.0 * s + k as f32 * 34.0 * s;
                    let parts: Vec<&str> = key.split('-').collect();
                    let car = parts.get(1).and_then(|c| c.parse::<usize>().ok()).unwrap_or(0).min(CAR_COUNT - 1);
                    let levels = parts.get(2).copied().unwrap_or("?????");
                    let tune = parts.get(3).and_then(|t| t.parse::<usize>().ok()).map_or("inconnue", |t| TUNES[t.min(2)]);
                    let levels = if levels.contains('?') { "inconnues (ancien profil)".to_string() } else { levels.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("  ") };
                    text(&(k + 1).to_string(), x + 20.0 * s, y, 19.0 * s, if k == 0 { Color::new(1.0, 0.82, 0.25, 1.0) } else { WHITE });
                    text(all_specs()[car].name, x + 70.0 * s, y, 19.0 * s, WHITE);
                    text(&levels, x + 300.0 * s, y, 18.0 * s, DIM);
                    text(tune, x + 640.0 * s, y, 18.0 * s, DIM);
                    text(&fmt_time(**t), x + 860.0 * s, y, 19.0 * s, WHITE);
                }
            } else {
                let key = &boards[page - tracks.len()];
                let b = &self.profile.leaderboards[key];
                let tk = key.split('|').next().unwrap_or("");
                let where_ = if tk == "champ" {
                    "Championnat".to_string()
                } else {
                    let (map, layout) = parse_track_key(tk);
                    format!("{} · {}", all_maps()[map].name, layout.label())
                };
                text(&format!("{where_} · {}   ({}/{pages})", b.label, page + 1), x, top - 20.0 * s, 24.0 * s, WHITE);
                panel(x, top, w, 50.0 * s + 34.0 * s * b.scores.len() as f32, 0.75);
                let cols = [("#", 20.0), ("PILOTE", 70.0), ("VOITURE", 290.0), ("PIÈCES", 450.0), ("PLACE", 620.0), ("TEMPS", 720.0), ("MEILLEUR TOUR", 860.0)];
                for (label, cx) in cols {
                    text(label, x + cx * s, top + 32.0 * s, 15.0 * s, ACCENT);
                }
                for (k, sc) in b.scores.iter().enumerate() {
                    let y = top + 70.0 * s + k as f32 * 34.0 * s;
                    let levels: String = sc.levels.iter().map(|l| l.to_string()).collect();
                    text(&(k + 1).to_string(), x + 20.0 * s, y, 19.0 * s, if k == 0 { Color::new(1.0, 0.82, 0.25, 1.0) } else { WHITE });
                    text(&sc.name, x + 70.0 * s, y, 19.0 * s, WHITE);
                    text(all_specs()[sc.car.min(CAR_COUNT - 1)].name, x + 290.0 * s, y, 18.0 * s, DIM);
                    text(&format!("{levels} · {}", TUNES[sc.tune.min(2)]), x + 450.0 * s, y, 17.0 * s, DIM);
                    text(&ordinal(sc.position.max(1)), x + 620.0 * s, y, 19.0 * s, WHITE);
                    text(&fmt_time(sc.total), x + 720.0 * s, y, 19.0 * s, WHITE);
                    text(&fmt_time(sc.best), x + 860.0 * s, y, 19.0 * s, DIM);
                }
            }
        }
        let rows = vec![Row::value("Page", if pages == 0 { "—".to_string() } else { format!("{} / {pages}", self.board + 1) }), Row::button("Retour")];
        let my = screen_height() - 170.0 * s;
        if let Some((i, a)) = self.menu.run(&rows, x, my, 420.0 * s, nav) {
            match (i, a) {
                (0, Action::Adjust(d)) if pages > 0 => self.board = (self.board as i32 + d).rem_euclid(pages as i32) as usize,
                (_, Action::Back) | (1, Action::Activate) => self.go(Screen::Solo),
                _ => {}
            }
        }
        hint("Gauche / droite : page suivante   ·   Échap : retour");
    }

    fn garage(&mut self, nav: Nav) {
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        let car = self.garage_car;
        let spec = &all_specs()[car];
        title("Garage", "Améliorations, réglages enregistrés et apparence");
        self.money_corner();
        text(spec.name, 60.0 * s, h - 150.0 * s, 44.0 * s, WHITE);
        text(spec.class, 60.0 * s, h - 118.0 * s, 22.0 * s, ACCENT);
        text(spec.description, 60.0 * s, h - 88.0 * s, 18.0 * s, DIM);
        if self.profile.car == car {
            text("✔ Voiture de course", 60.0 * s, h - 60.0 * s, 18.0 * s, Color::new(0.4, 1.0, 0.55, 1.0));
        }

        // rows: 0 car, 1 loadout, 2 preparation, 3..=7 parts, 8 looks (paint shop), 9 test circuit, 10 choose, 11 back
        const PART0: usize = 3;
        let save = self.profile.garage[car].clone();
        let tune = save.tune();
        let mut rows = vec![
            Row::value("Voiture", spec.name),
            Row::value("Réglage enregistré", format!("{} ({}/{LOADOUTS})", save.loadouts[save.active].name, save.active + 1)),
            Row::value("Préparation du châssis", TUNES[tune]),
        ];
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
        rows.push(Row::value("Apparence", format!("{} · {} ›", PAINT_NAMES[save.color], DESIGNS[save.livery.design])));
        rows.push(Row::value("Pièces et intérieur", format!("{} · {} ›", WINGS[save.livery.wing], ENGINES[save.livery.engine].0)));
        rows.push(Row::value("Circuit d'essai", all_maps()[self.garage_map].name));
        rows.push(Row::button(if self.profile.car == car { "Retour" } else { "Choisir cette voiture" }));
        rows.push(Row::button("Retour").disabled(self.profile.car == car));

        let px = w - 660.0 * s;
        let row_h = 38.0 * s;
        // Entrée on a part buys or fits the level under the cursor
        let mut nav = nav;
        if nav.ok && (PART0..PART0 + PART_COUNT).contains(&self.menu.sel) {
            self.apply_part(self.menu.sel - PART0);
            nav.ok = false;
        }
        self.menu.row = 38.0;
        let action = self.menu.run(&rows, px, 150.0 * s, 620.0 * s, nav);
        // level pips next to each part
        for p in 0..PART_COUNT {
            let ry = 150.0 * s + (p + PART0) as f32 * row_h;
            for l in 1..=MAX_LEVEL {
                let x = px + 282.0 * s + l as f32 * 22.0 * s;
                let c = if l <= save.equipped[p] {
                    ACCENT
                } else if l <= save.levels[p] {
                    Color::new(1.0, 1.0, 1.0, 0.7)
                } else {
                    Color::new(1.0, 1.0, 1.0, 0.15)
                };
                draw_rectangle(x, ry + 12.0 * s, 16.0 * s, 12.0 * s, c);
                if l == self.garage_cursor[p] && l != save.equipped[p] {
                    draw_rectangle_lines(x - 2.0, ry + 10.0 * s, 16.0 * s + 4.0, 12.0 * s + 4.0, 2.0, WHITE);
                }
            }
        }
        let sel = self.menu.sel;
        let help = if (PART0..PART0 + PART_COUNT).contains(&sel) {
            PART_EFFECTS[sel - PART0]
        } else if sel == 2 {
            TUNE_EFFECTS[tune]
        } else if sel == 1 {
            "Chaque réglage garde ses pièces montées et sa préparation (ex. Route, Terre)."
        } else if sel == 8 {
            "Entrée : peintures, décoration, jantes et phares"
        } else {
            ""
        };
        text(help, px + 10.0 * s, 150.0 * s + rows.len() as f32 * row_h + 14.0 * s, 16.0 * s, DIM);

        // stats with the selected change previewed
        let st = self.stats(car, save.equipped, tune);
        let mut preview = save.equipped;
        if (PART0..PART0 + PART_COUNT).contains(&sel) {
            preview[sel - PART0] = self.garage_cursor[sel - PART0];
        }
        let pv = if preview != save.equipped { Some(self.stats(car, preview, tune)) } else { None };
        let sy = 150.0 * s + rows.len() as f32 * row_h + 30.0 * s;
        panel(px, sy, 620.0 * s, 226.0 * s, 0.7);
        draw_stats(&st, pv.as_ref(), px + 20.0 * s, sy + 4.0 * s, 580.0 * s);

        // what it changes on the test circuit
        let now = self.estimate(car, save.equipped, tune, self.garage_map);
        let after = if preview != save.equipped { self.estimate(car, preview, tune, self.garage_map) } else { None };
        let (lap, corner) = now.unwrap_or((f32::NAN, f32::NAN));
        let ex = 60.0 * s;
        panel(ex, 160.0 * s, 470.0 * s, 136.0 * s, 0.7);
        text(&format!("Essai : {}", all_maps()[self.garage_map].name), ex + 20.0 * s, 190.0 * s, 20.0 * s, WHITE);
        let delta = |now: f32, then: Option<f32>, unit: &str, lower_better: bool| -> (String, Color) {
            match then {
                Some(t) if (t - now).abs() > 0.005 => {
                    let better = (t < now) == lower_better;
                    (format!("{:+.2} {unit}", t - now), if better { Color::new(0.4, 1.0, 0.55, 1.0) } else { Color::new(1.0, 0.35, 0.3, 1.0) })
                }
                _ => (String::new(), DIM),
            }
        };
        let brake_now = st.braking_100_m;
        let brake_then = pv.map(|p| p.braking_100_m);
        let lines = [
            ("Tour estimé", if now.is_some() { fmt_time(lap) } else { "calcul…".into() }, delta(lap, after.map(|a| a.0), "s", true)),
            ("Freinage 100-0", format!("{brake_now:.1} m"), delta(brake_now, brake_then, "m", true)),
            ("Virage le plus serré", if now.is_some() { format!("{corner:.0} km/h") } else { "calcul…".into() }, delta(corner, after.map(|a| a.1), "km/h", false)),
        ];
        for (k, (label, value, (d, c))) in lines.iter().enumerate() {
            let y = 222.0 * s + k as f32 * 28.0 * s;
            text(label, ex + 20.0 * s, y, 18.0 * s, DIM);
            text_right(value, ex + 330.0 * s, y, 19.0 * s, WHITE);
            text_right(d, ex + 450.0 * s, y, 18.0 * s, *c);
        }
        hint("Gauche / droite : choisir un niveau ou un réglage   ·   Entrée : acheter / monter   ·   Échap : retour");

        let Some((i, a)) = action else {
            return;
        };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        match (i, a) {
            (_, Action::Back) => {
                self.save();
                self.leave_garage();
            }
            (0, _) => {
                self.garage_car = (car as i32 + d).rem_euclid(CAR_COUNT as i32) as usize;
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
            }
            (1, _) => {
                let g = &mut self.profile.garage[car];
                let k = (g.active as i32 + d).rem_euclid(LOADOUTS as i32) as usize;
                g.select(k);
                self.garage_cursor = g.equipped;
                self.save();
            }
            (2, _) => {
                let g = &mut self.profile.garage[car];
                let active = g.active;
                g.loadouts[active].tune = (tune as i32 + d).rem_euclid(TUNES.len() as i32) as usize;
                self.save();
            }
            (p, Action::Adjust(d)) if (PART0..PART0 + PART_COUNT).contains(&p) => {
                let p = p - PART0;
                // a click on the price side of a changed part buys or fits it
                if is_mouse_button_pressed(MouseButton::Left) && d == 1 && self.garage_cursor[p] != save.equipped[p] {
                    self.apply_part(p);
                } else {
                    self.garage_cursor[p] = (self.garage_cursor[p] as i32 + d).clamp(0, MAX_LEVEL as i32) as usize;
                }
            }
            (8, Action::Activate) => self.go(Screen::Paint),
            (9, Action::Activate) => {
                self.parts_engine = self.profile.garage[car].livery.engine;
                self.go(Screen::Parts);
            }
            (10, _) => self.garage_map = (self.garage_map as i32 + d).rem_euclid(MAP_COUNT as i32) as usize,
            (11, Action::Activate) => {
                if self.profile.car == car {
                    self.save();
                    self.leave_garage();
                } else {
                    self.profile.car = car;
                    self.save();
                    self.say(format!("{} sera votre voiture de course", spec.name));
                }
            }
            (12, Action::Activate) => {
                self.save();
                self.leave_garage();
            }
            _ => {}
        }
    }

    /// Parts: wing, body kit, tyre walls, engine swap (bought once per car),
    /// callipers, steering wheel and interior.
    fn parts_shop(&mut self, nav: Nav) {
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        let car = self.garage_car;
        let spec = &all_specs()[car];
        title("Pièces et intérieur", "Aileron, carrosserie, pneus, moteur, freins, volant, intérieur : pour chaque voiture");
        text(spec.name, 60.0 * s, h - 150.0 * s, 44.0 * s, WHITE);
        text(spec.class, 60.0 * s, h - 118.0 * s, 22.0 * s, ACCENT);
        let g = self.profile.garage[car].clone();
        let l = g.livery;
        let shown = self.parts_engine.min(ENGINES.len() - 1);
        let owned = |k: usize| k == 0 || g.engines & (1 << k) != 0;
        let engine_state = if shown == l.engine {
            format!("{} (monté)", ENGINES[shown].0)
        } else if owned(shown) {
            format!("{} : Entrée pour monter", ENGINES[shown].0)
        } else {
            format!("{} : {}", ENGINES[shown].0, fmt_money(ENGINES[shown].1))
        };
        let rows = vec![
            Row::value("Voiture", spec.name),
            Row::value("Aileron", WINGS[l.wing]),
            Row::value("Carrosserie", KITS[l.kit]),
            Row::value("Flancs des pneus", TYRE_STYLES[l.tyres]),
            Row::value("Moteur", engine_state),
            Row::value("Étriers de frein", CALIPERS[l.calipers].0),
            Row::value("Volant", WHEELS[l.wheel]),
            Row::value("Intérieur", INTERIORS[l.interior]),
            Row::button("Retour"),
        ];
        let px = w - 660.0 * s;
        let row_h = 38.0 * s;
        let mut nav = nav;
        let buy = nav.ok && self.menu.sel == 4;
        if buy {
            nav.ok = false;
        }
        self.menu.row = 38.0;
        let action = self.menu.run(&rows, px, 150.0 * s, 620.0 * s, nav);
        // what the selected part does
        let note = match self.menu.sel {
            1 => match l.wing {
                0 => "L'aileron de série de la voiture (ou aucun)",
                1 => "Rien sur le coffre : le plus léger dans l'air",
                2 => "+ un peu d'appui à haute vitesse   ·   à peine plus de traînée",
                3 => "+ beaucoup d'appui sur l'arrière en courbe rapide   ·   - vitesse de pointe",
                _ => "+ bon appui, bien sur la terre   ·   - un peu de vitesse de pointe",
            },
            2 => "Jupes, lame et diffuseur, ou extensions d'ailes boulonnées : pour le style",
            4 => ENGINES[shown].2,
            6 | 7 => "Visible en vue cockpit",
            _ => "Gauche / droite pour changer",
        };
        // the note, one line per "·" part, wrapped to the room left on the screen
        let ny = 150.0 * s + rows.len() as f32 * row_h + 16.0 * s;
        let nw = (screen_width() - px - 24.0 * s).min(620.0 * s);
        let lines: Vec<String> = note.split('·').flat_map(|part| wrap(part.trim(), 17.0 * s, nw - 40.0 * s)).collect();
        panel(px, ny, nw, (22.0 + 24.0 * lines.len() as f32) * s, 0.7);
        for (k, line) in lines.iter().enumerate() {
            text(line, px + 20.0 * s, ny + (34.0 + 24.0 * k as f32) * s, 17.0 * s, if line.starts_with('-') { Color::new(1.0, 0.6, 0.5, 1.0) } else { DIM });
        }
        hint("Gauche / droite : changer   ·   Moteur : Entrée pour acheter ou monter   ·   Échap : retour au garage");

        if buy {
            let price = ENGINES[shown].1;
            if shown == l.engine {
                return;
            }
            if !owned(shown) {
                if self.profile.money < price {
                    self.say(format!("Il manque {}", fmt_money(price - self.profile.money)));
                    return;
                }
                self.profile.money -= price;
                self.profile.garage[car].engines |= 1 << shown;
                self.audio.play(Sfx::Cash);
            }
            self.profile.garage[car].livery.engine = shown;
            self.say(format!("{} monté", ENGINES[shown].0));
            self.save();
            return;
        }
        let Some((i, a)) = action else {
            return;
        };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        let step = |v: usize, n: usize| (v as i32 + d).rem_euclid(n as i32) as usize;
        let lv = &mut self.profile.garage[car].livery;
        match (i, a) {
            (_, Action::Back) | (8, Action::Activate) => {
                self.save();
                self.go(Screen::Garage);
                self.menu.sel = 9;
                return;
            }
            (0, _) => {
                self.garage_car = step(car, CAR_COUNT);
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                self.parts_engine = self.profile.garage[self.garage_car].livery.engine;
                return;
            }
            (1, _) => lv.wing = step(lv.wing, WINGS.len()),
            (2, _) => lv.kit = step(lv.kit, KITS.len()),
            (3, _) => lv.tyres = step(lv.tyres, TYRE_STYLES.len()),
            (4, Action::Adjust(_)) => {
                self.parts_engine = step(shown, ENGINES.len());
                return;
            }
            (5, _) => lv.calipers = step(lv.calipers, CALIPERS.len()),
            (6, _) => lv.wheel = step(lv.wheel, WHEELS.len()),
            (7, _) => lv.interior = step(lv.interior, INTERIORS.len()),
            _ => return,
        }
        self.save();
    }

    /// Buys or fits the level under the cursor of part `p` (in the active loadout).
    /// The paint shop: main and secondary paint, design, rims, rim colour, headlights.
    fn paint_shop(&mut self, nav: Nav) {
        let s = scale();
        let (w, h) = (screen_width(), screen_height());
        let car = self.garage_car;
        let spec = &all_specs()[car];
        title("Apparence", "Peintures, décoration, jantes et phares : enregistrés pour chaque voiture");
        text(spec.name, 60.0 * s, h - 150.0 * s, 44.0 * s, WHITE);
        text(spec.class, 60.0 * s, h - 118.0 * s, 22.0 * s, ACCENT);
        let g = self.profile.garage[car].clone();
        let l = g.livery;
        let rows = vec![
            Row::value("Voiture", spec.name),
            Row::value("Peinture principale", PAINT_NAMES[g.color]),
            Row::value("Peinture secondaire", l.secondary_name()),
            Row::value("Décoration", DESIGNS[l.design]),
            Row::value("Jantes", RIM_STYLES[l.rims]),
            Row::value("Couleur des jantes", RIM_COLORS[l.rim_color].0),
            Row::value("Phares", LIGHTS[l.lights].0),
            Row::value("Numéro", if l.number == 0 { "Aucun".to_string() } else { l.number.to_string() }),
            Row::value("Aperçu", if self.paint_night { "Nuit (phares allumés)" } else { "Jour" }),
            Row::button("Couleurs d'origine"),
            Row::button("Retour"),
        ];
        let px = w - 660.0 * s;
        let row_h = 38.0 * s;
        self.menu.row = 38.0;
        let action = self.menu.run(&rows, px, 150.0 * s, 620.0 * s, nav);
        // swatches under the paint rows: the main paint, then "auto" and the paints for the secondary
        let sy = 150.0 * s + rows.len() as f32 * row_h + 16.0 * s;
        panel(px, sy, 620.0 * s, 104.0 * s, 0.7);
        for (line, (label, current, offset)) in [("Principale", g.color, 0usize), ("Secondaire", l.paint2, 1)].into_iter().enumerate() {
            let y = sy + 14.0 * s + line as f32 * 44.0 * s;
            text(label, px + 20.0 * s, y + 22.0 * s, 17.0 * s, DIM);
            let count = PAINTS.len() + offset;
            for k in 0..count {
                let x = px + 150.0 * s + k as f32 * 38.0 * s;
                let c = if offset == 1 && k == 0 {
                    Color::new(0.5, 0.5, 0.5, 1.0)
                } else {
                    let (r, g, b) = PAINTS[k - offset];
                    Color::from_rgba(r, g, b, 255)
                };
                if k == current {
                    draw_rectangle(x - 3.0, y - 3.0, 32.0 * s + 6.0, 30.0 * s + 6.0, WHITE);
                }
                draw_rectangle(x, y, 32.0 * s, 30.0 * s, c);
                if offset == 1 && k == 0 {
                    text_center("A", x + 16.0 * s, y + 22.0 * s, 16.0 * s, WHITE);
                }
            }
        }
        hint("Gauche / droite : changer   ·   Échap : retour au garage");

        let Some((i, a)) = action else {
            return;
        };
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        let step = |v: usize, n: usize| (v as i32 + d).rem_euclid(n as i32) as usize;
        let g = &mut self.profile.garage[car];
        match (i, a) {
            (_, Action::Back) | (10, Action::Activate) => {
                self.save();
                self.go(Screen::Garage);
                self.menu.sel = 8;
                return;
            }
            (0, _) => {
                self.garage_car = step(car, CAR_COUNT);
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                return;
            }
            (1, _) => g.color = step(g.color, PAINTS.len()),
            (2, _) => g.livery.paint2 = step(g.livery.paint2, PAINTS.len() + 1),
            (3, _) => g.livery.design = step(g.livery.design, DESIGNS.len()),
            (4, _) => g.livery.rims = step(g.livery.rims, RIM_STYLES.len()),
            (5, _) => g.livery.rim_color = step(g.livery.rim_color, RIM_COLORS.len()),
            (6, _) => g.livery.lights = step(g.livery.lights, LIGHTS.len()),
            (7, Action::Adjust(_)) => g.livery.number = step(g.livery.number as usize, MAX_NUMBER as usize + 1) as u8,
            (8, _) => {
                self.paint_night = !self.paint_night;
                return;
            }
            (9, Action::Activate) => {
                g.color = spec.default_paint;
                g.livery = Livery { number: g.livery.number, ..Livery::default() };
            }
            _ => return,
        }
        self.save();
    }

    /// Back from the garage: to the championship table between two rounds, else the main menu.
    fn leave_garage(&mut self) {
        let to = if self.champ.as_ref().is_some_and(|c| !c.done()) { Screen::Championship } else { Screen::Main };
        self.go(to);
    }

    fn apply_part(&mut self, p: usize) {
        let car = self.garage_car;
        let c = self.garage_cursor[p];
        let g = &mut self.profile.garage[car];
        if c <= g.levels[p] {
            let mut e = g.equipped;
            e[p] = c;
            g.set_equipped(e);
            self.save();
            self.say(if c == 0 { format!("{} : pièce d'origine remontée", PART_NAMES[p]) } else { format!("{} niv. {c} monté", PART_NAMES[p]) });
        } else if c == g.levels[p] + 1 {
            let price = PART_PRICES[p][c - 1];
            if self.profile.money >= price {
                self.profile.money -= price;
                let g = &mut self.profile.garage[car];
                g.levels[p] = c;
                let mut e = g.equipped;
                e[p] = c;
                g.set_equipped(e);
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
        let page = self.settings_page;
        if self.in_settings {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.6));
        }
        title("Paramètres", if page == 0 { "Graphismes, son, conduite, volant et touches" } else { SETTINGS_PAGES[page - 1] });
        let st = &self.profile.settings;
        let pct = |v: f32| format!("{:.0} %", v * 100.0);
        let yes = |b: bool| if b { "Oui" } else { "Non" };
        let rows: Vec<Row> = match page {
            0 => SETTINGS_PAGES.iter().map(|p| Row::button(*p)).chain([Row::button("Retour")]).collect(),
            1 => {
                let (rw, rh) = RESOLUTIONS[st.resolution];
                vec![
                    Row::value("Qualité graphique", QUALITY[st.quality]),
                    Row::value("Résolution (fenêtre)", format!("{rw} × {rh}")),
                    Row::value("Plein écran", yes(st.fullscreen)),
                    Row::value("Champ de vision", format!("{:.0}°", st.fov)),
                    Row::value("Distance d'affichage", VIEW_DISTANCES[st.view_distance]),
                    Row::value("Afficher les i/s", yes(st.show_fps)),
                    Row::button("Retour"),
                ]
            }
            2 => vec![
                Row::value("Volume général", pct(st.master_volume)),
                Row::value("Volume moteur", pct(st.engine_volume)),
                Row::value("Volume effets", pct(st.effects_volume)),
                Row::button("Retour"),
            ],
            3 => vec![
                Row::value("Direction à haute vitesse", match (st.steer_sensitivity * 4.0).round() as i32 {
                    0 => "Très douce",
                    1 => "Douce",
                    2 => "Normale",
                    3 => "Vive",
                    _ => "Très vive",
                }),
                Row::value("Aide au contre-braquage", pct(st.assist)),
                Row::value("Sensibilité du stick", pct(st.pad_sensitivity)),
                Row::value("Zone morte manette", pct(st.deadzone)),
                Row::value("Boîte de vitesses", if st.manual_gearbox { "Manuelle (touches Rapport + / −)" } else { "Automatique" }),
                Row::button("Retour"),
            ],
            4 => vec![
                Row::value("Volant", if st.wheel { "Oui (axes bruts)" } else { "Non (manette)" }),
                Row::value("Axe de direction", AXES[st.wheel_axis].0),
                Row::value("Axe d'accélérateur", AXES[st.throttle_axis].0),
                Row::value("Axe de frein", AXES[st.brake_axis].0),
                Row::value("Pédales inversées", yes(st.pedals_inverted)),
                Row::value("Braquage complet à", format!("{} du volant", pct(st.wheel_range))),
                Row::value("Vibrations / retour de force", pct(st.rumble)),
                Row::button("Retour"),
            ],
            KEYS_PAGE | PAD_PAGE => {
                let pad = page == PAD_PAGE;
                let (map, slots) = if pad { (&st.pad_buttons, MAX_BUTTONS) } else { (&st.keys, MAX_KEYS) };
                let mut rows: Vec<Row> = ACTIONS
                    .iter()
                    .enumerate()
                    .map(|(a, (id, label))| {
                        let keys = map.get(*id).cloned().unwrap_or_default();
                        let value = if self.binding.map(|(b, _)| b) == Some(a) {
                            if pad { "Appuyez sur un bouton... (Échap : annuler)" } else { "Appuyez sur une touche..." }.to_string()
                        } else {
                            (0..slots)
                                .map(|k| {
                                    let name = keys.get(k).map_or("—", |n| if pad { button_label(n) } else { key_label(n) });
                                    if self.menu.sel == a && k == self.bind_slot { format!("[{name}]") } else { name.to_string() }
                                })
                                .collect::<Vec<_>>()
                                .join("  ")
                        };
                        Row::value(*label, value)
                    })
                    .collect();
                rows.push(Row::button(if pad { "Boutons par défaut" } else { "Touches par défaut" }));
                rows.push(Row::button("Retour"));
                rows
            }
            _ => {
                let name = if self.editing == Some(Field::Name) { format!("{}_", self.profile.name) } else { self.profile.name.clone() };
                vec![Row::button(format!("Nom du pilote : {name}")), Row::button("Retour")]
            }
        };
        let last = rows.len() - 1;

        // keys and buttons pages: Entrée waits for a key (or button), Suppr clears
        // the slot (X too on the buttons page), ←/→ pick the slot
        let mut nav = nav;
        if page == KEYS_PAGE || page == PAD_PAGE {
            let pad = page == PAD_PAGE;
            if let Some((a, slot)) = self.binding {
                let pressed = if pad { self.controls.pressed_button_name() } else { pressed_key_name() };
                if is_key_pressed(KeyCode::Escape) {
                    self.binding = None;
                } else if let Some(name) = pressed {
                    self.bind(pad, a, slot, name);
                    self.binding = None;
                }
                nav = Nav::default();
            } else if self.menu.sel < ACTIONS.len() {
                if nav.ok {
                    self.binding = Some((self.menu.sel, self.bind_slot));
                    nav.ok = false;
                }
                if is_key_pressed(KeyCode::Delete) || (pad && self.controls.pressed_button_name() == Some("West")) {
                    let id = ACTIONS[self.menu.sel].0;
                    let st = &mut self.profile.settings;
                    if let Some(list) = if pad { st.pad_buttons.get_mut(id) } else { st.keys.get_mut(id) } {
                        if self.bind_slot < list.len() {
                            list.remove(self.bind_slot);
                        }
                    }
                    self.controls.set_bindings(&self.profile.settings);
                    self.save();
                }
            }
        }

        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 720.0 * s, nav);
        let help: &[&str] = match page {
            1 => &["Qualité : densité du décor et lissage (la qualité de l'antialiasing s'applique au prochain lancement).", "Distance d'affichage : brouillard et décor lointain ; plus courte, plus fluide."],
            3 => &["Direction : à quel point elle reste vive à haute vitesse (progressive).", "Aide : contre-braque un peu pour vous quand l'arrière glisse.", "Stick : 50 % = linéaire ; moins = plus doux au centre ; plus = plus vif."],
            KEYS_PAGE => &["Entrée : changer la touche choisie   ·   ← → : choisir l'emplacement   ·   Suppr : effacer", "Échap met toujours en pause. Une touche déjà utilisée est retirée de l'autre action.", "Manette : voir « Boutons de la manette »."],
            PAD_PAGE => &["A / Entrée : changer le bouton choisi   ·   ← → : choisir l'emplacement   ·   X / Suppr : effacer", "LT et RT dosent l'accélérateur et le frein. Sans bouton, la direction suit le stick gauche (ou le volant).", "Menus : croix directionnelle, A valider, B retour, Start valider (fixes)."],
            _ => &[],
        };
        for (k, l) in help.iter().enumerate() {
            text(l, 60.0 * s, 720.0 * s + k as f32 * 24.0 * s, 17.0 * s, DIM);
        }
        if page == 4 {
            // live values, to find which axis is which
            let st = &self.profile.settings;
            let ax = self.controls.axes;
            let raw: Vec<String> = ax.iter().enumerate().map(|(k, v)| format!("{}: {v:+.2}", k + 1)).collect();
            let lines = [
                format!("Axes lus maintenant   {}", raw.join("   ")),
                format!(
                    "Direction {:+.2}   ·   Accélérateur {:.0} %   ·   Frein {:.0} %",
                    crate::input::wheel_steer(ax[st.wheel_axis], st.wheel_range),
                    crate::input::pedal(ax[st.throttle_axis], st.pedals_inverted) * 100.0,
                    crate::input::pedal(ax[st.brake_axis], st.pedals_inverted) * 100.0
                ),
                if self.controls.has_rumble() { "Vibrations : manette compatible détectée (chocs, vibreurs, glisse).".into() } else { "Vibrations : aucune manette compatible détectée.".into() },
                "Un pédalier qui affiche 100 % au repos se règle avec « Pédales inversées ».".into(),
            ];
            for (k, l) in lines.iter().enumerate() {
                text(l, 60.0 * s, 580.0 * s + k as f32 * 26.0 * s, 17.0 * s, if k == 0 { WHITE } else { DIM });
            }
        }
        let Some((i, a)) = action else { return };
        let back = a == Action::Back || (i == last && a == Action::Activate);
        if page == 0 {
            if back {
                self.save();
                if self.in_settings {
                    // back to the pause menu
                    self.in_settings = false;
                    self.pause_menu = Menu::new();
                    self.pause_menu.sel = 2;
                    self.menu = Menu::new();
                } else {
                    self.go(Screen::Main);
                }
            } else if a == Action::Activate {
                self.settings_page = i + 1;
                self.menu = Menu::new();
            }
            return;
        }
        if back {
            self.save();
            self.binding = None;
            self.settings_page = 0;
            self.menu = Menu::new();
            self.menu.sel = page - 1;
            return;
        }
        let d = if let Action::Adjust(d) = a { d } else { 0 };
        let df = d as f32;
        let st = &mut self.profile.settings;
        match (page, i) {
            (1, 0) => {
                st.quality = (st.quality as i32 + d).clamp(0, 2) as usize;
                self.demo = Race::new(&demo_setup(self.demo_map, st.quality));
                self.demo.clock = 0.0;
            }
            (1, 1) => {
                st.resolution = (st.resolution as i32 + d).clamp(0, RESOLUTIONS.len() as i32 - 1) as usize;
                self.apply_window();
            }
            (1, 2) => {
                st.fullscreen = !st.fullscreen;
                self.apply_window();
            }
            (1, 3) => st.fov = (st.fov + df * 5.0).clamp(45.0, 90.0),
            (1, 4) => st.view_distance = (st.view_distance as i32 + d).clamp(0, 2) as usize,
            (4, 0) => st.wheel = !st.wheel,
            (4, 1) => st.wheel_axis = (st.wheel_axis as i32 + d).rem_euclid(AXES.len() as i32) as usize,
            (4, 2) => st.throttle_axis = (st.throttle_axis as i32 + d).rem_euclid(AXES.len() as i32) as usize,
            (4, 3) => st.brake_axis = (st.brake_axis as i32 + d).rem_euclid(AXES.len() as i32) as usize,
            (4, 4) => st.pedals_inverted = !st.pedals_inverted,
            (4, 5) => st.wheel_range = (st.wheel_range + df * 0.05).clamp(0.2, 1.0),
            (4, 6) => st.rumble = (st.rumble + df * 0.1).clamp(0.0, 1.0),
            (1, 5) => st.show_fps = !st.show_fps,
            (2, 0) => st.master_volume = (st.master_volume + df * 0.1).clamp(0.0, 1.0),
            (2, 1) => st.engine_volume = (st.engine_volume + df * 0.1).clamp(0.0, 1.0),
            (2, 2) => st.effects_volume = (st.effects_volume + df * 0.1).clamp(0.0, 1.0),
            (3, 0) => st.steer_sensitivity = (st.steer_sensitivity + df * 0.25).clamp(0.0, 1.0),
            (3, 1) => st.assist = (st.assist + df * 0.25).clamp(0.0, 1.0),
            (3, 2) => st.pad_sensitivity = (st.pad_sensitivity + df * 0.1).clamp(0.0, 1.0),
            (3, 3) => st.deadzone = (st.deadzone + df * 0.02).clamp(0.0, 0.4),
            (3, 4) => st.manual_gearbox = !st.manual_gearbox,
            (KEYS_PAGE | PAD_PAGE, k) if k < ACTIONS.len() => {
                // ←/→ (or a click on either side) moves between the slots
                let slots = if page == PAD_PAGE { MAX_BUTTONS } else { MAX_KEYS };
                self.bind_slot = (self.bind_slot as i32 + d).clamp(0, slots as i32 - 1) as usize;
                return;
            }
            (KEYS_PAGE, k) if k == ACTIONS.len() => {
                st.keys = default_keys();
                self.controls.set_bindings(st);
                self.say("Touches par défaut rétablies");
            }
            (PAD_PAGE, k) if k == ACTIONS.len() => {
                st.pad_buttons = default_buttons();
                self.controls.set_bindings(st);
                self.say("Boutons par défaut rétablis");
            }
            (PROFILE_PAGE, 0) if a == Action::Activate => self.editing = Some(Field::Name),
            _ => {}
        }
        let st = &self.profile.settings;
        self.audio.set_volumes(st.master_volume, st.engine_volume, st.effects_volume);
        // opened from the pause menu: the race takes the new view at once
        if let Some(r) = self.race.as_mut() {
            r.fov = st.fov;
            r.world.view = crate::world::VIEW_DISTANCES[st.view_distance.min(2)];
        }
        self.save();
    }

    /// Puts key (or gamepad button, `pad`) `name` in `slot` of `action`; it
    /// leaves any other action that had it.
    fn bind(&mut self, pad: bool, action: usize, slot: usize, name: &str) {
        let mut taken_from = None;
        let st = &mut self.profile.settings;
        let map = if pad { &mut st.pad_buttons } else { &mut st.keys };
        for (k, (id, label)) in ACTIONS.iter().enumerate() {
            if let Some(list) = map.get_mut(*id) {
                if let Some(pos) = list.iter().position(|n| n == name) {
                    list.remove(pos);
                    if k != action {
                        taken_from = Some(*label);
                    }
                }
            }
        }
        let list = map.entry(ACTIONS[action].0.to_string()).or_default();
        if slot < list.len() {
            list[slot] = name.to_string();
        } else {
            list.push(name.to_string());
        }
        self.controls.set_bindings(&self.profile.settings);
        self.save();
        if let Some(label) = taken_from {
            if pad {
                self.say(format!("{} retiré de « {label} »", button_label(name)));
            } else {
                self.say(format!("{} retirée de « {label} »", key_label(name)));
            }
        }
    }

    /// Window size and fullscreen from the settings.
    fn apply_window(&mut self) {
        let st = &self.profile.settings;
        set_fullscreen(st.fullscreen);
        if !st.fullscreen {
            let (w, h) = RESOLUTIONS[st.resolution];
            request_new_screen_size(w as f32, h as f32);
        }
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
        let games = self.finder.as_ref().map(|f| f.games.clone()).unwrap_or_default();
        let mut rows = vec![
            Row::button(format!("Nom du pilote : {name}")),
            Row::button("Héberger une partie"),
            Row::button(format!("Adresse de l'hôte : {host}")),
            Row::button("Rejoindre cette adresse"),
        ];
        for g in &games {
            let state = if g.racing { "course en cours" } else { "au salon" };
            let label = format!("{} · {} · {}/6 · {state}", g.name, all_maps()[g.map.min(MAP_COUNT - 1)].name, g.players);
            rows.push(Row::button(label).disabled(g.racing || g.version != crate::net::VERSION));
        }
        rows.push(Row::button("Retour"));
        let back = rows.len() - 1;
        let action = self.menu.run(&rows, 60.0 * s, 180.0 * s, 720.0 * s, nav);
        let ip = self.lan_ip.clone().unwrap_or_else(|| "inconnue".into());
        let ly = 180.0 * s + rows.len() as f32 * 46.0 * s + 24.0 * s;
        let mut lines = vec![
            if games.is_empty() { "Recherche de parties sur le réseau local...".to_string() } else { format!("{} partie(s) trouvée(s) sur le réseau local : choisissez-en une pour la rejoindre", games.len()) },
            format!("Votre adresse sur le réseau local : {ip}   (port {PORT})"),
            "Pour jouer par Internet, l'hôte doit ouvrir ce port (TCP) sur sa box.".to_string(),
            format!("Voiture : {} (changez-la au garage)", all_specs()[self.profile.car].name),
            "Jusqu'à 6 joueurs, sur le réseau local ou par Internet.".to_string(),
        ];
        if cfg!(windows) {
            lines.push(WINDOWS_FIREWALL.to_string());
        }
        for (k, l) in lines.iter().enumerate() {
            text(l, 60.0 * s, ly + k as f32 * 28.0 * s, 19.0 * s, if k == 0 { ACCENT } else if k == 1 { WHITE } else { DIM });
        }
        let Some((i, a)) = action else { return };
        match (i, a) {
            (_, Action::Back) => self.go(Screen::Main),
            (i, Action::Activate) if i == back => self.go(Screen::Main),
            (0, Action::Activate) => self.editing = Some(Field::Name),
            (2, Action::Activate) => self.editing = Some(Field::Host),
            (1, Action::Activate) => {
                let me = PlayerInfo { id: 0, name: self.profile.name.clone(), car: self.profile.car, color: self.profile.garage[self.profile.car].color, livery: self.profile.garage[self.profile.car].livery };
                match Host::start(me, self.lobby_map, self.lobby_laps, PORT) {
                    Ok(mut h) => {
                        h.opts = self.lobby_opts;
                        self.lobby_players = h.players();
                        self.net = Some(Net::Host(h));
                        self.go(Screen::Lobby);
                    }
                    Err(e) => self.say(format!("Impossible d'héberger : {e}")),
                }
            }
            (3, Action::Activate) => {
                let addr = self.profile.last_host.clone();
                self.join(&addr);
            }
            (k, Action::Activate) if k >= 4 && k - 4 < games.len() => {
                self.profile.last_host = games[k - 4].addr.clone();
                let addr = self.profile.last_host.clone();
                self.join(&addr);
            }
            _ => {}
        }
    }

    /// Starts joining `addr`: the connection comes up in the background, the lobby shows "Connexion...".
    fn join(&mut self, addr: &str) {
        let car = self.profile.car;
        let c = Client::connect(addr, &self.profile.name, car, self.profile.garage[car].color, self.profile.garage[car].livery);
        self.save();
        self.reconnect = None;
        self.lobby_players.clear();
        self.net = Some(Net::Client(c));
        self.go(Screen::Lobby);
    }

    fn leave_online(&mut self, why: Option<String>) {
        self.net = None;
        self.race = None;
        self.paused = false;
        self.in_settings = false;
        self.reconnect = None;
        self.silent_seen.clear();
        self.go(Screen::Multi);
        if let Some(w) = why {
            self.say(w);
        }
    }

    fn lobby(&mut self, nav: Nav) {
        let s = scale();
        let is_host = matches!(self.net, Some(Net::Host(_)));
        title("Salon en ligne", if is_host { "Vous hébergez : choisissez le circuit et les options, puis lancez" } else { "En attente du lancement par l'hôte" });
        let o = self.lobby_opts;
        let trace = TRACES.iter().position(|t| t.0 == o.layout.reverse && t.1 == o.layout.alt).unwrap_or(0);
        let rows = if is_host {
            vec![
                Row::value("Circuit", all_maps()[self.lobby_map].name),
                Row::value("Tracé", TRACES[trace].2),
                Row::value("Largeur", WIDTHS[(o.layout.width.clamp(-1, 1) + 1) as usize]),
                Row::value("Météo", WEATHERS[o.weather.min(3)]),
                Row::value("Collisions", if o.collisions { "Oui" } else { "Non" }),
                Row::value("Tours", self.lobby_laps.to_string()),
                Row::button("Lancer la course"),
                Row::button("Fermer la partie"),
            ]
        } else {
            vec![Row::button(if self.reconnect.is_some() { "Ne plus attendre" } else { "Quitter le salon" })]
        };
        let action = self.menu.run(&rows, 60.0 * s, 160.0 * s, 520.0 * s, nav);
        // players
        let top = if is_host { 600.0 * s } else { 400.0 * s };
        panel(60.0 * s, top, 520.0 * s, 40.0 * s + 34.0 * s * self.lobby_players.len().max(1) as f32, 0.7);
        text(&format!("Joueurs ({}/6)", self.lobby_players.len()), 80.0 * s, top + 30.0 * s, 20.0 * s, ACCENT);
        for (k, p) in self.lobby_players.iter().enumerate() {
            let y = top + 64.0 * s + k as f32 * 34.0 * s;
            let (r, g, b) = PAINTS[p.color % PAINTS.len()];
            draw_rectangle(80.0 * s, y - 16.0 * s, 8.0 * s, 20.0 * s, Color::from_rgba(r, g, b, 255));
            let me = self.net.as_ref().and_then(|n| n.my_id()) == Some(p.id);
            text(&format!("{}{}", p.name, if p.id == 0 { "  (hôte)" } else { "" }), 100.0 * s, y, 19.0 * s, if me { WHITE } else { DIM });
            text_right(all_specs()[p.car.min(CAR_COUNT - 1)].name, 560.0 * s, y, 17.0 * s, DIM);
            // the host sees each player's round trip
            if let Some(rtt) = match &self.net {
                Some(Net::Host(h)) => h.peer_rtt(p.id),
                _ => None,
            } {
                text_right(&format!("{:.0} ms", rtt * 1000.0), 440.0 * s, y, 17.0 * s, ping_color(rtt));
            }
        }
        if self.lobby_players.is_empty() {
            let msg = match &self.reconnect {
                Some(r) => format!("Hôte injoignable, nouvel essai ({}) vers {}...", r.tries, r.addr),
                None => format!("Connexion à {}...", self.profile.last_host),
            };
            text(&msg, 80.0 * s, top + 64.0 * s, 19.0 * s, DIM);
        }
        if let Some(Net::Client(c)) = &self.net {
            if let Some(rtt) = c.rtt {
                text(&format!("Ping vers l'hôte : {:.0} ms", rtt * 1000.0), 60.0 * s, 250.0 * s, 19.0 * s, ping_color(rtt));
            }
            let opts = format!("{} · {} · {} · {} tours · collisions {}", o.layout.label(), WIDTHS[(o.layout.width.clamp(-1, 1) + 1) as usize], WEATHERS[o.weather.min(3)], self.lobby_laps, if o.collisions { "oui" } else { "non" });
            text(&opts, 60.0 * s, 290.0 * s, 19.0 * s, WHITE);
        }
        let w = screen_width();
        let pw = (w - 700.0 * s).clamp(300.0 * s, 620.0 * s);
        let record = self.profile.record(&self.my_record_key(self.lobby_map, o.layout));
        draw_map_preview(self.lobby_map, o.layout, w - pw - 40.0 * s, 110.0 * s, pw, 460.0 * s, record.map_or("aucun".into(), fmt_time));
        if is_host {
            let ip = self.lan_ip.clone().unwrap_or_else(|| "?".into());
            text(&format!("Les autres joueurs rejoignent avec l'adresse : {ip} (ou la liste du réseau local)"), 60.0 * s, 560.0 * s, 18.0 * s, WHITE);
            if cfg!(windows) {
                text(WINDOWS_FIREWALL, 60.0 * s, 586.0 * s, 17.0 * s, DIM);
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
        let o = &mut self.lobby_opts;
        match (i, a) {
            (0, _) => self.lobby_map = (self.lobby_map as i32 + d).rem_euclid(MAP_COUNT as i32) as usize,
            (1, _) => {
                let k = (trace as i32 + d).rem_euclid(TRACES.len() as i32) as usize;
                o.layout.reverse = TRACES[k].0;
                o.layout.alt = TRACES[k].1;
            }
            (2, _) => o.layout.width = (o.layout.width + d).clamp(-1, 1),
            (3, _) => o.weather = (o.weather as i32 + d).rem_euclid(WEATHERS.len() as i32) as usize,
            (4, _) => o.collisions = !o.collisions,
            (5, _) => self.lobby_laps = (self.lobby_laps as i32 + d).clamp(1, 10) as usize,
            (6, Action::Activate) => {
                let mut players = None;
                if let Some(Net::Host(h)) = &mut self.net {
                    h.map = self.lobby_map;
                    h.laps = self.lobby_laps;
                    h.opts = self.lobby_opts;
                    h.start_race();
                    players = Some(h.players());
                }
                if let Some(players) = players {
                    self.start_online(players, self.lobby_map, self.lobby_laps, self.lobby_opts);
                }
                return;
            }
            (7, Action::Activate) => {
                self.leave_online(None);
                return;
            }
            _ => {}
        }
        if let Some(Net::Host(h)) = &mut self.net {
            h.map = self.lobby_map;
            h.laps = self.lobby_laps;
            h.opts = self.lobby_opts;
            h.send_lobby();
            self.lobby_players = h.players();
        }
    }

    fn poll_net(&mut self, dt: f32) {
        let Some(net) = self.net.as_mut() else { return };
        let events = net.poll();
        let my_id = net.my_id();
        let is_host = matches!(self.net, Some(Net::Host(_)));
        for ev in events {
            match ev {
                NetEvent::Lobby { players, map, laps, opts } => {
                    self.lobby_players = players;
                    if !is_host {
                        self.lobby_map = map;
                        self.lobby_laps = laps;
                        self.lobby_opts = opts;
                        self.lobby_opts.layout.sanitize();
                        // the host is back in the lobby: its race is over, this one too
                        if self.screen == Screen::Race && self.race.as_ref().is_some_and(|r| r.mode == Mode::Online) {
                            let map_index = self.race.as_ref().map_or(0, map_of);
                            self.finish_race(map_index);
                            self.say("L'hôte a clos la course");
                            return;
                        }
                    }
                }
                NetEvent::Joined(id) => {
                    if Some(id) == my_id && !is_host {
                        self.say(if self.reconnect.is_some() { "De retour au salon" } else { "Connecté au salon" });
                        self.reconnect = None;
                    }
                }
                NetEvent::Start { players, map, laps, opts } => {
                    // also from the race screen: a player still on the track (or waiting
                    // for the others) must not miss the next race
                    if matches!(self.screen, Screen::Lobby | Screen::Results | Screen::Race | Screen::Replay) {
                        self.lobby_map = map;
                        self.lobby_laps = laps;
                        self.lobby_opts = opts;
                        self.lobby_opts.layout.sanitize();
                        self.prompt = None;
                        self.start_online(players, map, laps, self.lobby_opts);
                        // the start left the host half a round trip ago: same lights as the host
                        if let (Some(Net::Client(c)), Some(r)) = (&self.net, self.race.as_mut()) {
                            r.clock += c.one_way();
                        }
                        return;
                    }
                }
                NetEvent::State(Msg::State { id, x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts }) => {
                    if let Some(r) = self.race.as_mut() {
                        r.apply_remote(id, NetState { pos: vec2(x, z), vel: vec2(vx, vz), heading: h, yaw_rate: yaw, steer, braking: brake, slide, progress: cp, ts });
                    }
                }
                NetEvent::State(_) => {}
                NetEvent::Finish { id, time } => {
                    if let Some(r) = self.race.as_mut() {
                        r.confirm_finish(id, time);
                    }
                }
                NetEvent::Left(id) => {
                    let name = self.lobby_players.iter().find(|p| p.id == id).map_or("Un joueur".to_string(), |p| p.name.clone());
                    self.silent_seen.remove(&id);
                    let racing = self.screen == Screen::Race && self.race.as_ref().is_some_and(|r| r.mode == Mode::Online && !r.player_finished());
                    if let Some(r) = self.race.as_mut() {
                        r.remote_left(id);
                    }
                    self.lobby_players.retain(|p| p.id != id);
                    if racing && id != 0 {
                        if is_host {
                            self.ask(format!("{name} a quitté la course"), "Sa voiture s'arrête et il est classé dernier.", vec![("Continuer la course", PromptAct::Dismiss), ("Retour au salon pour tout le monde", PromptAct::ToLobby)]);
                        } else {
                            self.ask(format!("{name} a quitté la course"), "Sa voiture s'arrête et il est classé dernier.", vec![("Continuer la course", PromptAct::Dismiss), ("Abandonner et attendre les autres", PromptAct::Abandon)]);
                        }
                    } else {
                        self.say(format!("{name} a quitté la partie"));
                    }
                }
                NetEvent::Rejected(reason) => {
                    self.reconnect = None;
                    self.leave_online(Some(format!("Refusé par l'hôte : {reason}")));
                    return;
                }
                NetEvent::Disconnected(reason) => {
                    // the host is gone: wait for it (try again), or leave
                    let addr = self.profile.last_host.clone();
                    let waiting = self.reconnect.is_some();
                    self.net = None;
                    self.race = None;
                    self.paused = false;
                    self.in_settings = false;
                    if waiting {
                        // still away: the next try comes in a few seconds
                        return;
                    }
                    let joined = my_id.is_some();
                    if !joined {
                        self.leave_online(Some(reason));
                        return;
                    }
                    self.reconnect = Some(Reconnect { addr, wait: 3.0, tries: 0 });
                    self.go(Screen::Lobby);
                    self.lobby_players.clear();
                    self.ask("Connexion à l'hôte perdue", reason, vec![("Attendre l'hôte (nouvel essai toutes les 3 s)", PromptAct::Reconnect), ("Retour au menu en ligne", PromptAct::Leave)]);
                    return;
                }
            }
        }
        // host: a player that stopped answering during the race
        if let (Some(Net::Host(h)), true) = (&self.net, self.screen == Screen::Race) {
            let quiet = h.silent();
            self.silent_seen.retain(|id| quiet.iter().any(|(q, _)| q == id));
            if self.prompt.is_none() {
                if let Some((id, secs)) = quiet.iter().find(|(id, _)| !self.silent_seen.contains(id)).copied() {
                    self.silent_seen.insert(id);
                    let name = self.lobby_players.iter().find(|p| p.id == id).map_or("Un joueur".to_string(), |p| p.name.clone());
                    self.ask(
                        format!("{name} ne répond plus"),
                        format!("Plus de nouvelles depuis {secs:.0} s. Il sera retiré après {:.0} s sans réponse.", crate::net::TIMEOUT),
                        vec![("Attendre", PromptAct::Dismiss), ("Continuer sans lui", PromptAct::Kick(id)), ("Retour au salon pour tout le monde", PromptAct::ToLobby)],
                    );
                }
            }
        }
        // send our car 20 times a second
        if let (Some(net), Some(race)) = (self.net.as_ref(), self.race.as_ref()) {
            self.send_timer += dt;
            if self.send_timer >= SEND_EVERY {
                // keep the pace whatever the frame rate, without bursts after a slow frame
                self.send_timer = (self.send_timer - SEND_EVERY).min(SEND_EVERY);
                if let (Some(id), Some(st)) = (net.my_id(), race.local_state()) {
                    net.send(&Msg::State { id, x: st.pos.x, z: st.pos.y, h: st.heading, vx: st.vel.x, vz: st.vel.y, yaw: st.yaw_rate, steer: st.steer, cp: st.progress, brake: st.braking, slide: st.slide, ts: st.ts });
                }
            }
        }
    }

    // ================================================================ race

    fn me(&self, driver: Driver) -> EntrantSetup {
        let car = self.profile.car;
        let c = &self.profile.garage[car];
        EntrantSetup {
            name: self.profile.name.clone(),
            car,
            paint: c.color,
            livery: c.livery,
            levels: c.equipped,
            driver,
            skill: 0.95,
            net_id: self.net.as_ref().and_then(|n| n.my_id()).unwrap_or(0),
            tune: c.tune(),
            style: 0,
        }
    }

    /// The AI field of a race or a championship, each driver with its personality.
    fn opponents(&self, count: usize, difficulty: usize) -> Vec<EntrantSetup> {
        let (_, skill, level, _) = DIFFICULTIES[difficulty];
        let my_paint = self.profile.garage[self.profile.car].color;
        let mut paints = (0..PAINTS.len()).filter(|&p| p != my_paint);
        (0..count.min(AI_NAMES.len()))
            .map(|k| EntrantSetup {
                name: AI_NAMES[k].into(),
                car: (self.profile.car + 1 + k) % CAR_COUNT,
                paint: paints.next().unwrap_or(k),
                livery: Livery::for_ai(k),
                levels: [level; PART_COUNT],
                driver: Driver::Ai,
                skill: skill - 0.012 * (k % 3) as f32,
                net_id: 0,
                tune: 0,
                style: AI_STYLES[k],
            })
            .collect()
    }

    fn start_solo(&mut self) {
        if self.solo.kind == CHAMPIONSHIP {
            self.start_championship();
            return;
        }
        self.champ = None;
        if self.solo.kind == STAGE {
            // alone on the road, from a standing start, against the record's ghost
            let map = self.solo.map_index();
            let opts = RaceOptions { layout: self.solo.track_layout(), rolling: false, minutes: 0, ..self.solo.opts() };
            let key = self.my_record_key(map, opts.layout);
            let setup = RaceSetup { map, laps: 1, mode: Mode::Stage, entrants: vec![self.me(Driver::Player)], handling: self.profile.settings.handling(), quality: self.profile.settings.quality, opts, ghost: Ghost::load(&key) };
            let mut race = Race::new(&setup);
            // the medal times: the AI's run in this car, worked out once per car, parts and weather
            let reference = format!("{key}|{}", opts.weather);
            let time = match self.stage_refs.get(&reference) {
                Some(t) => Some(*t),
                None => race.stage_reference(),
            };
            if let Some(t) = time {
                self.stage_refs.insert(reference, t);
                race.targets = Some(targets(t));
            }
            self.begin(race, key);
            return;
        }
        let mut entrants = if self.solo.kind == RACE { self.opponents(self.solo.opponents, self.solo.difficulty) } else { Vec::new() };
        // the player starts at the back of the grid
        entrants.push(self.me(Driver::Player));
        let opts = self.solo.opts();
        // a timed race runs until the flag, whatever the laps
        let laps = if opts.minutes > 0 { 999 } else { self.solo.laps() };
        let key = self.my_record_key(self.solo.map, opts.layout);
        // the record lap: the ghost of a time trial, the live gap of a race
        let ghost = if self.solo.kind == TRAINING { None } else { Ghost::load(&key) };
        let setup = RaceSetup { map: self.solo.map, laps, mode: self.solo.mode(), entrants, handling: self.profile.settings.handling(), quality: self.profile.settings.quality, opts, ghost };
        self.begin(Race::new(&setup), key);
    }

    /// A new championship with the solo setup: same field for every round.
    fn start_championship(&mut self) {
        let mut entrants = self.opponents(self.solo.opponents, self.solo.difficulty);
        entrants.push(self.me(Driver::Player));
        let table = entrants.iter().map(|e| ChampRow { name: e.name.clone(), car: e.car, paint: e.paint, points: 0, wins: 0, last: 0, mine: e.driver == Driver::Player }).collect();
        let mut opts = self.solo.opts();
        opts.minutes = 0;
        self.champ = Some(Championship { rounds: champ_rounds(self.solo.rounds, self.solo.layout()), round: 0, table, entrants, difficulty: self.solo.difficulty, laps: self.solo.laps(), opts, live: false });
        self.champ_round();
    }

    /// Starts the championship's next round (or the current one again).
    fn champ_round(&mut self) {
        let me = self.me(Driver::Player);
        let Some(c) = self.champ.as_mut() else { return };
        if c.done() {
            return;
        }
        let (map, layout) = c.rounds[c.round];
        c.live = true;
        // the player may have changed the car's parts in the garage between rounds
        let mut entrants = c.entrants.clone();
        if let Some(e) = entrants.iter_mut().find(|e| e.driver == Driver::Player) {
            e.levels = me.levels;
            e.tune = me.tune;
            e.paint = me.paint;
        }
        let opts = RaceOptions { layout, ..c.opts };
        let laps = c.laps;
        let car = me.car;
        let key = Profile::record_key(&track_key(map, layout), car, &me.levels, me.tune) + &Profile::parts_key(&me.livery);
        let setup = RaceSetup { map, laps, mode: Mode::Race, entrants, handling: self.profile.settings.handling(), quality: self.profile.settings.quality, opts, ghost: Ghost::load(&key) };
        self.begin(Race::new(&setup), key);
    }

    fn start_online(&mut self, players: Vec<PlayerInfo>, map: usize, laps: usize, o: NetOptions) {
        let my_id = self.net.as_ref().and_then(|n| n.my_id());
        let entrants = players
            .iter()
            .map(|p| {
                if Some(p.id) == my_id {
                    self.me(Driver::Player)
                } else {
                    EntrantSetup { name: p.name.clone(), car: p.car.min(CAR_COUNT - 1), paint: p.color % PAINTS.len(), livery: p.livery.sanitized(), levels: [0; PART_COUNT], driver: Driver::Remote, skill: 0.0, net_id: p.id, tune: 0, style: 0 }
                }
            })
            .collect();
        // assists are the player's own business; the rest is the host's choice
        let assists = self.solo.opts();
        let opts = RaceOptions { layout: o.layout, weather: o.weather.min(WEATHERS.len() - 1), rolling: false, collisions: o.collisions, minutes: 0, markers: assists.markers, abs: assists.abs, tc: assists.tc, ghost: false };
        let key = self.my_record_key(map, o.layout);
        let setup = RaceSetup { map, laps, mode: Mode::Online, entrants, handling: self.profile.settings.handling(), quality: self.profile.settings.quality, opts, ghost: Ghost::load(&key) };
        self.champ = None;
        self.begin(Race::new(&setup), key);
    }

    fn begin(&mut self, mut race: Race, record_key: String) {
        race.fov = self.profile.settings.fov;
        race.cam_mode = self.profile.settings.camera;
        race.world.view = crate::world::VIEW_DISTANCES[self.profile.settings.view_distance.min(2)];
        let first = |id: &str| self.profile.settings.keys.get(id).and_then(|l| l.first()).map_or("—", |n| key_label(n)).to_string();
        race.key_hints = (first("camera"), first("respawn"));
        self.race = Some(race);
        self.fade = 1.0;
        self.record_key = record_key;
        self.finished = None;
        self.hud = Hud::new();
        self.paused = false;
        self.in_settings = false;
        self.finish_wait = 0.0;
        self.lap_record = false;
        self.knock = 0.0;
        self.outcome = None;
        self.board_rank = None;
        self.go(Screen::Race);
    }

    fn race_frame(&mut self, dt: f32, nav: Nav) {
        let keys = self.controls.race_keys();
        let online = self.net.is_some();
        let Some(race) = self.race.as_mut() else {
            self.go(Screen::Main);
            return;
        };
        // Échap in the settings or in a question closes those, not the pause
        if keys.pause && !self.in_settings && self.prompt.is_none() {
            self.paused = !self.paused;
            self.pause_menu = Menu::new();
        }
        if !self.paused && self.prompt.is_none() {
            if keys.camera {
                race.cam_mode = (race.cam_mode + 1) % crate::race::CAMERA_NAMES.len();
                // the next race starts with the same camera (saved with the profile)
                self.profile.settings.camera = race.cam_mode;
            }
            if keys.shift != 0 && !self.paused {
                race.shift(keys.shift);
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
            let grip = road_grip(&e.car.params, race.world.map.road);
            input = ai.drive(&race.world.track, &e.car, &e.tp, grip, &[], dt);
        }
        // offline races stop while paused; online the world keeps going
        if !self.paused || online {
            let _t = crate::bench::step("physique");
            race.update(dt, input);
        } else {
            race.events.clear();
        }

        // records (and their ghost), sounds, network finish
        let mut record = false;
        let map_index = map_of(race);
        let me = race.player;
        for ev in race.events.clone() {
            match ev {
                RaceEvent::Light(_) => self.audio.play(Sfx::Beep { high: false }),
                RaceEvent::Go => self.audio.play(Sfx::Beep { high: true }),
                RaceEvent::Shift(s) => {
                    let turbo = me.is_some_and(|p| {
                        let e = &race.entrants[p];
                        e.setup.levels[1] > 0 || all_specs()[e.setup.car].class.to_lowercase().contains("turbo")
                    });
                    let high = me.and_then(|p| race.entrants[p].car.gear_and_rpm()).is_some_and(|(_, r)| r > 0.55);
                    match s {
                        Shift::Up => {
                            self.audio.play(Sfx::Clunk);
                            if turbo && high {
                                self.audio.play(Sfx::BlowOff);
                            }
                        }
                        Shift::Down => self.audio.play(Sfx::Clunk),
                        Shift::Refused => self.audio.play(Sfx::Grind),
                    }
                }
                RaceEvent::Backfire(s) => self.audio.play(Sfx::Pop(s)),
                RaceEvent::Hit(s) => {
                    self.audio.play(Sfx::Hit(s));
                    self.knock = self.knock.max(s);
                }
                RaceEvent::Penalty(_) => self.audio.play(Sfx::Fail),
                RaceEvent::Split { .. } => self.audio.play(Sfx::Tick),
                RaceEvent::Lap { entrant, time, .. } if Some(entrant) == me && self.autopilot.is_none() => {
                    if self.profile.offer_record(&self.record_key, time) {
                        record = true;
                        self.lap_record = true;
                        let saved = race.completed.as_ref().filter(|g| (g.lap - time).abs() < 0.01).map(|g| g.save(&self.record_key));
                        if let Some(Err(e)) = saved {
                            self.message = (format!("Fantôme non enregistré : {e}"), 0.0);
                        }
                        if let Err(e) = self.profile.save() {
                            self.message = (format!("Sauvegarde impossible : {e}"), 0.0);
                        }
                    }
                }
                RaceEvent::Finish { entrant, time } if Some(entrant) == me => {
                    self.audio.play(Sfx::Cash);
                    // a medal on a rally stage rings, the brighter the better
                    let won = race.targets.map_or(0, |t| medal(time, &t));
                    if race.mode == Mode::Stage && won > 0 {
                        self.audio.play(Sfx::Chime(won as f32 / 3.0));
                    }
                    if let Some(net) = &self.net {
                        if let Some(id) = net.my_id() {
                            net.send(&Msg::Finish { id, time });
                        }
                    }
                }
                _ => {}
            }
        }
        race.completed = None;
        self.hud.on_events(race, dt, record);

        // engine sound and vibration of the player's car
        if let Some(p) = race.player {
            let e = &race.entrants[p];
            let rpm = e.car.gear_and_rpm().map_or_else(|| gear_and_rpm(e.car.speed() * 3.6, e.top_kmh, e.car.wheelspin).1, |(_, r)| r);
            let skid = (((e.car.rear_slide - 1.5) / 5.0).clamp(0.0, 1.0) + e.car.wheelspin.min(1.0) * 0.6).min(1.0);
            let skid = if e.off_road || race.world.map.road.loose > 0.5 { skid * 0.3 } else { skid };
            let idle = if race.started() { rpm } else { 0.15 + e.input.throttle * 0.3 };
            self.audio.set_car(!self.paused || online, idle, if race.started() { e.input.throttle } else { 0.2 }, skid);
            // the engine's voice: the car's own, or the swap's
            let swap = e.setup.livery.engine.min(ENGINES.len() - 1);
            self.audio.set_voice(if swap == 0 { all_specs()[e.setup.car].model.voice } else { swap as u8 });
            self.knock = (self.knock - dt * 2.5).max(0.0);
            let k = self.profile.settings.rumble;
            if self.paused || self.autopilot.is_some() || k <= 0.0 {
                self.controls.set_rumble(0.0, 0.0);
            } else {
                let rough = if e.off_road && e.car.speed() > 3.0 { 0.25 + (e.car.speed() / 40.0).min(0.25) } else { 0.0 };
                let slide = ((e.car.rear_slide - 2.0) / 8.0).clamp(0.0, 1.0) * 0.35 + e.car.wheelspin.min(1.0) * 0.2;
                self.controls.set_rumble(((self.knock + rough) * k).min(1.0), ((slide + rough * 0.5) * k).min(1.0));
            }
        }

        race.draw(&mut self.batch, &mut self.glows, &self.sprite);
        let _hud = crate::bench::step("HUD");
        let record_time = self.profile.record(&self.record_key);
        match race.cinematic() {
            Some(t) if !self.paused => self.hud.draw_film(race, t),
            _ => self.hud.draw(race, record_time, self.profile.settings.show_fps),
        }

        // end of the race: results when everybody is in, or on demand
        if race.player_finished() {
            self.finish_wait += dt;
            let everyone = race.all_finished();
            let timeout = self.finish_wait > if online { 30.0 } else { 45.0 };
            let skip = self.finish_wait > 1.0 && self.prompt.is_none() && !self.paused && (nav.ok || is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter));
            // alone on a rally stage: time to see the film and the time card
            let wait = if race.mode == Mode::Stage { 7.0 } else { 2.5 };
            if (everyone && self.finish_wait > wait) || timeout || skip {
                self.finish_race(map_index);
                return;
            }
        }
        if self.paused {
            if self.in_settings {
                self.settings(nav);
            } else {
                self.pause_overlay(online, nav);
            }
        }
    }

    fn pause_overlay(&mut self, online: bool, nav: Nav) {
        let s = scale();
        draw_rectangle(0.0, 0.0, screen_width(), screen_height(), Color::new(0.0, 0.0, 0.0, 0.55));
        text_center("PAUSE", screen_width() * 0.5, 230.0 * s, 64.0 * s, WHITE);
        if online {
            text_center("En ligne, la course continue pendant la pause", screen_width() * 0.5, 268.0 * s, 18.0 * s, DIM);
        }
        let training = self.race.as_ref().is_some_and(|r| r.mode == Mode::Training);
        let champ = self.champ.as_ref().is_some_and(|c| c.live);
        let quit = if online {
            "Quitter la partie"
        } else if training {
            "Quitter l'entraînement"
        } else if champ {
            "Abandonner le championnat"
        } else {
            "Abandonner"
        };
        let rows = vec![Row::button("Reprendre"), Row::button("Recommencer").disabled(online), Row::button("Paramètres"), Row::button(quit)];
        let w = 420.0 * s;
        // Échap is read by race_keys to close the pause, not as "back" here
        let nav = Nav { back: false, ..nav };
        if let Some((i, a)) = self.pause_menu.run(&rows, (screen_width() - w) * 0.5, 320.0 * s, w, nav) {
            match (i, a) {
                (0, Action::Activate) => self.paused = false,
                (1, Action::Activate) => {
                    self.paused = false;
                    if champ {
                        self.champ_round();
                    } else if self.race.as_ref().is_some_and(|r| r.mode != Mode::Online) {
                        self.start_solo();
                    }
                }
                (2, Action::Activate) => {
                    // the settings over the paused race; Échap comes back here
                    self.in_settings = true;
                    self.settings_page = 0;
                    self.binding = None;
                    self.menu = Menu::new();
                }
                (3, Action::Activate) => {
                    if online {
                        self.leave_online(None);
                    } else {
                        if champ {
                            self.champ = None;
                            self.say("Championnat abandonné");
                        }
                        self.race = None;
                        self.paused = false;
                        self.go(Screen::Solo);
                    }
                }
                _ => {}
            }
        }
    }

    /// Ranks everybody, pays the prize, fills the leaderboard and the
    /// championship table, and opens the results screen.
    fn finish_race(&mut self, map_index: usize) {
        let Some(race) = self.race.take() else { return };
        self.paused = false;
        self.in_settings = false;
        self.prompt = None;
        let order = race.standings();
        let me = race.player.unwrap_or(0);
        let position = order.iter().position(|&i| i == me).unwrap_or(0) + 1;
        let champ_live = self.champ.as_ref().is_some_and(|c| c.live);
        let difficulty = if champ_live { self.champ.as_ref().map_or(1, |c| c.difficulty) } else { self.solo.difficulty };
        // a timed race pays by the laps the winner drove
        let laps = if race.opts.minutes > 0 { order.first().map_or(1, |&i| race.entrants[i].laps_done.max(1)) } else { race.laps };
        let mut lines = Vec::new();
        let mut prize = match race.mode {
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
                let p = race_prize(position, DIFFICULTIES[difficulty].3, laps);
                lines.push(format!("{} place ({}) : {}", ordinal_place(position), DIFFICULTIES[difficulty].0, fmt_money(p)));
                p
            }
            // training never ends by itself; nothing to pay
            Mode::Training => 0,
            Mode::Stage => {
                let time = race.entrants[me].finish_time.filter(|t| *t < f32::MAX);
                let won = match (time, race.targets) {
                    (Some(t), Some(g)) => medal(t, &g),
                    _ => 0,
                };
                let mut p = if time.is_some() { STAGE_PRIZES[won] } else { 0 };
                lines.push(match (time, won) {
                    (None, _) => "Spéciale non terminée : pas de prime".into(),
                    (Some(t), 0) => format!("Temps : {}, sans médaille : {}", fmt_time(t), fmt_money(p)),
                    (Some(t), m) => format!("Temps : {}, médaille {} : {}", fmt_time(t), MEDALS[m - 1].to_lowercase(), fmt_money(p)),
                });
                if race.penalty > 0.0 {
                    let n = (race.penalty / PENALTY).round() as usize;
                    lines.push(format!("Dont {:.0} s de pénalité ({n} replacement{})", race.penalty, if n > 1 { "s" } else { "" }));
                }
                if self.lap_record {
                    p += 500;
                    lines.push(format!("Nouveau record de la spéciale : +{}", fmt_money(500)));
                }
                p
            }
            Mode::Online => {
                if race.entrants.len() >= 2 {
                    let p = race_prize(position, 1.0, laps);
                    lines.push(format!("{} place en ligne : {}", ordinal_place(position), fmt_money(p)));
                    p
                } else {
                    lines.push("Course en ligne seul : pas de prime".into());
                    0
                }
            }
        };
        if self.lap_record && !matches!(race.mode, Mode::TimeTrial | Mode::Stage) {
            lines.push("Nouveau record du tour !".into());
        }

        // championship points, and the bonus at the end
        if champ_live {
            if let Some(c) = self.champ.as_mut() {
                for r in c.table.iter_mut() {
                    r.last = 0;
                }
                for (k, &i) in order.iter().enumerate() {
                    let finished = race.entrants[i].finish_time.is_some_and(|t| t < f32::MAX);
                    if let (Some(row), true) = (c.table.get_mut(i), finished) {
                        let pts = CHAMP_POINTS.get(k).copied().unwrap_or(0);
                        row.points += pts;
                        row.last = pts;
                        if k == 0 {
                            row.wins += 1;
                        }
                    }
                }
                c.round += 1;
                c.live = false;
                let mine = c.table.iter().find(|r| r.mine).map_or(0, |r| r.points);
                if c.done() {
                    let rank = c.ranked().iter().position(|r| r.mine).unwrap_or(9);
                    let bonus = CHAMP_BONUS.get(rank).map_or(0, |b| (*b as f32 * DIFFICULTIES[c.difficulty].3).round() as u32);
                    lines.push(format!("Championnat terminé : {} avec {mine} points", ordinal(rank + 1)));
                    if bonus > 0 {
                        lines.push(format!("Prime du championnat : +{}", fmt_money(bonus)));
                        prize += bonus;
                    }
                } else {
                    lines.push(format!("Championnat : manche {}/{} · {mine} points", c.round, c.rounds.len()));
                }
            }
        }
        let prize = if self.autopilot.is_some() { 0 } else { prize };
        self.profile.money += prize;

        // local leaderboard of this circuit layout and configuration
        let mine = &race.entrants[me];
        let finished = mine.finish_time.filter(|t| *t < f32::MAX);
        if let (Some(total), Some(best), None) = (finished, mine.best_lap, self.autopilot.as_ref()) {
            let tk = track_key(map_index, race.opts.layout);
            let weather = race.opts.weather.min(WEATHERS.len() - 1);
            let board = match race.mode {
                Mode::Race => {
                    let opp = race.entrants.len() - 1;
                    let (len_key, len_label) = if race.opts.minutes > 0 { (format!("{}m", race.opts.minutes), format!("{} min", race.opts.minutes)) } else { (race.laps.to_string(), format!("{} tour{}", race.laps, if race.laps > 1 { "s" } else { "" })) };
                    Some((format!("{tk}|course-{len_key}-{difficulty}-{opp}-{weather}"), format!("Course · {len_label} · {} · {opp} IA · {}", DIFFICULTIES[difficulty].0, WEATHERS[weather]), false))
                }
                Mode::TimeTrial => Some((format!("{tk}|chrono-{weather}"), format!("Contre-la-montre · {}", WEATHERS[weather]), true)),
                Mode::Stage => Some((format!("{tk}|speciale-{weather}"), format!("Spéciale · {}", WEATHERS[weather]), true)),
                _ => None,
            };
            if let Some((key, label, by_lap)) = board {
                let date = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let score = Score { name: self.profile.name.clone(), car: mine.setup.car, levels: mine.setup.levels, tune: mine.setup.tune, position, total, best, date };
                self.board_rank = self.profile.offer_score(&key, &label, by_lap, score);
                if let Some(r) = self.board_rank {
                    lines.push(format!("Classement local : {} sur {}", ordinal(r), label));
                }
            }
        }
        self.save();
        let rows = order
            .iter()
            .map(|&i| {
                let e = &race.entrants[i];
                ResultRow { name: e.setup.name.clone(), car: e.setup.car, paint: e.setup.paint, time: e.finish_time.filter(|t| *t < f32::MAX), best: e.best_lap, mine: i == me }
            })
            .collect();
        let stage = (race.mode == Mode::Stage).then(|| {
            let time = race.entrants[me].finish_time.filter(|t| *t < f32::MAX);
            let won = match (time, race.targets) {
                (Some(t), Some(g)) => medal(t, &g),
                _ => 0,
            };
            StageResult { time, medal: won, targets: race.targets, penalty: race.penalty, record: self.lap_record, metres: race.world.track.stage() }
        });
        self.lap_record = false;
        self.outcome = Some(Outcome { rows, position, prize, lines, stage });
        if let Some(Net::Host(h)) = &mut self.net {
            h.end_race();
        }
        // kept for "Revoir la course" and "Enregistrer le replay"
        self.finished = Some(race);
        self.replay_saved = false;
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
        let timed = self.finished.as_ref().is_some_and(|r| r.opts.minutes > 0);
        let w = 860.0 * s;
        let x = 60.0 * s;
        let top = 180.0 * s;
        if let Some(st) = &o.stage {
            let road = self.finished.as_ref().map_or("", |r| r.world.map.name);
            title("Résultats", &format!("Spéciale · {road}"));
            self.money_corner();
            draw_stage_card(st, x, top, w);
            let ly = top + 300.0 * s;
            for (k, l) in o.lines.iter().enumerate() {
                text(l, x, ly + k as f32 * 28.0 * s, 21.0 * s, WHITE);
            }
            text(&format!("Gain total : +{}", fmt_money(o.prize)), x, ly + o.lines.len() as f32 * 28.0 * s + 10.0 * s, 30.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        } else {
        title("Résultats", &format!("Vous terminez {}", ordinal(o.position)));
        self.money_corner();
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
            // a timed race: the clock is the same for everybody, the laps tell
            let laps = if timed { self.finished.as_ref().and_then(|f| f.entrants.iter().find(|e| e.setup.name == r.name)).map(|e| e.laps_done) } else { None };
            let t = match (r.time, laps) {
                (Some(t), Some(l)) => format!("{} · {l} t.", fmt_time(t)),
                (Some(t), None) => fmt_time(t),
                _ => "—".into(),
            };
            text(&t, x + 560.0 * s, y, 19.0 * s, WHITE);
            text(&r.best.map_or("—".into(), fmt_time), x + 700.0 * s, y, 19.0 * s, DIM);
        }
        let ly = top + 80.0 * s + 40.0 * s * o.rows.len() as f32;
        for (k, l) in o.lines.iter().enumerate() {
            text(l, x, ly + 30.0 * s + k as f32 * 28.0 * s, 21.0 * s, WHITE);
        }
        text(&format!("Gain total : +{}", fmt_money(o.prize)), x, ly + 30.0 * s + o.lines.len() as f32 * 28.0 * s + 10.0 * s, 30.0 * s, Color::new(1.0, 0.85, 0.3, 1.0));
        }
        #[derive(Clone, Copy, PartialEq)]
        enum R {
            Lobby,
            LeaveOnline,
            Replay,
            Save,
            Table,
            Next,
            Restart,
            Garage,
        }
        let champ = self.champ.as_ref().map(|c| c.done());
        let mut rows: Vec<(Row, R)> = Vec::new();
        if online {
            rows.push((Row::button("Retour au salon"), R::Lobby));
        } else if champ.is_some() {
            rows.push((Row::button("Classement du championnat"), R::Table));
        } else {
            rows.push((Row::button("Continuer"), R::Next));
            rows.push((Row::button("Recommencer"), R::Restart));
        }
        rows.push((Row::button("Revoir la course").disabled(self.finished.is_none()), R::Replay));
        let save_label = if self.replay_saved { "Replay enregistré ✔" } else { "Enregistrer le replay" };
        rows.push((Row::button(save_label).disabled(self.finished.is_none() || self.replay_saved), R::Save));
        if online {
            rows.push((Row::button("Quitter la partie"), R::LeaveOnline));
        } else if champ.is_none() {
            rows.push((Row::button("Garage"), R::Garage));
        }
        let ids: Vec<R> = rows.iter().map(|r| r.1).collect();
        let rows: Vec<Row> = rows.into_iter().map(|r| r.0).collect();
        let my = screen_height() - 60.0 * s - rows.len() as f32 * 46.0 * s;
        let Some((i, a)) = self.menu.run(&rows, x, my, 420.0 * s, nav) else { return };
        let back = a == Action::Back;
        if a != Action::Activate && !back {
            return;
        }
        let id = if back { ids[0] } else { ids[i] };
        match id {
            R::Lobby => self.go(Screen::Lobby),
            R::LeaveOnline => self.leave_online(None),
            R::Table => self.go(Screen::Championship),
            R::Next => self.go(Screen::Solo),
            R::Restart => self.start_solo(),
            R::Replay => {
                if let Some(r) = self.finished.as_mut() {
                    r.start_replay();
                    self.replay_speed = 2;
                    self.replay_paused = false;
                    self.go(Screen::Replay);
                }
            }
            R::Save => self.save_replay(),
            R::Garage => {
                self.garage_car = self.profile.car;
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                self.go(Screen::Garage);
            }
        }
    }

    /// Saves the last race into the replay library.
    fn save_replay(&mut self) {
        let Some(race) = self.finished.as_ref() else { return };
        let map = map_of(race);
        let mode = match race.mode {
            Mode::Race => "Course",
            Mode::TimeTrial => "Contre-la-montre",
            Mode::Training => "Entraînement",
            Mode::Online => "En ligne",
            Mode::Stage => "Spéciale",
        };
        let place = match self.outcome.as_ref() {
            Some(Outcome { stage: Some(st), .. }) => st.time.map_or(String::new(), |t| format!(" · {}", fmt_time(t))),
            Some(o) => format!(" · {} place", ordinal_place(o.position)),
            None => String::new(),
        };
        let name = all_maps()[map].name;
        let date = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let file = race.to_replay(map, format!("{name} · {mode}{place}"), date);
        let saved = ReplayFile::dir().ok_or_else(|| "aucun dossier de données".to_string()).and_then(|dir| file.save_in(&dir, &file.file_name(name)));
        match saved {
            Ok(_) => {
                self.replay_saved = true;
                self.say("Replay enregistré (menu principal → Replays)");
            }
            Err(e) => self.message = (format!("Replay non enregistré : {e}"), 0.0),
        }
    }

    fn open_replays(&mut self) {
        self.replays = ReplayFile::dir().map(|d| list_replays(&d)).unwrap_or_default();
        self.replay_action = 0;
        self.go(Screen::Replays);
    }

    /// The replay library: watch, export to the Downloads folder, delete; import.
    fn replays_screen(&mut self, nav: Nav) {
        const SHOWN: usize = 10;
        const ACTIONS: [&str; 3] = ["Regarder", "Exporter vers Téléchargements", "Supprimer"];
        let s = scale();
        title("Replays", "Les courses enregistrées depuis l'écran des résultats");
        let shown = self.replays.len().min(SHOWN);
        let sel = self.menu.sel;
        let mut rows: Vec<Row> = self.replays[..shown]
            .iter()
            .enumerate()
            .map(|(k, e)| {
                let value = if k == sel { ACTIONS[self.replay_action].to_string() } else { fmt_time(e.duration) };
                Row::value(format!("{}   {}", short_date(e.date), e.title), value)
            })
            .collect();
        rows.push(Row::button("Importer depuis Téléchargements"));
        rows.push(Row::button("Retour"));
        if self.replays.is_empty() {
            text("Aucun replay : terminez une course, puis « Enregistrer le replay ».", 60.0 * s, 190.0 * s, 20.0 * s, DIM);
        }
        let top = if self.replays.is_empty() { 220.0 } else { 170.0 };
        self.menu.row = 40.0;
        let action = self.menu.run(&rows, 60.0 * s, top * s, 1000.0 * s, nav);
        let more = self.replays.len().saturating_sub(SHOWN);
        if more > 0 {
            text(&format!("+ {more} plus ancien{} dans le dossier des replays", if more > 1 { "s" } else { "" }), 60.0 * s, (top + 40.0 * rows.len() as f32 + 30.0) * s, 18.0 * s, DIM);
        }
        if let Some(dir) = ReplayFile::dir() {
            text(&format!("Dossier : {}", dir.display()), 60.0 * s, screen_height() - 60.0 * s, 16.0 * s, DIM);
        }
        hint("Gauche / droite : action   ·   Entrée : valider   ·   Échap : retour");
        let Some((i, a)) = action else { return };
        match (i, a) {
            (_, Action::Back) => self.go(Screen::Main),
            (k, Action::Adjust(d)) if k < shown => self.replay_action = (self.replay_action as i32 + d).rem_euclid(ACTIONS.len() as i32) as usize,
            (k, Action::Activate) if k < shown => {
                let entry = self.replays[k].clone();
                match self.replay_action {
                    0 => match ReplayFile::load(&entry.path) {
                        Ok(f) => {
                            let mut race = Race::from_replay(&f, self.profile.settings.quality);
                            race.fov = self.profile.settings.fov;
                            race.cam_mode = self.profile.settings.camera;
                            race.world.view = crate::world::VIEW_DISTANCES[self.profile.settings.view_distance.min(2)];
                            self.watching = Some(race);
                            self.replay_speed = 2;
                            self.replay_paused = false;
                            self.go(Screen::Replay);
                        }
                        Err(e) => self.message = (format!("Replay illisible : {e}"), 0.0),
                    },
                    1 => {
                        let done = downloads_dir().ok_or_else(|| "dossier Téléchargements introuvable".to_string()).and_then(|dl| {
                            std::fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
                            let to = dl.join(entry.path.file_name().unwrap_or_default());
                            std::fs::copy(&entry.path, &to).map_err(|e| e.to_string())?;
                            Ok(to)
                        });
                        match done {
                            Ok(to) => self.say(format!("Exporté : {}", to.display())),
                            Err(e) => self.message = (format!("Export impossible : {e}"), 0.0),
                        }
                    }
                    _ => {
                        match std::fs::remove_file(&entry.path) {
                            Ok(()) => self.say("Replay supprimé"),
                            Err(e) => self.message = (format!("Suppression impossible : {e}"), 0.0),
                        }
                        self.replays = ReplayFile::dir().map(|d| list_replays(&d)).unwrap_or_default();
                        self.replay_action = 0;
                    }
                }
            }
            (k, Action::Activate) if k == shown => {
                let done = match (downloads_dir(), ReplayFile::dir()) {
                    (Some(dl), Some(lib)) => import_from(&dl, &lib).map(|n| (n, dl)),
                    _ => Err("dossier introuvable".into()),
                };
                match done {
                    Ok((0, dl)) => self.say(format!("Aucun nouveau replay (.{REPLAY_EXT}) dans {}", dl.display())),
                    Ok((n, _)) => self.say(format!("{n} replay{} importé{}", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" })),
                    Err(e) => self.message = (format!("Import impossible : {e}"), 0.0),
                }
                self.replays = ReplayFile::dir().map(|d| list_replays(&d)).unwrap_or_default();
            }
            (_, Action::Activate) => self.go(Screen::Main),
            _ => {}
        }
    }

    /// The championship table between two rounds, and at the end.
    fn championship(&mut self, nav: Nav) {
        let s = scale();
        let Some(c) = &self.champ else {
            self.go(Screen::Solo);
            return;
        };
        let done = c.done();
        let sub = if done { format!("Terminé · {} manches", c.rounds.len()) } else { format!("Après {} manche{} sur {}", c.round, if c.round > 1 { "s" } else { "" }, c.rounds.len()) };
        title("Championnat", &sub);
        self.money_corner();
        let x = 60.0 * s;
        let top = 180.0 * s;
        let w = 760.0 * s;
        let table = c.ranked();
        panel(x, top, w, 50.0 * s + 40.0 * s * table.len() as f32, 0.75);
        for (label, cx) in [("POS", 20.0), ("PILOTE", 90.0), ("VOITURE", 320.0), ("VICTOIRES", 480.0), ("MANCHE", 590.0), ("POINTS", 680.0)] {
            text(label, x + cx * s, top + 32.0 * s, 16.0 * s, ACCENT);
        }
        for (k, r) in table.iter().enumerate() {
            let y = top + 74.0 * s + k as f32 * 40.0 * s;
            if r.mine {
                draw_rectangle(x, y - 26.0 * s, w, 36.0 * s, with_alpha(ACCENT, 0.25));
            }
            let (pr, pg, pb) = PAINTS[r.paint % PAINTS.len()];
            draw_rectangle(x + 64.0 * s, y - 18.0 * s, 8.0 * s, 22.0 * s, Color::from_rgba(pr, pg, pb, 255));
            text(&ordinal(k + 1), x + 20.0 * s, y, 20.0 * s, if k == 0 { Color::new(1.0, 0.82, 0.25, 1.0) } else { WHITE });
            text(&r.name, x + 90.0 * s, y, 20.0 * s, WHITE);
            text(all_specs()[r.car.min(CAR_COUNT - 1)].name, x + 320.0 * s, y, 18.0 * s, DIM);
            text(&r.wins.to_string(), x + 500.0 * s, y, 19.0 * s, DIM);
            text(&if r.last > 0 { format!("+{}", r.last) } else { "—".into() }, x + 590.0 * s, y, 19.0 * s, DIM);
            text(&r.points.to_string(), x + 680.0 * s, y, 22.0 * s, WHITE);
        }
        // the rounds, the next one marked
        let rx = x + w + 40.0 * s;
        let rw = (screen_width() - rx - 40.0 * s).min(420.0 * s);
        if rw > 200.0 * s {
            panel(rx, top, rw, 50.0 * s + 34.0 * s * c.rounds.len() as f32, 0.7);
            text("MANCHES", rx + 20.0 * s, top + 32.0 * s, 16.0 * s, ACCENT);
            for (k, (map, layout)) in c.rounds.iter().enumerate() {
                let y = top + 70.0 * s + k as f32 * 34.0 * s;
                let (mark, col) = if k < c.round { ("✓", DIM) } else if k == c.round { ("▶", WHITE) } else { ("·", DIM) };
                text(mark, rx + 20.0 * s, y, 18.0 * s, if k == c.round { ACCENT } else { col });
                text(&format!("{} · {}", all_maps()[*map].name, layout.label()), rx + 46.0 * s, y, 18.0 * s, col);
            }
        }
        let points = CHAMP_POINTS.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("-");
        let bonus = CHAMP_BONUS.iter().map(|b| fmt_money((*b as f32 * DIFFICULTIES[c.difficulty].3).round() as u32)).collect::<Vec<_>>().join(" / ");
        let info_y = top + 80.0 * s + 40.0 * s * table.len() as f32;
        text(&format!("Points par manche : {points}   ·   Primes finales (1er / 2e / 3e) : {bonus}"), x, info_y, 18.0 * s, DIM);
        let next = if done { None } else { c.rounds.get(c.round).copied() };
        let rows = match next {
            Some((map, layout)) => vec![Row::button(format!("Manche suivante : {} · {}", all_maps()[map].name, layout.label())), Row::button("Garage (pièces et préparation)"), Row::button("Abandonner le championnat")],
            None => vec![Row::button("Terminer")],
        };
        let my = screen_height() - 60.0 * s - rows.len() as f32 * 46.0 * s;
        let Some((i, a)) = self.menu.run(&rows, x, my, 560.0 * s, nav) else { return };
        match (done, i, a) {
            (true, _, Action::Activate | Action::Back) => {
                self.champ = None;
                self.go(Screen::Solo);
            }
            (false, 0, Action::Activate) => self.champ_round(),
            (false, 1, Action::Activate) => {
                self.garage_car = self.profile.car;
                self.garage_cursor = self.profile.garage[self.garage_car].equipped;
                self.go(Screen::Garage);
            }
            (false, 2, Action::Activate) => {
                self.champ = None;
                self.say("Championnat abandonné");
                self.go(Screen::Solo);
            }
            _ => {}
        }
    }

    /// Plays the last race back: any car, any speed, any camera.
    fn replay_frame(&mut self, dt: f32, nav: Nav) {
        let s = scale();
        let library = self.watching.is_some();
        let race = if library { self.watching.as_mut() } else { self.finished.as_mut() };
        let Some(race) = race else {
            self.go(Screen::Results);
            return;
        };
        if race.replay.is_none() {
            race.start_replay();
        }
        let n = race.entrants.len().max(1);
        if nav.left {
            race.replay_focus = (race.replay_focus + n - 1) % n;
        }
        if nav.right {
            race.replay_focus = (race.replay_focus + 1) % n;
        }
        if nav.up {
            self.replay_speed = (self.replay_speed + 1).min(REPLAY_SPEEDS.len() - 1);
        }
        if nav.down {
            self.replay_speed = self.replay_speed.saturating_sub(1);
        }
        if nav.ok || is_key_pressed(KeyCode::Space) {
            self.replay_paused = !self.replay_paused;
        }
        if is_key_pressed(KeyCode::C) {
            race.cam_mode = (race.cam_mode + 1) % crate::race::CAMERA_NAMES.len();
        }
        if is_key_pressed(KeyCode::Home) || is_key_pressed(KeyCode::R) {
            race.replay = Some(0.0);
        }
        let duration = race.recording.duration();
        let speed = if self.replay_paused { 0.0 } else { REPLAY_SPEEDS[self.replay_speed] };
        if let Some(t) = race.replay.as_mut() {
            *t = (*t + dt * speed).min(duration);
        }
        race.replay_update(dt * speed.max(0.05));
        race.draw(&mut self.batch, &mut self.glows, &self.sprite);

        // bar at the bottom: who, when, how fast
        let t = race.replay.unwrap_or(0.0);
        let (w, h) = (screen_width(), screen_height());
        panel(20.0 * s, h - 120.0 * s, w - 40.0 * s, 100.0 * s, 0.7);
        let e = &race.entrants[race.replay_focus.min(n - 1)];
        let (pr, pg, pb) = PAINTS[e.setup.paint % PAINTS.len()];
        draw_rectangle(40.0 * s, h - 104.0 * s, 8.0 * s, 26.0 * s, Color::from_rgba(pr, pg, pb, 255));
        text(&format!("REPLAY · {} · {}", e.setup.name, all_specs()[e.setup.car].name), 58.0 * s, h - 84.0 * s, 24.0 * s, WHITE);
        let state = if self.replay_paused { "pause".to_string() } else { format!("×{}", REPLAY_SPEEDS[self.replay_speed]) };
        text_right(&format!("{} / {}   {state}", fmt_time(t), fmt_time(duration)), w - 40.0 * s, h - 84.0 * s, 22.0 * s, WHITE);
        let (bx, bw) = (40.0 * s, w - 80.0 * s);
        draw_rectangle(bx, h - 64.0 * s, bw, 6.0 * s, Color::new(1.0, 1.0, 1.0, 0.2));
        draw_rectangle(bx, h - 64.0 * s, bw * (t / duration.max(0.01)).clamp(0.0, 1.0), 6.0 * s, ACCENT);
        text(&format!("Gauche / droite : voiture   ·   Haut / bas : vitesse   ·   Espace : pause   ·   C : caméra ({})   ·   R : début   ·   Échap : retour", crate::race::CAMERA_NAMES[race.cam_mode]), 40.0 * s, h - 32.0 * s, 16.0 * s, DIM);
        if nav.back {
            race.replay = None;
            if library {
                self.watching = None;
                self.go(Screen::Replays);
            } else {
                self.go(Screen::Results);
            }
        }
    }

    // ================================================================ benchmark

    /// TORQUE_BENCH: a race on circuit `map` with the AI driving, or a rally
    /// stage on a road (`map` past the circuits), chase camera; returns the size
    /// of its scenery (vertices, triangles).
    pub fn bench_race(&mut self, map: usize) -> (usize, usize) {
        self.autopilot.get_or_insert_with(|| AiDriver::new(0.95, 0.0));
        self.solo = SoloSetup { kind: RACE, map, trace: 0, width: 0, rolling: false, opponents: 5, weather: 0, ..self.solo };
        if map >= MAP_COUNT {
            self.solo = SoloSetup { kind: STAGE, map: 0, road: map - MAP_COUNT, road_reverse: false, ..self.solo };
        }
        self.start_solo();
        if let Some(r) = self.race.as_mut() {
            r.cam_mode = 0;
        }
        self.race.as_ref().map_or((0, 0), |r| r.world.scene_size())
    }

    /// TORQUE_BENCH: car `car` on the garage turntable.
    pub fn bench_garage(&mut self, car: usize) {
        if self.screen != Screen::Garage {
            self.race = None;
            self.go(Screen::Garage);
        }
        self.garage_car = car;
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
                self.menu.sel = 3;
                None
            }
            160 => Some("garage"),
            161 => {
                // the paint shop: a rally car in a two-colour livery, gravel wheels, yellow lamps
                self.garage_car = 3;
                self.profile.garage[3].livery = Livery { paint2: 7, design: 4, rims: 3, rim_color: 4, lights: 2, number: 5, wing: 4, kit: 2, calipers: 2, ..Livery::default() };
                self.go(Screen::Paint);
                self.menu.sel = 3;
                None
            }
            164 => Some("paint"),
            165 => {
                self.garage_car = 4;
                self.profile.garage[4].livery = Livery { paint2: 2, design: 2, rims: 1, rim_color: 3, lights: 1, number: 0, wing: 3, kit: 1, tyres: 1, ..Livery::default() };
                None
            }
            167 => Some("paint-aster"),
            168 => {
                self.garage_car = 5;
                self.paint_night = true;
                self.profile.garage[5].livery = Livery { paint2: 8, design: 3, rims: 2, rim_color: 1, lights: 2, number: 16, kit: 2, tyres: 2, interior: 2, wheel: 2, ..Livery::default() };
                None
            }
            169 => {
                self.paint_night = false;
                Some("paint-kestrel")
            }
            170 => {
                // the parts: the Aster with a GT wing and the sport kit, looking at the engine swaps
                self.garage_car = 4;
                self.parts_engine = 3;
                self.go(Screen::Parts);
                self.menu.sel = 4;
                None
            }
            172 => Some("parts"),
            173 => {
                self.go(Screen::Solo);
                self.solo.map = 1;
                self.solo.trace = 3;
                None
            }
            210 => Some("solo"),
            215 => {
                self.go(Screen::SoloOptions);
                self.menu.sel = 3;
                None
            }
            240 => Some("solo-options"),
            250 => {
                self.solo.kind = RACE;
                self.solo.map = 0;
                self.solo.trace = 0;
                self.start_solo();
                None
            }
            520 => Some("race-night-start"),
            900 => Some("race-night"),
            910 => {
                // rain, and the braking markers
                self.solo.map = 1;
                self.solo.weather = 2;
                self.solo.assists = 3;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = 1;
                }
                None
            }
            1400 => Some("race-mountain-rain"),
            1410 => {
                // reversed, alternative section, wide, rolling start
                self.solo.map = 2;
                self.solo.weather = 0;
                self.solo.assists = 0;
                self.solo.trace = 3;
                self.solo.width = 1;
                self.solo.rolling = true;
                self.start_solo();
                None
            }
            1900 => Some("race-canyon-variant"),
            1910 => {
                if let Some(idx) = self.race.as_ref().map(map_of) {
                    self.finish_race(idx);
                }
                None
            }
            1960 => Some("results"),
            1961 => {
                self.save_replay();
                None
            }
            1962 => {
                self.open_replays();
                None
            }
            1964 => Some("replays"),
            1965 => {
                if let Some(r) = self.finished.as_mut() {
                    r.start_replay();
                    r.replay = Some(4.0);
                    r.replay_focus = 1;
                    self.replay_speed = 2;
                    self.replay_paused = false;
                    self.go(Screen::Replay);
                }
                None
            }
            2060 => Some("replay"),
            2070 => {
                self.solo = SoloSetup { trace: 0, width: 0, rolling: false, ..self.solo };
                self.go(Screen::Settings);
                self.settings_page = KEYS_PAGE;
                self.menu.sel = 2;
                self.bind_slot = 1;
                None
            }
            2100 => Some("settings-keys"),
            2102 => {
                self.settings_page = PAD_PAGE;
                self.menu.sel = 4;
                self.bind_slot = 1;
                None
            }
            2108 => Some("settings-pad"),
            2110 => {
                self.go(Screen::Settings);
                self.settings_page = 1;
                None
            }
            2140 => Some("settings-graphics"),
            2150 => {
                self.go(Screen::Settings);
                self.settings_page = 4;
                None
            }
            2180 => Some("settings-wheel"),
            2190 => {
                self.solo.kind = TRAINING;
                self.solo.map = 1;
                self.start_solo();
                None
            }
            2500 => Some("training"),
            2510 => {
                self.paused = true;
                self.pause_menu = Menu::new();
                self.pause_menu.sel = 2;
                None
            }
            2540 => Some("pause"),
            2550 => {
                self.in_settings = true;
                self.settings_page = 0;
                self.menu = Menu::new();
                None
            }
            2580 => Some("pause-settings"),
            2590 => {
                self.solo.kind = CHAMPIONSHIP;
                self.solo.opponents = 5;
                self.solo.rounds = 2 * MAP_COUNT;
                self.solo.map = 0;
                self.start_solo();
                None
            }
            2800 => {
                if let Some(idx) = self.race.as_ref().map(map_of) {
                    self.finish_race(idx);
                }
                None
            }
            2850 => Some("championship-results"),
            2860 => {
                self.go(Screen::Championship);
                None
            }
            2900 => Some("championship"),
            2910 => {
                self.champ = None;
                self.go(Screen::Multi);
                None
            }
            3000 => Some("multi"),
            3010 => {
                // the long stages, with the frames per second and the chunks drawn
                self.profile.settings.show_fps = true;
                // in the rally car, against the other cars
                self.profile.car = 3;
                self.solo = SoloSetup { kind: RACE, map: 3, trace: 0, width: 0, rolling: false, rounds: MAP_COUNT, ..self.solo };
                self.start_solo();
                None
            }
            3700 => Some("race-combes"),
            3710 => {
                self.solo.map = 4;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = 1;
                }
                None
            }
            4400 => Some("race-snow"),
            4410 => {
                // from the driver's seat, on the mountain road
                self.profile.car = 4;
                self.solo.map = 1;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = crate::race::COCKPIT;
                }
                None
            }
            5710 => Some("cockpit"),
            5720 => {
                self.profile.car = 5;
                self.solo.map = 4;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = crate::race::COCKPIT;
                }
                None
            }
            7020 => Some("cockpit-snow"),
            7030 => {
                // the end-of-race film: the player is let through the line
                if let Some(r) = self.race.as_mut() {
                    if let Some(p) = r.player {
                        let t = r.clock;
                        r.entrants[p].finish_time = Some(t);
                        r.entrants[p].best_lap.get_or_insert(t);
                    }
                }
                None
            }
            7400 => Some("film"),
            7900 => Some("film-roadside"),
            7910 => {
                // a replay from the library, played back
                self.race = None;
                self.open_replays();
                if let Some(f) = self.replays.first().and_then(|e| ReplayFile::load(&e.path).ok()) {
                    let mut race = Race::from_replay(&f, self.profile.settings.quality);
                    race.replay = Some(20.0);
                    race.cam_mode = 1;
                    self.watching = Some(race);
                    self.replay_speed = 2;
                    self.go(Screen::Replay);
                }
                None
            }
            8100 => Some("replay-library"),
            8110 => {
                // the rally stages: the menu on the docks road
                self.watching = None;
                self.profile.car = 1;
                self.solo = SoloSetup { kind: STAGE, road: 1, road_reverse: false, ..self.solo };
                self.go(Screen::Solo);
                self.menu.sel = 1;
                None
            }
            8140 => Some("solo-stage"),
            8150 => {
                // the mountain road at dusk, the AI at the wheel
                self.tour_mark = None;
                self.solo.road = 0;
                self.start_solo();
                None
            }
            8600 => Some("stage-lacets"),
            f if (8610..11500).contains(&f) && self.caught_split(f) => Some("stage-split"),
            11500 if self.tour_mark.is_none() => Some("stage-split"),
            11510 => {
                // the docks at night, from the far chase camera
                self.solo.road = 1;
                self.start_solo();
                if let Some(r) = self.race.as_mut() {
                    r.cam_mode = 1;
                }
                None
            }
            12100 => {
                // put back on the road: five seconds lost
                if let Some(r) = self.race.as_mut() {
                    if let Some(p) = r.player {
                        r.respawn(p);
                    }
                }
                None
            }
            12130 => Some("stage-penalty"),
            12140 => {
                // the canyon road the other way round, in the rally car, to the finish
                self.tour_mark = None;
                self.profile.car = 3;
                self.solo.road = 2;
                self.solo.road_reverse = true;
                self.start_solo();
                None
            }
            12600 => Some("stage-canyon"),
            f if (12610..20000).contains(&f) && self.tour_finished(f, 20) => Some("stage-finish"),
            f if (12610..20000).contains(&f) && self.tour_finished(f, 290) => Some("stage-film"),
            f if (12610..20000).contains(&f) && self.tour_finished(f, 400) => {
                if let Some(idx) = self.race.as_ref().map(map_of) {
                    self.finish_race(idx);
                }
                None
            }
            f if (12610..20000).contains(&f) && self.tour_finished(f, 450) => Some("stage-results"),
            f if (12610..20000).contains(&f) && self.tour_finished(f, 460) => Some("end"),
            20000 => Some("end"),
            _ => None,
        }
    }

    /// Screenshot tour: true `after` frames after the player crossed the
    /// finish of the stage.
    fn tour_finished(&mut self, frame: u32, after: u32) -> bool {
        if self.tour_mark.is_none() && self.race.as_ref().is_some_and(|r| r.player_finished()) {
            self.tour_mark = Some(frame);
        }
        self.tour_mark.is_some_and(|m| frame == m + after)
    }

    /// Screenshot tour: true half a second after the player's first split
    /// time of the stage, while its message is on screen.
    fn caught_split(&mut self, frame: u32) -> bool {
        if self.tour_mark.is_none() && self.race.as_ref().is_some_and(|r| r.sectors[0].is_some()) {
            self.tour_mark = Some(frame);
        }
        self.tour_mark == Some(frame.saturating_sub(30))
    }
}

/// The rounds of a championship: each circuit once with the chosen layout,
/// then (6 rounds) each circuit again the other way round.
fn champ_rounds(count: usize, base: Layout) -> Vec<(usize, Layout)> {
    let mut rounds: Vec<(usize, Layout)> = (0..MAP_COUNT).map(|m| (m, base)).collect();
    if count > MAP_COUNT {
        rounds.extend((0..MAP_COUNT).map(|m| (m, Layout { reverse: !base.reverse, ..base })));
    }
    rounds
}

/// "1ra" -> (1, reversed with the alternative section).
fn parse_track_key(tk: &str) -> (usize, Layout) {
    let map = tk.chars().next().and_then(|c| c.to_digit(10)).map_or(0, |d| (d as usize).min(crate::maps::ALL_MAPS - 1));
    (map, Layout::from_code(tk.get(1..).unwrap_or("")))
}

/// Index of the race's circuit in `all_maps()`.
fn map_of(race: &Race) -> usize {
    all_maps().iter().position(|m| std::ptr::eq(m, race.world.map)).unwrap_or(0)
}

/// (car, levels, preparation, circuit) of a garage estimate.
type EstimateKey = (usize, Levels, usize, usize);

/// The garage's lap estimates, worked out on a thread of their own so that
/// moving through the parts never stalls a frame.
struct Estimator {
    jobs: std::sync::mpsc::Sender<(EstimateKey, crate::physics::CarParams)>,
    done: std::sync::mpsc::Receiver<(EstimateKey, (f32, f32))>,
    pending: HashSet<EstimateKey>,
}

impl Estimator {
    fn new() -> Estimator {
        let (jobs, todo) = std::sync::mpsc::channel::<(EstimateKey, crate::physics::CarParams)>();
        let (out, done) = std::sync::mpsc::channel();
        // if the thread cannot start, `jobs` fails to send and the estimate is made in the frame
        let _ = std::thread::Builder::new().name("estimates".into()).spawn(move || {
            let tracks: Vec<Track> = all_maps()[..MAP_COUNT].iter().map(|m| Track::new(&m.shape, m.width)).collect();
            for (key, params) in todo {
                if out.send((key, estimate_lap(&tracks[key.3], key.3, &params))).is_err() {
                    break;
                }
            }
        });
        Estimator { jobs, done, pending: HashSet::new() }
    }
}

/// A lap by the AI at 0.95 on circuit `map`, and the speed in its tightest corner (km/h).
fn estimate_lap(track: &Track, map: usize, params: &crate::physics::CarParams) -> (f32, f32) {
    let m = &all_maps()[map];
    let (lap, _, _) = lap_time(track, m.road, m.off_road, params, 0.95, 0.0);
    let corner = (road_grip(params, m.road) * 9.81 * track.tightest_radius()).sqrt() * 3.6;
    (lap, corner)
}
