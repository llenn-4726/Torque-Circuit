//! One race: the grid, the countdown, physics for every car, laps and
//! checkpoints, standings, collisions (cars, scenery, guard rails), smoke,
//! dust and skid marks, and the camera.

use crate::ai::{road_grip, wrap_angle, AiDriver};
use crate::carmesh::{tailpipes, Tip};
use crate::cars::{all_specs, build_tuned, fit_parts, Handling, Levels, Livery};
use crate::stage::PENALTY;
use crate::gfx::{to3, with_alpha, Batch, Billboards};
use crate::maps::all_maps;
use crate::physics::{Car, Gearbox, Input, Shift, Surface};
use crate::replay::{Frame, Ghost, LapRecorder, Recording, ReplayCar, ReplayFile, MAX_RECORDING, REPLAY_VERSION, SAMPLE_EVERY};
use crate::track::{Layout, Rng, TrackPos, CHECKPOINTS};
use crate::world::{body_matrix, draw_car, dust_color, grid_slot, CarPose, Cockpit, World, RAIL_GAP};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;

pub const PHYSICS_DT: f32 = 1.0 / 240.0;
/// Countdown length before the lights go out (s).
pub const COUNTDOWN: f32 = 4.0;
pub const CAMERA_NAMES: [&str; 4] = ["Poursuite", "Poursuite loin", "Capot", "Cockpit"];
/// The camera in the driver's seat.
pub const COCKPIT: usize = 3;
/// Prize money by finishing position (race against the AI or online).
pub const PRIZES: [u32; 6] = [1500, 1000, 700, 450, 300, 200];

/// Weather choices, in the order of `RaceOptions::weather`.
pub const WEATHERS: [&str; 4] = ["Sec", "Humide", "Pluie", "Variable"];
/// Rolling start: speed limit of the formation before the lights go out (m/s).
pub const ROLLING_SPEED: f32 = 16.0;
/// Rolling start: the grid stands this much further back (m).
pub const ROLLING_BACK: f32 = 70.0;
/// A lap is timed in three sectors, at the thirds of the track.
pub const SECTORS: usize = 3;
/// A car this close to the racing line (m) drives on the rubbered, drier line.
pub const LINE_WIDTH: f32 = 2.0;

/// The race setup options besides the circuit, the cars and the length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceOptions {
    pub layout: Layout,
    /// index in `WEATHERS`
    pub weather: usize,
    /// a rolling start behind a speed limit instead of a standing start
    pub rolling: bool,
    /// cars hit each other (else they drive through)
    pub collisions: bool,
    /// > 0: a timed race of this many minutes (plus the lap the leader is on)
    pub minutes: usize,
    /// assists: braking hints, anti-lock brakes, traction control
    pub markers: bool,
    pub abs: bool,
    pub tc: bool,
    /// time trial: race against the ghost of the record lap
    pub ghost: bool,
}

impl Default for RaceOptions {
    fn default() -> Self {
        RaceOptions { layout: Layout::default(), weather: 0, rolling: false, collisions: true, minutes: 0, markers: false, abs: false, tc: false, ghost: true }
    }
}

/// Track conditions: rain falling, water on the road, the racing line that
/// dries first, and rubber laid down by the cars.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub kind: usize,
    /// 0..1, rain falling now
    pub rain: f32,
    /// 0..1, water on the road
    pub wet: f32,
    /// 0..1, how much drier the racing line is than the rest
    pub line_dry: f32,
    /// 0..1, rubber on the racing line (laps driven)
    pub rubber: f32,
}

impl Weather {
    pub fn new(kind: usize) -> Weather {
        let kind = kind.min(WEATHERS.len() - 1);
        Weather { kind, rain: Weather::rain_at(kind, 0.0), wet: [0.0, 0.6, 0.9, 0.0][kind], line_dry: 0.0, rubber: 0.0 }
    }

    /// Rain falling at race time `t`: none, none, steady, or a shower every
    /// 5 minutes (it starts after about a minute and lasts two).
    pub fn rain_at(kind: usize, t: f32) -> f32 {
        match kind {
            2 => 1.0,
            3 => (1.8 * (TAU * (t.max(0.0) - 40.0) / 300.0).sin() - 0.5).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// The road gets wet in about 25 s of rain and dries in about 3 minutes;
    /// the racing line dries first, rain washes the rubber away.
    pub fn update(&mut self, clock: f32, dt: f32) {
        self.rain = Weather::rain_at(self.kind, clock);
        if self.rain > self.wet {
            self.wet += (self.rain - self.wet) * (dt / 25.0).min(1.0);
        } else {
            self.wet = (self.wet - dt / 200.0).max(self.rain);
        }
        if self.rain < 0.3 && self.wet > 0.0 {
            self.line_dry = (self.line_dry + dt / 60.0).min(0.6);
        } else if self.rain >= 0.3 {
            self.line_dry = (self.line_dry - dt / 20.0).max(0.0);
        }
        self.rubber = (self.rubber - dt * 0.01 * self.rain).max(0.0);
    }

    /// Grip factor on the road: water takes up to 28 % (15 % on a loose road),
    /// rubber gives up to 3 % on the line, loose gravel off the line takes 6 %.
    pub fn grip(&self, near_line: bool, loose: bool) -> f32 {
        let water = if near_line { self.wet * (1.0 - self.line_dry) } else { self.wet };
        let mut g = 1.0 - water * if loose { 0.15 } else { 0.28 };
        if near_line {
            g *= 1.0 + 0.03 * self.rubber;
        } else if loose {
            g *= 0.94;
        }
        g
    }

    /// Off the road: wet grass is slippery.
    pub fn off_grip(&self) -> f32 {
        1.0 - 0.25 * self.wet
    }
}

/// Surface `s` with its grip scaled.
fn scaled(s: Surface, k: f32) -> Surface {
    Surface { grip: s.grip * k, ..s }
}

/// What the braking hint shows: the next corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerHint {
    /// metres to the apex
    pub dist: f32,
    /// speed to take it at (km/h)
    pub kmh: f32,
    pub left: bool,
    /// metres before braking must start (<= 0: brake now)
    pub brake_in: f32,
    /// radius of the corner (m), for the pace notes
    pub radius: f32,
}

/// Prize for finishing at `position` (1 = winner): `PRIZES` times the
/// difficulty factor (1 online) times laps / 3, rounded to 10.
pub fn race_prize(position: usize, factor: f32, laps: usize) -> u32 {
    let base = PRIZES[(position.max(1) - 1).min(PRIZES.len() - 1)] as f32;
    (base * (factor * laps as f32 / 3.0) / 10.0).round() as u32 * 10
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    TimeTrial,
    Race,
    Online,
    /// free driving: no opponents, no countdown, no clock, no laps
    Training,
    /// a rally stage: alone on an open road from the start to the finish, against the clock
    Stage,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Driver {
    Player,
    Ai,
    /// a player on another computer: its state arrives over the network
    Remote,
}

/// Who takes part, as chosen in the menus or the online lobby.
#[derive(Clone, Debug)]
pub struct EntrantSetup {
    pub name: String,
    pub car: usize,
    pub paint: usize,
    /// secondary paint, design, rims, headlights
    pub livery: Livery,
    pub levels: Levels,
    pub driver: Driver,
    pub skill: f32,
    pub net_id: u8,
    /// chassis preparation (`cars::TUNES`)
    pub tune: usize,
    /// AI personality (`ai::STYLES`)
    pub style: usize,
}

pub struct RaceSetup {
    pub map: usize,
    pub laps: usize,
    pub mode: Mode,
    pub entrants: Vec<EntrantSetup>,
    pub handling: Handling,
    pub quality: usize,
    pub opts: RaceOptions,
    /// time trial: the record lap to race against
    pub ghost: Option<Ghost>,
}

/// Remote cars are shown this far in the past (seconds), between two known states.
pub const INTERP_DELAY: f32 = 0.1;
/// When states stop coming, a remote car goes on in a straight line this long at most.
pub const MAX_EXTRAPOLATION: f32 = 0.3;
/// States kept per remote car (a bit more than a second at 20 a second).
const SNAPS_KEPT: usize = 24;

/// A network state of a remote car; `ts` is the sender's race clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct NetState {
    pub pos: Vec2,
    pub vel: Vec2,
    pub heading: f32,
    pub yaw_rate: f32,
    pub steer: f32,
    pub braking: bool,
    pub slide: f32,
    pub progress: f32,
    pub ts: f32,
}

/// Where a remote car is at the sender's time `t`, from its states (oldest
/// first): between two states a cubic curve that matches both speeds, after
/// the last one a straight line for MAX_EXTRAPOLATION at most. A jump (back
/// on the road) is not smoothed. Returns the position and the heading.
pub fn sample_remote(snaps: &VecDeque<NetState>, t: f32) -> (Vec2, f32) {
    let (Some(first), Some(last)) = (snaps.front(), snaps.back()) else { return (Vec2::ZERO, 0.0) };
    if t <= first.ts {
        return (first.pos, first.heading);
    }
    if t >= last.ts {
        let a = (t - last.ts).min(MAX_EXTRAPOLATION);
        return (last.pos + last.vel * a, last.heading + last.yaw_rate * a);
    }
    let k = snaps.iter().rposition(|s| s.ts <= t).unwrap_or(0);
    let (s0, s1) = (&snaps[k], &snaps[(k + 1).min(snaps.len() - 1)]);
    let h = s1.ts - s0.ts;
    if h < 1e-4 {
        return (s1.pos, s1.heading);
    }
    let fastest = s0.vel.length().max(s1.vel.length());
    if s0.pos.distance(s1.pos) > fastest * h * 2.0 + 8.0 {
        return (s0.pos, s0.heading);
    }
    let u = (t - s0.ts) / h;
    let (u2, u3) = (u * u, u * u * u);
    let pos = s0.pos * (2.0 * u3 - 3.0 * u2 + 1.0) + s0.vel * (h * (u3 - 2.0 * u2 + u)) + s1.pos * (3.0 * u2 - 2.0 * u3) + s1.vel * (h * (u3 - u2));
    (pos, s0.heading + wrap_angle(s1.heading - s0.heading) * u)
}

pub struct Entrant {
    pub setup: EntrantSetup,
    pub car: Car,
    pub ai: AiDriver,
    pub tp: TrackPos,
    pub input: Input,
    pub started: bool,
    pub next_cp: usize,
    pub last_cp_index: usize,
    pub laps_done: usize,
    pub lap_start: f32,
    pub last_lap: Option<f32>,
    pub best_lap: Option<f32>,
    pub finish_time: Option<f32>,
    pub off_road: bool,
    pub wrong_way: bool,
    pub stuck: f32,
    pub wheel_spin: f32,
    pub roll: f32,
    pub pitch: f32,
    /// the ground under the car: (height, pitch, roll), see `Track::tilt`
    pub ground: (f32, f32, f32),
    last_skid: [Option<Vec2>; 2],
    smoke_acc: f32,
    exhaust_acc: f32,
    /// where the exhaust comes out with this livery
    tips: Vec<Tip>,
    pub net: Option<NetState>,
    /// remote car: its last states, oldest first
    pub snaps: VecDeque<NetState>,
    /// remote car: this computer's clock minus the sender's, as low as seen
    clock_offset: Option<f32>,
    /// rough top speed (km/h), for the gear and rev display
    pub top_kmh: f32,
}

impl Entrant {
    /// Laps plus the share of the current lap, used to rank the cars.
    pub fn progress(&self, n: usize) -> f32 {
        if let Some(net) = &self.net {
            return net.progress;
        }
        let frac = (self.tp.index as f32 + self.tp.t) / n as f32;
        if !self.started {
            frac - 1.0
        } else {
            self.laps_done as f32 + frac
        }
    }

    pub fn pose(&self) -> CarPose {
        CarPose {
            pos: self.car.pos,
            y: self.ground.0,
            ground_pitch: self.ground.1,
            ground_roll: self.ground.2,
            heading: self.car.heading,
            steer: self.car.steer,
            roll: self.roll,
            pitch: self.pitch,
            wheel_spin: self.wheel_spin,
            braking: self.input.brake > 0.1 || self.input.handbrake,
            interior: false,
            dials: self.dials(),
        }
    }

    /// Revs (1 at the red line) and speed (1 at the end of the dial) for the
    /// dials in the cockpit, as on the speedometer.
    pub fn dials(&self) -> (f32, f32) {
        let kmh = self.car.speed() * 3.6;
        let rpm = self.car.gear_and_rpm().map_or_else(|| gear_and_rpm(kmh, self.top_kmh, self.car.wheelspin).1, |(_, r)| r);
        let max = ((self.top_kmh * 1.1) / 20.0).ceil() * 20.0;
        (rpm, kmh / max.max(20.0))
    }

    pub fn is_local(&self) -> bool {
        self.setup.driver != Driver::Remote
    }
}

struct Particle {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    size0: f32,
    size1: f32,
    color: Color,
}

/// Something that happened this frame (sounds, messages).
#[derive(Clone, Debug, PartialEq)]
pub enum RaceEvent {
    /// a countdown light came on (1..=5)
    Light(usize),
    Go,
    Lap { entrant: usize, time: f32, best: bool },
    Finish { entrant: usize, time: f32 },
    /// a hit, with its strength 0..1
    Hit(f32),
    /// the player's gearbox: a gear went in, or would not
    Shift(Shift),
    /// a bang in the player's exhaust, with its strength 0..1
    Backfire(f32),
    /// a stage: the player put back on the road, these seconds added
    Penalty(f32),
    /// the player through a split of a stage (0, 1): the gap to the reference, if any
    Split { sector: usize, delta: Option<f32> },
}

pub struct Race {
    pub world: World,
    pub mode: Mode,
    pub laps: usize,
    pub opts: RaceOptions,
    pub weather: Weather,
    /// racing line offset at each segment
    line: Vec<f32>,
    /// the corners: (apex index, radius m, turns left)
    corners: Vec<(usize, f32, bool)>,
    /// timed race: the leader crossed the line after the time ran out
    pub flag: bool,
    /// a stage: the seconds of penalty the player took
    pub penalty: f32,
    /// a stage: the medal times (bronze, silver, gold), worked out for the player's car
    pub targets: Option<[f32; 3]>,
    /// every car, 20 times a second, for the replay
    pub recording: Recording,
    rec_next: f32,
    /// the player's lap in progress, and its sectors
    lap_rec: LapRecorder,
    pub sectors: [Option<f32>; SECTORS],
    pub last_sectors: [Option<f32>; SECTORS],
    pub best_sectors: [Option<f32>; SECTORS],
    /// the record lap's ghost, and the best lap of this session
    pub record_ghost: Option<Ghost>,
    pub session_ghost: Option<Ghost>,
    /// the player's lap just completed (the app keeps it if it is a record)
    pub completed: Option<Ghost>,
    /// replay: time from the start of the recording, and the car followed
    pub replay: Option<f32>,
    pub replay_focus: usize,
    pub entrants: Vec<Entrant>,
    /// local player's entrant, None in the menu demo
    pub player: Option<usize>,
    /// race clock: negative during the countdown
    pub clock: f32,
    pub events: Vec<RaceEvent>,
    /// events of calls made between two updates (a respawn asked by the
    /// player), handed out by the next update
    queued: Vec<RaceEvent>,
    pub camera: Camera3D,
    pub cam_mode: usize,
    /// no end-of-race film (tests, the screenshot tour's own cameras)
    pub cinematic_off: bool,
    /// camera field of view at rest (degrees), from the settings
    pub fov: f32,
    /// labels of the camera and "back on the road" keys, for the HUD
    pub key_hints: (String, String),
    cam_yaw: f32,
    /// end-of-race film: the shot being shown, and where its fixed camera stands
    cine_shot: usize,
    cine_spot: Vec3,
    /// demo camera: which car it follows and for how long
    demo_focus: usize,
    demo_timer: f32,
    accumulator: f32,
    particles: Vec<Particle>,
    skids: VecDeque<([Vec3; 4], f32)>,
    max_particles: usize,
    rng: Rng,
    lights_shown: usize,
}

impl Race {
    pub fn new(setup: &RaceSetup) -> Race {
        let map = &all_maps()[setup.map];
        let world = World::new(map, setup.opts.layout, setup.quality);
        let n = world.track.len();
        let seg = world.track.length / n as f32;
        let rolling = setup.opts.rolling && setup.mode != Mode::Stage;
        let rolling_back = if rolling { (ROLLING_BACK / seg).round() as isize } else { 0 };
        let mut entrants = Vec::new();
        for (slot, e) in setup.entrants.iter().enumerate() {
            let spec = &all_specs()[e.car];
            let handling = if e.driver == Driver::Player { setup.handling } else { Handling::default() };
            let mut params = build_tuned(spec, &e.levels, e.tune, handling);
            fit_parts(&mut params, &e.livery);
            let (idx, lane) = grid_slot(&world.track, slot);
            let idx = world.track.step(idx, -rolling_back);
            let pos = world.track.lateral(idx, lane);
            let mut car = Car::new(pos, world.track.heading_at(idx), params.clone());
            // the AI brakes like a driver with anti-lock brakes; the player only with the assist
            car.abs = e.driver != Driver::Player || setup.opts.abs;
            car.gearbox = Some(Gearbox::new(gear_speed(&params), e.driver == Driver::Player && setup.handling.manual));
            if rolling {
                car.vel = car.forward() * ROLLING_SPEED * 0.8;
            }
            let tp = world.track.locate(pos);
            let top_kmh = 0.9 * (params.power / params.drag).cbrt() * 3.6;
            entrants.push(Entrant {
                setup: e.clone(),
                car,
                ai: AiDriver::new(e.skill, lane * 0.4).with_style(e.style),
                tp,
                input: Input::default(),
                started: false,
                next_cp: 0,
                last_cp_index: idx,
                laps_done: 0,
                lap_start: 0.0,
                last_lap: None,
                best_lap: None,
                finish_time: None,
                off_road: false,
                wrong_way: false,
                stuck: 0.0,
                wheel_spin: 0.0,
                roll: 0.0,
                pitch: 0.0,
                ground: world.track.tilt(pos, car_heading(&world, idx), &tp),
                last_skid: [None, None],
                smoke_acc: 0.0,
                exhaust_acc: 0.0,
                tips: tailpipes(spec, &e.livery),
                snaps: VecDeque::new(),
                clock_offset: None,
                net: if e.driver == Driver::Remote { Some(NetState { pos, heading: car_heading(&world, idx), progress: tp.index as f32 / world.track.len() as f32 - 1.0, ..Default::default() }) } else { None },
                top_kmh,
            });
        }
        let player = entrants.iter().position(|e| e.setup.driver == Driver::Player);
        let cam_yaw = entrants.first().map_or(0.0, |e| e.car.heading);
        let line = world.track.racing_line();
        let corners = world
            .track
            .corners(0.03)
            .into_iter()
            .map(|(i, bend)| (i, 2.0 * seg / bend.abs().max(1e-4), bend < 0.0))
            .collect();
        let clock = if setup.mode == Mode::Training { 0.0 } else { -COUNTDOWN };
        Race {
            world,
            mode: setup.mode,
            laps: setup.laps,
            opts: RaceOptions { rolling, ..setup.opts },
            weather: Weather::new(setup.opts.weather),
            line,
            corners,
            flag: false,
            penalty: 0.0,
            targets: None,
            recording: Recording { start: clock, frames: Vec::new() },
            rec_next: clock,
            lap_rec: LapRecorder::default(),
            sectors: [None; SECTORS],
            last_sectors: [None; SECTORS],
            best_sectors: [None; SECTORS],
            record_ghost: setup.ghost.clone(),
            session_ghost: None,
            completed: None,
            replay: None,
            replay_focus: 0,
            entrants,
            player,
            clock,
            events: Vec::new(),
            queued: Vec::new(),
            camera: Camera3D::default(),
            cam_mode: 0,
            cinematic_off: false,
            fov: 55.0,
            key_hints: ("C".into(), "R".into()),
            cam_yaw,
            cine_shot: usize::MAX,
            cine_spot: Vec3::ZERO,
            // the demo camera starts behind the last car, where nothing blocks the view
            demo_focus: setup.entrants.len().saturating_sub(1),
            demo_timer: 0.0,
            accumulator: 0.0,
            particles: Vec::new(),
            skids: VecDeque::new(),
            max_particles: [400, 900, 1500][setup.quality.min(2)],
            rng: Rng(0xBADC_0FFE),
            lights_shown: 0,
        }
    }

    pub fn n(&self) -> usize {
        self.world.track.len()
    }

    pub fn started(&self) -> bool {
        self.clock >= 0.0
    }

    /// Countdown lights lit (0..=5) and whether they turned green.
    pub fn lights(&self) -> (usize, bool) {
        if self.clock >= 0.0 {
            (0, self.clock < 1.5)
        } else {
            let lit = ((self.clock + COUNTDOWN) / 0.7).floor() as usize;
            (lit.min(5), false)
        }
    }

    /// Every car finished (or, online, the local player finished and the rest gave up).
    pub fn all_finished(&self) -> bool {
        self.entrants.iter().all(|e| e.finish_time.is_some())
    }

    /// Seconds since the player crossed the finish line, while the end-of-race film runs.
    pub fn cinematic(&self) -> Option<f32> {
        if self.cinematic_off || self.replay.is_some() || self.mode == Mode::Training {
            return None;
        }
        let t = self.entrants[self.player?].finish_time.filter(|t| *t < f32::MAX)?;
        Some((self.clock - t).max(0.0))
    }

    pub fn player_finished(&self) -> bool {
        self.player.is_some_and(|p| self.entrants[p].finish_time.is_some())
    }

    /// Entrant indices from first to last.
    pub fn standings(&self) -> Vec<usize> {
        let n = self.n();
        let mut order: Vec<usize> = (0..self.entrants.len()).collect();
        order.sort_by(|&a, &b| {
            let (ea, eb) = (&self.entrants[a], &self.entrants[b]);
            match (ea.finish_time, eb.finish_time) {
                (Some(ta), Some(tb)) => ta.total_cmp(&tb),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => eb.progress(n).total_cmp(&ea.progress(n)),
            }
        });
        order
    }

    pub fn position_of(&self, entrant: usize) -> usize {
        self.standings().iter().position(|&i| i == entrant).unwrap_or(0) + 1
    }

    /// The player changes gear (manual gearbox): +1 up, -1 down.
    pub fn shift(&mut self, dir: i32) {
        if let Some(p) = self.player {
            if dir != 0 && self.started() {
                self.entrants[p].car.shift(dir);
            }
        }
    }

    /// Puts a car back on the road at its last checkpoint.
    pub fn respawn(&mut self, i: usize) {
        // on a stage the clock pays for it
        if Some(i) == self.player && self.mode == Mode::Stage {
            let e = &mut self.entrants[i];
            if e.started && e.finish_time.is_none() {
                e.lap_start -= PENALTY;
                self.penalty += PENALTY;
                self.queued.push(RaceEvent::Penalty(PENALTY));
            }
        }
        let e = &self.entrants[i];
        let (idx, lane) = (e.last_cp_index % self.n(), e.ai.lane);
        self.put_on_road(i, idx, lane);
    }

    /// A fresh car for entrant `i`, standing at point `idx` of the road, `lane` metres off its middle.
    fn put_on_road(&mut self, i: usize, idx: usize, lane: f32) {
        let track = &self.world.track;
        let pos = track.lateral(idx, lane);
        let e = &mut self.entrants[i];
        let abs = e.car.abs;
        let manual = e.car.gearbox.as_ref().is_some_and(|g| g.manual);
        e.car = Car::new(pos, track.heading_at(idx), e.car.params.clone());
        e.car.abs = abs;
        e.car.gearbox = Some(Gearbox::new(gear_speed(&e.car.params), manual));
        e.tp = track.locate(pos);
        e.last_skid = [None, None];
        e.stuck = 0.0;
    }

    // ---------------------------------------------------------------- update

    /// Advances the race by `dt`; `player_input` drives the local player.
    pub fn update(&mut self, dt: f32, player_input: Input) {
        self.events.clear();
        self.events.append(&mut self.queued);
        let dt = dt.min(0.1);
        let was_running = self.started();
        self.clock += dt;
        let (lit, _) = self.lights();
        if !self.started() && lit > self.lights_shown {
            self.lights_shown = lit;
            self.events.push(RaceEvent::Light(lit));
        }
        if !was_running && self.started() {
            self.events.push(RaceEvent::Go);
        }

        // inputs: players, AI (once per frame), nothing before the start
        // (a rolling start drives behind a speed limit)
        let n = self.n();
        let others: Vec<(Vec2, f32)> = self.entrants.iter().map(|e| (e.car.pos, e.car.speed())).collect();
        let map = self.world.map;
        let rolling = self.opts.rolling && self.clock < 0.0;
        let moving = self.clock >= 0.0 || rolling;
        let loose = map.road.loose > 0.5;
        self.weather.update(self.clock.max(0.0), dt);
        let ai_road = scaled(map.road, self.weather.grip(true, loose));
        for i in 0..self.entrants.len() {
            let e = &mut self.entrants[i];
            let finished = e.finish_time.is_some();
            e.input = match e.setup.driver {
                Driver::Player if moving && !finished => {
                    let mut input = player_input;
                    // traction control eases off when the wheels spin (ABS is in the car: `car.abs`)
                    if self.opts.tc && input.throttle > 0.0 && e.car.wheelspin > 0.15 {
                        input.throttle *= (1.0 - (e.car.wheelspin - 0.15) * 3.0).clamp(0.3, 1.0);
                    }
                    input
                }
                // past the finish of an open road, the car stops before the tyre wall
                Driver::Player if finished && self.world.track.open => {
                    // braking at a standstill would reverse: the handbrake holds it there
                    let rolling = e.car.local_velocity().0 > 0.5;
                    Input { brake: if rolling { 0.75 } else { 0.0 }, handbrake: !rolling, ..Default::default() }
                }
                // past the line, the player's car drives a slow lap of honour for the film
                Driver::Player if finished && !self.cinematic_off => {
                    let grip = road_grip(&e.car.params, ai_road);
                    let mut input = e.ai.drive(&self.world.track, &e.car, &e.tp, grip, &[], dt);
                    input.throttle *= 0.45;
                    input
                }
                Driver::Player if finished => Input { brake: 0.4, ..Default::default() },
                Driver::Ai if moving => {
                    let grip = road_grip(&e.car.params, ai_road);
                    let mut near: Vec<(Vec2, f32)> = others.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, o)| *o).collect();
                    near.retain(|(p, _)| p.distance_squared(e.car.pos) < 625.0);
                    let mut input = e.ai.drive(&self.world.track, &e.car, &e.tp, grip, &near, dt);
                    if finished {
                        input.throttle *= 0.5;
                    }
                    input
                }
                _ => Input { handbrake: true, ..Default::default() },
            };
            if rolling && e.car.speed() > ROLLING_SPEED {
                e.input.throttle = 0.0;
                e.input.brake = e.input.brake.max(0.2);
            }
        }

        // physics at a fixed step, each car on the grip of where it is
        let surfaces: Vec<Surface> = self
            .entrants
            .iter()
            .map(|e| {
                if e.off_road {
                    scaled(map.off_road, self.weather.off_grip())
                } else {
                    let near = (e.tp.offset - self.line[e.tp.index % n]).abs() < LINE_WIDTH;
                    scaled(map.road, self.weather.grip(near, loose))
                }
            })
            .collect();
        // on hills gravity pulls each car down the slope it is on
        for e in self.entrants.iter_mut() {
            e.car.slope = self.world.track.slope(e.car.pos, &e.tp);
        }
        self.accumulator += dt;
        while self.accumulator >= PHYSICS_DT {
            for (e, surface) in self.entrants.iter_mut().zip(&surfaces).filter(|(e, _)| e.is_local()) {
                e.car.step(&e.input, *surface, PHYSICS_DT);
            }
            self.accumulator -= PHYSICS_DT;
        }

        // remote cars: played INTERP_DELAY in the past, between two known states
        let clock = self.clock;
        for e in self.entrants.iter_mut() {
            if let (Some(net), Some(offset)) = (&e.net, e.clock_offset) {
                let (target, h) = sample_remote(&e.snaps, clock - offset - INTERP_DELAY);
                // a light easing hides the small corrections when a late state lands
                let k = 1.0 - (-dt * 25.0).exp();
                e.car.pos += (target - e.car.pos) * k;
                if e.car.pos.distance(target) > 12.0 {
                    e.car.pos = target;
                }
                e.car.heading += wrap_angle(h - e.car.heading) * k;
                e.car.vel = net.vel;
                e.car.yaw_rate = net.yaw_rate;
                e.car.steer = net.steer;
                e.car.rear_slide = net.slide;
                e.input.brake = if net.braking { 1.0 } else { 0.0 };
            }
        }

        for i in 0..self.entrants.len() {
            let e = &mut self.entrants[i];
            e.tp = self.world.track.locate_near(e.car.pos, e.tp.index);
            e.off_road = !self.world.track.on_track(&e.tp);
            e.ground = self.world.track.tilt(e.car.pos, e.car.heading, &e.tp);
        }

        self.collide_rails();
        self.collide_props();
        if self.opts.collisions {
            self.collide_cars();
        }
        if self.started() {
            self.update_laps(n);
        }
        self.update_stuck(dt);
        self.update_body(dt);
        self.update_effects(dt);
        self.update_camera(dt);
        self.world.overcast = (self.weather.rain * 0.85 + self.weather.wet * 0.15).min(1.0);
        self.record();
    }

    /// Samples every car for the replay, and the player's lap for its ghost and sectors.
    fn record(&mut self) {
        if self.player.is_none() {
            return;
        }
        while self.clock >= self.rec_next && self.recording.duration() < MAX_RECORDING {
            let frame = self
                .entrants
                .iter()
                .map(|e| Frame { pos: e.car.pos, heading: e.car.heading, steer: e.car.steer, roll: e.roll, pitch: e.pitch, speed: e.car.local_velocity().0, braking: e.input.brake > 0.1 || e.input.handbrake })
                .collect();
            self.recording.frames.push(frame);
            self.rec_next += SAMPLE_EVERY;
        }
        let Some(p) = self.player else { return };
        let e = &self.entrants[p];
        if e.started && e.finish_time.is_none() && self.mode != Mode::Training {
            let t = self.clock - e.lap_start;
            self.lap_rec.push(t, e.tp.index, e.car.pos, e.car.heading, e.car.steer);
            for k in 0..SECTORS - 1 {
                if self.sectors[k].is_none() {
                    let at = self.lap_rec.splits.get(self.sector_index(k + 1)).copied().unwrap_or(-1.0);
                    if at >= 0.0 {
                        let before = if k == 0 { 0.0 } else { self.lap_rec.splits[self.sector_index(k)].max(0.0) };
                        self.sectors[k] = Some(at - before);
                        if self.mode == Mode::Stage {
                            // the split time against the reference's
                            let delta = self.reference().and_then(|g| g.splits.get(self.sector_index(k + 1)).copied()).filter(|g| *g >= 0.0).map(|g| at - g);
                            self.events.push(RaceEvent::Split { sector: k, delta });
                        }
                    }
                }
            }
        }
    }

    /// The ghost to beat: the faster of the record lap and the session's best.
    pub fn reference(&self) -> Option<&Ghost> {
        match (&self.record_ghost, &self.session_ghost) {
            (Some(a), Some(b)) => Some(if b.lap < a.lap { b } else { a }),
            (a, b) => a.as_ref().or(b.as_ref()),
        }
    }

    /// Reference time of a rally stage: the AI at 0.95 in the player's car,
    /// on a road as wet as the weather makes it on average (a shower of the
    /// variable weather wets about half of it).
    pub fn stage_reference(&self) -> Option<f32> {
        let me = self.entrants.iter().find(|e| e.setup.driver == Driver::Player)?;
        let map = self.world.map;
        let wet = [0.0, 0.6, 0.9, 0.5][self.weather.kind];
        let weather = Weather { wet, ..Weather::new(self.weather.kind) };
        let road = scaled(map.road, weather.grip(true, map.road.loose > 0.5));
        let off_road = scaled(map.off_road, weather.off_grip());
        crate::ai::stage_time(&self.world.track, road, off_road, &me.car.params, 0.95)
    }

    /// Where sector `k` starts (0..=SECTORS): along the lap, or from the start
    /// to the finish of an open road.
    pub fn sector_index(&self, k: usize) -> usize {
        let t = &self.world.track;
        if t.open { t.start + k * (t.finish - t.start) / SECTORS } else { k * self.n() / SECTORS }
    }

    /// Sector times of a ghost lap.
    pub fn ghost_sectors(&self, g: &Ghost) -> [Option<f32>; SECTORS] {
        let mut out = [None; SECTORS];
        let mut before = 0.0;
        for (k, slot) in out.iter_mut().enumerate() {
            let at = if k == SECTORS - 1 { g.lap } else { g.splits.get(self.sector_index(k + 1)).copied().unwrap_or(-1.0) };
            if at < 0.0 {
                return out;
            }
            *slot = Some(at - before);
            before = at;
        }
        out
    }

    /// Live gap to the reference lap (s): < 0 when ahead of it.
    pub fn live_delta(&self) -> Option<f32> {
        let e = &self.entrants[self.player?];
        if !e.started || e.finish_time.is_some() || self.mode == Mode::Training {
            return None;
        }
        let at = self.reference()?.time_at(e.tp.index, e.tp.t)?;
        Some(self.clock - e.lap_start - at)
    }

    /// Where the time trial ghost is now.
    pub fn ghost_pose(&self) -> Option<(CarPose, usize, usize)> {
        if !matches!(self.mode, Mode::TimeTrial | Mode::Stage) || !self.opts.ghost || self.replay.is_some() {
            return None;
        }
        let e = &self.entrants[self.player?];
        if !e.started || e.finish_time.is_some() {
            return None;
        }
        let g = self.reference()?;
        let (pos, heading, steer) = g.pose_at(self.clock - e.lap_start)?;
        let track = &self.world.track;
        let (y, ground_pitch, ground_roll) = track.tilt(pos, heading, &track.locate_near(pos, e.tp.index));
        Some((CarPose { pos, heading, steer, y, ground_pitch, ground_roll, ..Default::default() }, g.car, g.paint))
    }

    /// The next corner ahead of the player, for the braking hint.
    pub fn corner_hint(&self) -> Option<CornerHint> {
        let e = &self.entrants[self.player?];
        let n = self.n();
        let seg = self.world.track.length / n as f32;
        let track = &self.world.track;
        let (apex, radius, left) = self
            .corners
            .iter()
            .map(|c| (*c, track.past(e.tp.index, c.0)))
            .filter(|(_, ahead)| *ahead > 0 && (*ahead as f32) * seg < 320.0)
            .min_by_key(|(_, ahead)| *ahead)
            .map(|(c, _)| c)?;
        let dist = track.past(e.tp.index, apex) as f32 * seg - e.tp.t * seg;
        let loose = self.world.map.road.loose > 0.5;
        let road = scaled(self.world.map.road, self.weather.grip(true, loose));
        let grip = road_grip(&e.car.params, road);
        let vc = (grip * 9.81 * radius * 0.9).sqrt().min(80.0);
        let brake_g = e.car.params.brake_force / (e.car.params.mass * 9.81);
        let decel = 0.75 * grip.min(brake_g) * 9.81;
        let v = e.car.speed();
        let need = ((v * v - vc * vc) / (2.0 * decel)).max(0.0);
        // braking ends a little before the apex, where the turn starts
        let entry = (dist - radius * 0.3).max(0.0);
        Some(CornerHint { dist, kmh: vc * 3.6, left, brake_in: entry - need, radius })
    }

    /// The player's next corners within `reach` metres, nearest first: (metres
    /// to the apex, turns left, radius m), for the co-driver's pace notes.
    pub fn corners_ahead(&self, reach: f32, count: usize) -> Vec<(f32, bool, f32)> {
        let Some(p) = self.player else { return Vec::new() };
        let e = &self.entrants[p];
        let track = &self.world.track;
        let seg = track.length / self.n() as f32;
        let mut ahead: Vec<(f32, bool, f32)> = self.corners.iter().map(|c| (track.past(e.tp.index, c.0) as f32 * seg - e.tp.t * seg, c.2, c.1)).filter(|c| c.0 > 0.0 && c.0 < reach).collect();
        ahead.sort_by(|a, b| a.0.total_cmp(&b.0));
        ahead.truncate(count);
        ahead
    }

    // ---------------------------------------------------------------- replay

    /// The whole race as a replay file (`map`: index of the circuit).
    pub fn to_replay(&self, map: usize, title: String, date: u64) -> ReplayFile {
        ReplayFile {
            version: REPLAY_VERSION,
            title,
            date,
            map,
            layout: self.opts.layout,
            weather: self.opts.weather,
            laps: self.laps,
            player: self.player,
            cars: self
                .entrants
                .iter()
                .map(|e| ReplayCar { name: e.setup.name.clone(), car: e.setup.car, paint: e.setup.paint, livery: e.setup.livery, finish: e.finish_time.filter(|t| *t < f32::MAX) })
                .collect(),
            start: self.recording.start,
            frames: ReplayFile::from_recording(&self.recording),
        }
    }

    /// A race to watch a replay file in: the same circuit and cars, played back.
    pub fn from_replay(f: &ReplayFile, quality: usize) -> Race {
        let entrants = f
            .cars
            .iter()
            .enumerate()
            .map(|(i, c)| EntrantSetup {
                name: c.name.clone(),
                car: c.car.min(crate::cars::CAR_COUNT - 1),
                paint: c.paint,
                livery: c.livery.sanitized(),
                levels: [0; crate::cars::PART_COUNT],
                driver: if f.player == Some(i) { Driver::Player } else { Driver::Ai },
                skill: 0.9,
                net_id: 0,
                tune: 0,
                style: 0,
            })
            .collect();
        let opts = RaceOptions { layout: f.layout, weather: f.weather.min(WEATHERS.len() - 1), ..Default::default() };
        let setup = RaceSetup { map: f.map.min(crate::maps::ALL_MAPS - 1), laps: f.laps.max(1), mode: Mode::Race, entrants, handling: Handling::default(), quality, opts, ghost: None };
        let mut race = Race::new(&setup);
        race.recording = f.recording();
        for (e, c) in race.entrants.iter_mut().zip(&f.cars) {
            e.finish_time = c.finish;
        }
        race.cinematic_off = true;
        race.start_replay();
        race
    }

    /// Switches to playing the recording back from its start.
    pub fn start_replay(&mut self) {
        self.replay = Some(0.0);
        self.replay_focus = self.player.unwrap_or(0);
        self.particles.clear();
    }

    /// Advances the replay by `dt` (times the playback speed) and moves every car.
    pub fn replay_update(&mut self, dt: f32) {
        let Some(t) = self.replay else { return };
        let t = t.clamp(0.0, self.recording.duration());
        self.replay = Some(t);
        self.clock = self.recording.start + t;
        for i in 0..self.entrants.len() {
            if let Some(f) = self.recording.frame_at(t, i) {
                let spec = &all_specs()[self.entrants[i].setup.car];
                let e = &mut self.entrants[i];
                e.car.pos = f.pos;
                e.car.heading = f.heading;
                e.car.steer = f.steer;
                e.car.vel = vec2(f.heading.sin(), f.heading.cos()) * f.speed;
                e.roll = f.roll;
                e.pitch = f.pitch;
                e.wheel_spin = (e.wheel_spin + f.speed / spec.wheel_radius * dt) % TAU;
                e.input.brake = if f.braking { 1.0 } else { 0.0 };
                e.tp = self.world.track.locate_near(e.car.pos, e.tp.index);
                e.ground = self.world.track.tilt(e.car.pos, e.car.heading, &e.tp);
            }
        }
        self.update_camera(dt.abs().min(0.1));
    }

    fn update_laps(&mut self, n: usize) {
        let width = self.world.track.width;
        // an open road: checkpoint 0 is the start line, CHECKPOINTS the finish line
        let open = self.world.track.open;
        for i in 0..self.entrants.len() {
            let e = &self.entrants[i];
            if !e.is_local() || e.finish_time.is_some() || (open && e.next_cp > CHECKPOINTS) {
                continue;
            }
            let cp_index = self.world.track.checkpoint_index(e.next_cp);
            let rel = self.world.track.past(cp_index, e.tp.index);
            if rel < 10 && e.tp.dist < width * 0.5 + 14.0 {
                // training: checkpoints only say where "R" puts the car back
                let line = self.mode != Mode::Training && (e.next_cp == 0 || (open && e.next_cp == CHECKPOINTS));
                let e = &mut self.entrants[i];
                e.last_cp_index = cp_index;
                e.next_cp = if open { e.next_cp + 1 } else { (e.next_cp + 1) % CHECKPOINTS };
                if line {
                    self.cross_line(i, n);
                }
            }
            let e = &mut self.entrants[i];
            let dir = self.world.track.dir[e.tp.index];
            e.wrong_way = e.car.speed() > 4.0 && e.car.vel.normalize_or_zero().dot(dir) < -0.3;
        }
    }

    /// Car `i` crossed the line: a lap, maybe the finish, the player's ghost and sectors.
    fn cross_line(&mut self, i: usize, n: usize) {
        let mine = Some(i) == self.player;
        if !self.entrants[i].started {
            self.entrants[i].started = true;
        } else {
            let e = &mut self.entrants[i];
            let lap_time = self.clock - e.lap_start;
            e.lap_start = self.clock;
            e.laps_done += 1;
            e.last_lap = Some(lap_time);
            let best = e.best_lap.is_none_or(|b| lap_time < b);
            if best {
                e.best_lap = Some(lap_time);
            }
            let (car, paint, laps_done) = (e.setup.car, e.setup.paint, e.laps_done);
            self.events.push(RaceEvent::Lap { entrant: i, time: lap_time, best });
            if mine {
                let g = self.lap_rec.finish(car, paint, lap_time);
                // the last sector, then the session's best sectors
                let before = g.splits.get(self.sector_index(SECTORS - 1)).copied().unwrap_or(-1.0);
                if before >= 0.0 {
                    self.sectors[SECTORS - 1] = Some(lap_time - before);
                }
                for k in 0..SECTORS {
                    if let Some(t) = self.sectors[k] {
                        if self.best_sectors[k].is_none_or(|b| t < b) {
                            self.best_sectors[k] = Some(t);
                        }
                    }
                }
                self.last_sectors = self.sectors;
                if best {
                    self.session_ghost = Some(g.clone());
                }
                self.completed = Some(g);
            }
            // a timed race ends when the leader crosses the line after the time
            // is up; then everybody finishes at the line
            let done = if self.opts.minutes > 0 {
                // ranked with the lap just counted (its progress is near 0 right after the line)
                let leader = self.standings()[0] == i;
                let time_up = self.clock >= self.opts.minutes as f32 * 60.0;
                self.flag || (time_up && leader)
            } else {
                laps_done >= self.laps
            };
            if done {
                self.flag = true;
                // a stage is timed from the start, penalties included
                let time = if self.mode == Mode::Stage { lap_time } else { self.clock };
                self.entrants[i].finish_time = Some(time);
                self.events.push(RaceEvent::Finish { entrant: i, time });
            }
        }
        if mine && self.entrants[i].finish_time.is_none() {
            self.lap_rec.start(n);
            self.sectors = [None; SECTORS];
        }
    }

    /// AI cars that are stuck, lost or going the wrong way go back on the road.
    fn update_stuck(&mut self, dt: f32) {
        if !self.started() {
            return;
        }
        let width = self.world.track.width;
        for i in 0..self.entrants.len() {
            let e = &mut self.entrants[i];
            if e.setup.driver != Driver::Ai {
                continue;
            }
            let bad = e.car.speed() < 2.0 || e.wrong_way || e.tp.dist > width * 0.5 + 20.0;
            e.stuck = if bad { e.stuck + dt } else { 0.0 };
            if e.stuck > 3.0 {
                self.respawn(i);
            }
        }
    }

    // ---------------------------------------------------------------- collisions

    fn collide_rails(&mut self) {
        if !self.world.map.barriers {
            return;
        }
        let limit = self.world.track.width * 0.5 + RAIL_GAP - 1.0;
        for e in self.entrants.iter_mut().filter(|e| e.is_local()) {
            let over = e.tp.offset.abs() - limit;
            if over > 0.0 {
                let nrm = self.world.track.normal[e.tp.index] * -e.tp.offset.signum();
                e.car.pos += nrm * over;
                let vn = e.car.vel.dot(nrm);
                if vn < 0.0 {
                    // bounce a little and scrape along the rail
                    e.car.vel -= nrm * vn * 1.3;
                    e.car.vel *= 0.985;
                    e.car.yaw_rate *= 0.7;
                    if vn < -3.0 && e.setup.driver == Driver::Player {
                        self.events.push(RaceEvent::Hit((-vn / 15.0).min(1.0)));
                    }
                }
            }
        }
    }

    fn collide_props(&mut self) {
        for e in self.entrants.iter_mut().filter(|e| e.is_local()) {
            let f = e.car.forward();
            for p in &self.world.props {
                if p.radius <= 0.0 || p.pos.distance_squared(e.car.pos) > 64.0 {
                    continue;
                }
                for k in [-1.4f32, 0.0, 1.4] {
                    let c = e.car.pos + f * k;
                    let d = c - p.pos;
                    let min = 1.0 + p.radius;
                    let dist = d.length();
                    if dist < min && dist > 1e-4 {
                        let nrm = d / dist;
                        e.car.pos += nrm * (min - dist);
                        let vn = e.car.vel.dot(nrm);
                        if vn < 0.0 {
                            e.car.vel -= nrm * vn * 1.35;
                            e.car.yaw_rate *= 0.5;
                            if vn < -3.0 && e.setup.driver == Driver::Player {
                                self.events.push(RaceEvent::Hit((-vn / 15.0).min(1.0)));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Each car is three circles along its length; pairs push each other apart.
    fn collide_cars(&mut self) {
        let count = self.entrants.len();
        for a in 0..count {
            for b in a + 1..count {
                let (pa, pb) = (self.entrants[a].car.pos, self.entrants[b].car.pos);
                if pa.distance_squared(pb) > 49.0 {
                    continue;
                }
                let (fa, fb) = (self.entrants[a].car.forward(), self.entrants[b].car.forward());
                let radius = 1.0;
                let mut best: Option<(Vec2, f32)> = None;
                for ka in [-1.4f32, 0.0, 1.4] {
                    for kb in [-1.4f32, 0.0, 1.4] {
                        let d = (pa + fa * ka) - (pb + fb * kb);
                        let dist = d.length();
                        let pen = radius * 2.0 - dist;
                        if pen > 0.0 && dist > 1e-4 && best.is_none_or(|(_, p)| pen > p) {
                            best = Some((d / dist, pen));
                        }
                    }
                }
                let Some((nrm, pen)) = best else { continue };
                let (la, lb) = (self.entrants[a].is_local(), self.entrants[b].is_local());
                let (ma, mb) = (self.entrants[a].car.params.mass, self.entrants[b].car.params.mass);
                // a remote car is moved by its own computer: treat it as very heavy here
                let (wa, wb) = match (la, lb) {
                    (true, true) => (mb / (ma + mb), ma / (ma + mb)),
                    (true, false) => (1.0, 0.0),
                    (false, true) => (0.0, 1.0),
                    (false, false) => continue,
                };
                self.entrants[a].car.pos += nrm * pen * wa;
                self.entrants[b].car.pos -= nrm * pen * wb;
                let rel = (self.entrants[a].car.vel - self.entrants[b].car.vel).dot(nrm);
                if rel < 0.0 {
                    let j = -rel * 1.25;
                    self.entrants[a].car.vel += nrm * j * wa;
                    self.entrants[b].car.vel -= nrm * j * wb;
                    let spin = rel.abs().min(8.0) * 0.06;
                    self.entrants[a].car.yaw_rate += spin * fa.perp_dot(nrm).signum() * wa;
                    self.entrants[b].car.yaw_rate -= spin * fb.perp_dot(nrm).signum() * wb;
                    let involves_player = self.player.is_some_and(|p| p == a || p == b);
                    if involves_player && rel < -2.0 {
                        self.events.push(RaceEvent::Hit((-rel / 12.0).min(1.0)));
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- effects

    fn update_body(&mut self, dt: f32) {
        let k = 1.0 - (-dt * 8.0).exp();
        for e in self.entrants.iter_mut() {
            let spec = &all_specs()[e.setup.car];
            let (vx, _) = e.car.local_velocity();
            e.wheel_spin = (e.wheel_spin + vx / spec.wheel_radius * dt) % std::f32::consts::TAU;
            // body leans out of the turn and dives under braking
            e.roll += (e.car.accel_lat * spec.roll - e.roll) * k;
            e.pitch += (-e.car.accel_long * spec.roll * 0.8 - e.pitch) * k;
        }
    }

    fn update_effects(&mut self, dt: f32) {
        let map = self.world.map;
        let loose_road = map.road.loose > 0.5;
        for i in 0..self.entrants.len() {
            let spec = &all_specs()[self.entrants[i].setup.car];
            let e = &mut self.entrants[i];
            let wheels = e.car.rear_wheels(spec.half_track);
            let speed = e.car.speed();
            let slide = ((e.car.rear_slide - 1.5) / 5.0).clamp(0.0, 1.0);
            let spin = e.car.wheelspin.min(1.0);
            let intensity = if speed > 1.5 || spin > 0.05 { (slide + spin * 0.8).min(1.0) } else { 0.0 };

            // skid marks on paved roads only
            for k in 0..2 {
                let w = wheels[k];
                if intensity > 0.25 && !e.off_road && !loose_road {
                    match e.last_skid[k] {
                        Some(last) if last.distance(w) > 0.4 => {
                            let d = (w - last).normalize();
                            let side = vec2(d.y, -d.x) * 0.13;
                            // the road under the wheels, from the car's height and the slope
                            let y = |q: Vec2| e.ground.0 + e.car.slope.dot(q - e.car.pos) + 0.03;
                            self.skids.push_back(([to3(last - side, y(last)), to3(last + side, y(last)), to3(w + side, y(w)), to3(w - side, y(w))], intensity));
                            if self.skids.len() > 3000 {
                                self.skids.pop_front();
                            }
                            e.last_skid[k] = Some(w);
                        }
                        Some(_) => {}
                        None => e.last_skid[k] = Some(w),
                    }
                } else {
                    e.last_skid[k] = None;
                }
            }

            // tyre smoke, or dust on loose ground (always a little when fast)
            let dusty = e.off_road || loose_road;
            // spray behind the wheels on a wet road
            let spray = !dusty && self.weather.wet > 0.15 && speed > 8.0;
            // a real drift (the car sideways and fast) fills the air
            let drifting = !dusty && speed > 8.0 && e.car.slip_angle().abs() > 0.25 && slide > 0.3;
            let rate = if dusty {
                (speed / 30.0).min(1.0) * 18.0 + intensity * 30.0
            } else if spray {
                intensity * 45.0 + self.weather.wet * (speed / 25.0).min(1.0) * 14.0
            } else if drifting {
                intensity * 75.0
            } else {
                intensity * 45.0
            };
            e.smoke_acc += rate * dt;
            let color = if spray { Color::new(0.78, 0.8, 0.84, 0.32) } else { dust_color(map, e.off_road) };
            while e.smoke_acc >= 1.0 {
                e.smoke_acc -= 1.0;
                for w in wheels {
                    if self.particles.len() >= self.max_particles {
                        break;
                    }
                    let r = &mut self.rng;
                    self.particles.push(Particle {
                        pos: vec3(w.x + r.range(-0.25, 0.25), e.ground.0 + 0.3, w.y + r.range(-0.25, 0.25)),
                        vel: vec3(e.car.vel.x * 0.2 + r.range(-0.8, 0.8), r.range(0.4, 1.2), e.car.vel.y * 0.2 + r.range(-0.8, 0.8)),
                        age: 0.0,
                        life: if drifting { r.range(2.0, 3.4) } else { r.range(1.0, 2.0) },
                        size0: 0.5,
                        size1: if drifting { r.range(3.8, 5.6) } else { r.range(2.6, 4.0) },
                        color,
                    });
                }
            }

            // the exhaust: a light haze, thicker under load at low speed; bangs and flames off the throttle
            let fwd = e.car.forward();
            let left = e.car.left();
            let at = |t: &[f32; 3]| {
                let q = e.car.pos + left * t[0] + fwd * t[2];
                vec3(q.x, e.ground.0 + t[1], q.y)
            };
            // out of the tip, the way it points
            let out = |t: &Tip| {
                let d = left * t.dir[0] + fwd * t.dir[2];
                vec3(d.x, 0.0, d.y)
            };
            let (rpm, crackle) = e.car.gearbox.as_ref().map_or((0.3, 0.0), |g| (g.rpm, g.crackle));
            let load = e.car.throttle;
            let puff = 5.0 + load * 22.0 * (1.0 - (speed / 30.0).min(1.0)) + rpm * 6.0;
            e.exhaust_acc += puff * dt;
            while e.exhaust_acc >= 1.0 {
                e.exhaust_acc -= 1.0;
                for t in &e.tips {
                    if self.particles.len() >= self.max_particles {
                        break;
                    }
                    let r = &mut self.rng;
                    let shade = 0.55 - load * 0.2;
                    self.particles.push(Particle {
                        pos: at(&t.at),
                        vel: vec3(e.car.vel.x * 0.85, r.range(0.2, 0.6), e.car.vel.y * 0.85) + out(t) * r.range(1.5, 3.0),
                        age: 0.0,
                        life: r.range(0.5, 1.1),
                        size0: 0.12,
                        size1: r.range(0.7, 1.1) + load * 0.5,
                        color: Color::new(shade, shade, shade + 0.03, 0.10 + load * 0.16),
                    });
                }
            }
            let shifted = e.car.gearbox.as_mut().and_then(|g| g.shifted.take());
            let mut bang = 0.0f32;
            if crackle > 0.0 && self.rng.next() < dt * 9.0 {
                bang = 0.4 + self.rng.next() * 0.5;
            }
            if shifted == Some(Shift::Up) && rpm > 0.75 && load > 0.5 && self.rng.next() < 0.5 {
                bang = bang.max(0.5);
            }
            if bang > 0.0 {
                for t in &e.tips {
                    for _ in 0..4 {
                        let r = &mut self.rng;
                        self.particles.push(Particle {
                            pos: at(&t.at) + out(t) * r.range(0.0, 0.25),
                            vel: vec3(e.car.vel.x, 0.0, e.car.vel.y) + out(t) * r.range(3.0, 6.0) + vec3(r.range(-0.4, 0.4), r.range(0.0, 0.5), r.range(-0.4, 0.4)),
                            age: 0.0,
                            life: r.range(0.06, 0.14),
                            size0: 0.35 * bang + 0.1,
                            size1: 0.15,
                            color: Color::new(1.0, r.range(0.45, 0.7), 0.15, 0.95),
                        });
                    }
                }
            }
            if Some(i) == self.player {
                if let Some(s) = shifted {
                    self.events.push(RaceEvent::Shift(s));
                }
                if bang > 0.0 {
                    self.events.push(RaceEvent::Backfire(bang));
                }
            }
        }
        for p in &mut self.particles {
            p.age += dt;
            p.pos += p.vel * dt;
            p.vel *= (-1.6 * dt).exp();
            p.vel.y += 0.25 * dt;
        }
        self.particles.retain(|p| p.age < p.life);
    }

    /// Car the camera follows: the player, or in the demo a car that changes.
    pub fn focus(&self) -> usize {
        let last = self.entrants.len().saturating_sub(1);
        if self.replay.is_some() {
            return self.replay_focus.min(last);
        }
        self.player.unwrap_or(self.demo_focus.min(last))
    }

    fn update_camera(&mut self, dt: f32) {
        if self.player.is_none() {
            self.demo_timer += dt;
            if self.demo_timer > 9.0 {
                self.demo_timer = 0.0;
                self.demo_focus = (self.demo_focus + 1) % self.entrants.len().max(1);
                self.cam_yaw = self.entrants[self.demo_focus].car.heading;
            }
        }
        let e = &self.entrants[self.focus()];
        let car = to3(e.car.pos, e.ground.0);
        let speed = e.car.speed();
        let vel_heading = if speed > 3.0 { e.car.vel.x.atan2(e.car.vel.y) } else { e.car.heading };
        let desired = e.car.heading + wrap_angle(vel_heading - e.car.heading) * 0.55;
        self.cam_yaw += wrap_angle(desired - self.cam_yaw) * (1.0 - (-dt * 5.0).exp());
        let back = vec3(self.cam_yaw.sin(), 0.0, self.cam_yaw.cos());
        let fwd = to3(e.car.forward(), 0.0);
        let fov = self.fov + (speed * 3.6 * 0.05).min(14.0);
        let tall = all_specs()[e.setup.car].model.deck();
        if let Some(t) = self.cinematic() {
            self.film_camera(t);
            return;
        }
        let mode = if self.player.is_none() { 1 } else { self.cam_mode };
        let mut up = Vec3::Y;
        let mut near = 0.3;
        let (position, target) = match mode {
            0 => (car - back * 7.5 + Vec3::Y * (2.3 + tall), car + back * 3.0 + Vec3::Y * 1.0),
            1 => (car - back * 12.0 + Vec3::Y * (4.0 + tall), car + back * 3.0 + Vec3::Y * 1.2),
            COCKPIT => {
                // the driver's eyes move with the body: it rolls, pitches and climbs with the car
                let spec = &all_specs()[e.setup.car];
                let body = body_matrix(spec, &e.pose());
                let eye = Cockpit::of(spec).eye;
                up = body.transform_vector3(Vec3::Y).normalize();
                near = 0.05;
                (body.transform_point3(eye), body.transform_point3(eye + vec3(0.0, -0.9, 10.0)))
            }
            _ => (car + fwd * 0.4 + Vec3::Y * (tall + 0.35), car + fwd * 10.0 + Vec3::Y * (tall * 0.8)),
        };
        // a wider view from the seat, where the cabin frames the road
        let fov = if mode == COCKPIT { fov + 8.0 } else { fov };
        self.camera = Camera3D { position, target, up, fovy: fov.to_radians(), z_near: near, z_far: 3000.0, ..Default::default() };
    }

    /// The end-of-race film: four shots of the player's car in turn (orbit,
    /// from the roadside, from a helicopter, low in front), 4.5 s each.
    fn film_camera(&mut self, t: f32) {
        const SHOT: f32 = 4.5;
        let Some(p) = self.player else { return };
        let e = &self.entrants[p];
        let car = to3(e.car.pos, e.ground.0);
        let fwd = to3(e.car.forward(), 0.0);
        let side = vec3(fwd.z, 0.0, -fwd.x);
        let shot = (t / SHOT) as usize % 4;
        let u = t % SHOT;
        if shot != self.cine_shot {
            self.cine_shot = shot;
            // the roadside camera waits 70 m ahead, outside the road
            let track = &self.world.track;
            let n = track.len();
            let seg = track.length / n as f32;
            let i = track.step(e.tp.index, (70.0 / seg) as isize);
            let off = track.width * 0.5 + 5.0;
            self.cine_spot = to3(track.lateral(i, off), track.height[i] + 1.6);
        }
        let (position, target, fov) = match shot {
            0 => {
                let a = e.car.heading + 2.4 - u * 0.4;
                (car + vec3(a.sin(), 0.0, a.cos()) * 6.5 + Vec3::Y * 1.3, car + Vec3::Y * 0.6, 50.0)
            }
            1 => {
                // zoomed in from afar, wider as the car comes by
                let d = self.cine_spot.distance(car);
                (self.cine_spot, car + Vec3::Y * 0.7, (600.0 / d.max(5.0)).clamp(12.0, 60.0))
            }
            2 => (car - fwd * 14.0 + Vec3::Y * 9.0 + side * 3.0, car + fwd * 6.0, 48.0),
            _ => (car + fwd * 8.0 + side * 1.6 + Vec3::Y * 0.5, car + Vec3::Y * 0.8, 46.0),
        };
        self.camera = Camera3D { position, target, up: Vec3::Y, fovy: f32::to_radians(fov), z_near: 0.3, z_far: 3000.0, ..Default::default() };
    }

    // ---------------------------------------------------------------- network

    /// Applies a state received for a remote car.
    pub fn apply_remote(&mut self, net_id: u8, s: NetState) {
        if let Some(e) = self.entrants.iter_mut().find(|e| e.setup.net_id == net_id && e.setup.driver == Driver::Remote) {
            // how far behind the sender this computer's clock runs, transit included:
            // the lowest value seen (the least delayed state), drifting up slowly
            let sample = self.clock - s.ts;
            e.clock_offset = Some(match e.clock_offset {
                Some(o) if sample >= o => o + (sample - o) * 0.02,
                _ => sample,
            });
            if e.snaps.back().is_some_and(|b| s.ts <= b.ts) {
                // the sender's clock went back (a new race): start over
                e.snaps.clear();
            }
            e.snaps.push_back(s);
            while e.snaps.len() > SNAPS_KEPT {
                e.snaps.pop_front();
            }
            e.net = Some(s);
        }
    }

    /// The host's official finish time for a player, this computer's player included:
    /// it replaces the time measured here.
    pub fn confirm_finish(&mut self, net_id: u8, time: f32) {
        let online = |e: &&mut Entrant| e.setup.net_id == net_id && matches!(e.setup.driver, Driver::Remote | Driver::Player);
        if let Some(e) = self.entrants.iter_mut().find(online) {
            e.finish_time = Some(time);
            if let Some(net) = &mut e.net {
                net.progress = self.laps as f32 + 0.01;
            }
        }
    }

    /// Removes a player who left: they stay in the list, ranked last.
    pub fn remote_left(&mut self, net_id: u8) {
        if let Some(e) = self.entrants.iter_mut().find(|e| e.setup.net_id == net_id && e.setup.driver == Driver::Remote) {
            if let Some(net) = &mut e.net {
                net.progress = -10.0;
                net.vel = Vec2::ZERO;
            }
            // the car stops where it was last seen
            if let Some(last) = e.snaps.back_mut() {
                last.vel = Vec2::ZERO;
                last.yaw_rate = 0.0;
            }
            e.setup.name = format!("{} (parti)", e.setup.name);
            e.finish_time.get_or_insert(f32::MAX);
        }
    }

    pub fn local_state(&self) -> Option<NetState> {
        let e = &self.entrants[self.player?];
        Some(NetState {
            pos: e.car.pos,
            vel: e.car.vel,
            heading: e.car.heading,
            yaw_rate: e.car.yaw_rate,
            steer: e.car.steer,
            braking: e.input.brake > 0.1 || e.input.handbrake,
            slide: e.car.rear_slide,
            progress: e.progress(self.n()),
            ts: self.clock,
        })
    }

    // ---------------------------------------------------------------- draw

    pub fn draw(&self, b: &mut Batch, glows: &mut Billboards, sprite: &Texture2D) {
        b.light = self.world.light;
        set_camera(&self.camera);
        {
            let _t = crate::bench::step("ciel");
            self.world.draw_sky(b, self.camera.position);
        }
        {
            let _t = crate::bench::step("décor");
            self.world.draw_static(glows, &self.camera);
        }
        let cars_step = crate::bench::step("voitures");
        for (quad, a) in &self.skids {
            b.quad(*quad, Color::new(0.05, 0.05, 0.06, 0.5 * a));
        }
        let (lit, green) = self.lights();
        self.world.draw_gantry(b, lit, green);
        let night = self.world.map.night;
        let cam = self.camera.position;
        let view = self.world.car_view(&self.camera);
        let inside = if self.player.is_some() && self.cam_mode == COCKPIT && self.cinematic().is_none() { Some(self.focus()) } else { None };
        for (i, e) in self.entrants.iter().enumerate() {
            if e.car.pos.distance_squared(vec2(cam.x, cam.z)) > 700.0 * 700.0 {
                continue;
            }
            let pose = CarPose { interior: inside == Some(i), ..e.pose() };
            draw_car(b, Some(&mut *glows), &view, &all_specs()[e.setup.car], e.setup.paint, &e.setup.livery, &pose, night);
        }
        drop(cars_step);
        let _rest = crate::bench::step("reste 3D");
        // braking hint: a band across the road where braking must start
        if self.opts.markers && self.replay.is_none() {
            if let (Some(h), Some(p)) = (self.corner_hint(), self.player) {
                let tp = self.entrants[p].tp;
                let n = self.n();
                let seg = self.world.track.length / n as f32;
                if h.brake_in > 0.0 && h.brake_in < 200.0 {
                    let i = tp.index + ((h.brake_in + tp.t * seg) / seg).round() as usize;
                    let half = self.world.track.width * 0.5;
                    let c = if h.brake_in < 40.0 { Color::new(1.0, 0.2, 0.15, 0.55) } else { Color::new(1.0, 0.8, 0.1, 0.45) };
                    let t = &self.world.track;
                    let (i, j) = (t.step(i, 0), t.step(i, 1));
                    let (hi, hj) = (t.height[i] + 0.05, t.height[j] + 0.05);
                    b.quad([to3(t.lateral(i, half), hi), to3(t.lateral(j, half), hj), to3(t.lateral(j, -half), hj), to3(t.lateral(i, -half), hi)], c);
                }
            }
        }
        // the ghost: see-through, drawn last
        if let Some((pose, car, paint)) = self.ghost_pose() {
            b.flush();
            b.fade = 0.35;
            draw_car(b, None, &view, &all_specs()[car], paint, &Livery::default(), &pose, night);
            b.flush();
            b.fade = 1.0;
        }
        // rain: streaks that fall around the camera
        if self.weather.rain > 0.02 {
            let count = (self.weather.rain * 700.0) as usize;
            let mut r = Rng(0x0BAD_5EED);
            let look = self.camera.target - cam;
            let right = vec3(look.z, 0.0, -look.x).normalize_or_zero() * 0.025;
            let c = Color::new(0.75, 0.8, 0.9, 0.35);
            for _ in 0..count {
                let (x, z, speed, phase) = (r.range(-28.0, 28.0), r.range(-28.0, 28.0), r.range(14.0, 20.0), r.range(0.0, 20.0));
                let y = 14.0 - (self.clock * speed + phase).rem_euclid(20.0);
                let top = cam + vec3(x, y, z);
                let bottom = top - vec3(0.0, 0.7, 0.0);
                b.quad([top - right, top + right, bottom + right, bottom - right], c);
            }
        }
        b.flush();
        self.world.end_fog();
        for p in &self.particles {
            let t = p.age / p.life;
            let s = p.size0 + (p.size1 - p.size0) * t;
            glows.push(p.pos, s, with_alpha(p.color, p.color.a * (1.0 - t)));
        }
        glows.draw(&self.camera, sprite);
        set_default_camera();
    }
}

fn car_heading(world: &World, idx: usize) -> f32 {
    world.track.heading_at(idx)
}

/// Speed the gearbox is laid out for: what the power could reach against the drag alone.
pub(crate) fn gear_speed(p: &crate::physics::CarParams) -> f32 {
    (p.power / p.drag).cbrt()
}

/// Gear (1..6) and rev bar (0..1) shown on the speedometer.
pub fn gear_and_rpm(kmh: f32, top_kmh: f32, wheelspin: f32) -> (u32, f32) {
    let tops = [0.19, 0.33, 0.48, 0.63, 0.80, 1.05];
    let mut lo = 0.0;
    for (i, t) in tops.iter().enumerate() {
        let top = t * top_kmh;
        if kmh < top || i == tops.len() - 1 {
            let f = ((kmh - lo * 0.6) / (top - lo * 0.6)).clamp(0.0, 1.0);
            return (i as u32 + 1, (f + wheelspin * 0.35).min(1.0));
        }
        lo = top;
    }
    (1, 0.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ai::STYLES;
    use crate::cars::PART_COUNT;

    /// A car on a circle (radius 50 m, 25 m/s), as its states would arrive.
    pub(crate) fn circle_snaps() -> VecDeque<NetState> {
        let (r, v) = (50.0f32, 25.0f32);
        (0..10)
            .map(|k| {
                let ts = k as f32 * 0.05;
                let a = v / r * ts;
                NetState {
                    pos: vec2(r * a.cos(), r * a.sin()),
                    vel: vec2(-a.sin(), a.cos()) * v,
                    heading: a,
                    yaw_rate: v / r,
                    ts,
                    ..Default::default()
                }
            })
            .collect()
    }

    #[test]
    fn remote_cars_follow_their_curve() {
        let snaps = circle_snaps();
        // between two states the car stays on the circle (a straight lerp would cut 4 cm inside)
        let mut worst = 0.0f32;
        for k in 0..90 {
            let t = k as f32 * 0.005;
            let (p, _) = sample_remote(&snaps, t);
            worst = worst.max((p.length() - 50.0).abs());
        }
        println!("largest gap to the circle: {:.4} m", worst);
        assert!(worst < 0.005, "{worst}");
        // after the last state: a straight line, MAX_EXTRAPOLATION at most
        let last = *snaps.back().unwrap();
        let (p, _) = sample_remote(&snaps, last.ts + 2.0);
        assert!((p - (last.pos + last.vel * MAX_EXTRAPOLATION)).length() < 1e-4);
        // a jump (back on the road) is not smoothed into a slide
        let mut jumpy = snaps.clone();
        jumpy[5].pos += vec2(200.0, 0.0);
        let (p, _) = sample_remote(&jumpy, 0.23);
        assert_eq!(p, jumpy[4].pos);
    }

    fn ai(name: &str, car: usize, skill: f32) -> EntrantSetup {
        EntrantSetup { name: name.into(), car, paint: car, livery: Livery::default(), levels: [0; PART_COUNT], driver: Driver::Ai, skill, net_id: 0, tune: 0, style: 0 }
    }

    /// A stage on every open road, both ways: a player driven by the AI gets
    /// to the finish, its time is the clock from the start, it beats bronze,
    /// and the car stops before the tyre wall at the end of the road.
    #[test]
    fn a_stage_reaches_the_finish_of_every_road() {
        for road in 0..crate::maps::ROAD_COUNT {
            for reverse in [false, true] {
                let map = crate::maps::MAP_COUNT + road;
                let me = EntrantSetup { driver: Driver::Player, ..ai("Moi", 0, 0.95) };
                let opts = RaceOptions { layout: Layout { reverse, ..Layout::default() }, ..RaceOptions::default() };
                let setup = RaceSetup { map, laps: 1, mode: Mode::Stage, entrants: vec![me], handling: Handling::default(), quality: 0, opts, ghost: None };
                let mut race = Race::new(&setup);
                let m = &all_maps()[map];
                let reference = crate::ai::stage_time(&race.world.track, m.road, m.off_road, &race.entrants[0].car.params, 0.95).expect("the reference run gets to the finish");
                let targets = crate::stage::targets(reference);
                let mut pilot = AiDriver::new(0.95, 0.0);
                let mut t = 0.0;
                while !race.all_finished() && t < 400.0 {
                    let e = &race.entrants[0];
                    let grip = road_grip(&e.car.params, race.world.map.road);
                    let input = pilot.drive(&race.world.track, &e.car, &e.tp, grip, &[], 1.0 / 60.0);
                    race.update(1.0 / 60.0, input);
                    t += 1.0 / 60.0;
                }
                let name = m.name;
                assert!(race.all_finished(), "{name} (reverse {reverse}): not at the finish in {t:.0} s, at {} of {}", race.entrants[0].tp.index, race.world.track.finish);
                let time = race.entrants[0].finish_time.unwrap();
                for _ in 0..60 * 12 {
                    race.update(1.0 / 60.0, Input::default());
                }
                let e = &race.entrants[0];
                println!("{name} (reverse {reverse}): {time:.1} s (reference {reference:.1} s, medals {targets:?}), stopped {:.0} m before the end", (race.world.track.len() - 1 - e.tp.index) as f32 * race.world.track.length / race.world.track.len() as f32);
                assert!((time - race.clock).abs() > 1.0 && time > 30.0, "{name}: the stage time is the time from the start");
                assert!(crate::stage::medal(time, &targets) >= 1, "{name}: an AI driver at 0.95 earns a medal ({time:.1} s against {targets:?})");
                assert!(e.car.speed() < 1.0 && e.tp.index + 4 < race.world.track.len(), "{name}: the car stops before the tyre wall");
            }
        }
    }

    /// On a stage, "R" costs five seconds and the splits are announced.
    #[test]
    fn a_respawn_on_a_stage_costs_five_seconds() {
        let me = EntrantSetup { driver: Driver::Player, ..ai("Moi", 1, 0.95) };
        let setup = RaceSetup { map: crate::maps::MAP_COUNT + 1, laps: 1, mode: Mode::Stage, entrants: vec![me], handling: Handling::default(), quality: 0, opts: RaceOptions::default(), ghost: None };
        let mut race = Race::new(&setup);
        let dt = 1.0 / 60.0;
        let mut pilot = AiDriver::new(0.95, 0.0);
        let (mut penalties, mut splits, mut t) = (0, 0, 0.0f32);
        let mut respawned = false;
        while !race.all_finished() && t < 300.0 {
            let e = &race.entrants[0];
            if e.started && !respawned && t > 20.0 {
                race.respawn(0);
                respawned = true;
            }
            let e = &race.entrants[0];
            let grip = road_grip(&e.car.params, race.world.map.road);
            let input = pilot.drive(&race.world.track, &e.car, &e.tp, grip, &[], dt);
            race.update(dt, input);
            t += dt;
            for ev in &race.events {
                match ev {
                    RaceEvent::Penalty(s) => penalties += *s as i32,
                    RaceEvent::Split { .. } => splits += 1,
                    _ => {}
                }
            }
        }
        let time = race.entrants[0].finish_time.expect("finished");
        assert_eq!(penalties, 5);
        assert_eq!(race.penalty, 5.0);
        assert_eq!(splits, SECTORS - 1, "a split at each sector");
        assert!((time - (race.clock + 5.0)).abs() < 0.05, "the penalty is in the time: {time:.2} s at clock {:.2} s", race.clock);
    }

    /// A full 2-lap race with 6 AI cars on every map: everybody finishes, in a sane time.
    #[test]
    fn six_ai_cars_finish_a_race_on_every_map() {
        for map in 0..crate::maps::MAP_COUNT {
            let setup = RaceSetup {
                map,
                laps: 2,
                mode: Mode::Race,
                entrants: (0..6).map(|k| EntrantSetup { style: k % STYLES.len(), ..ai(&format!("IA {k}"), k % crate::cars::CAR_COUNT, 0.86 + 0.025 * k as f32) }).collect(),
                handling: Handling::default(),
                quality: 0,
                opts: RaceOptions::default(),
                ghost: None,
            };
            let mut race = Race::new(&setup);
            // a long stage takes longer
            let km = (race.world.track.length / 1000.0).max(1.0);
            let mut t = 0.0;
            while !race.all_finished() && t < 300.0 * km {
                race.update(1.0 / 60.0, Input::default());
                t += 1.0 / 60.0;
            }
            let order = race.standings();
            let times: Vec<String> = order.iter().map(|&i| format!("{}:{:.1}", race.entrants[i].setup.name, race.entrants[i].finish_time.unwrap_or(-1.0))).collect();
            println!("map {map}: {}", times.join("  "));
            assert!(race.all_finished(), "map {map}: not every car finished in {:.0} s", 300.0 * km);
            let first = race.entrants[order[0]].finish_time.unwrap();
            let last = race.entrants[*order.last().unwrap()].finish_time.unwrap();
            assert!(last - first < 40.0 * km, "map {map}: the field is spread too far ({first:.1} .. {last:.1})");
        }
    }

    /// Reversed narrow layout with the alternative section, changing weather,
    /// rolling start and no contact: everybody still finishes.
    #[test]
    fn every_option_still_makes_a_race() {
        for map in 0..crate::maps::MAP_COUNT {
            let opts = RaceOptions { layout: Layout { reverse: true, width: -1, alt: true }, weather: 3, rolling: true, collisions: false, ..RaceOptions::default() };
            let setup = RaceSetup { map, laps: 2, mode: Mode::Race, entrants: (0..4).map(|k| EntrantSetup { style: k, ..ai(&format!("IA {k}"), k % 3, 0.9) }).collect(), handling: Handling::default(), quality: 0, opts, ghost: None };
            let mut race = Race::new(&setup);
            // a rolling start: the cars are already moving when the lights go out
            assert!(race.entrants.iter().all(|e| e.car.speed() > 1.0), "map {map}: rolling start");
            let km = (race.world.track.length / 1000.0).max(1.0);
            let mut t = 0.0;
            while !race.all_finished() && t < 400.0 * km {
                race.update(1.0 / 60.0, Input::default());
                t += 1.0 / 60.0;
            }
            println!("map {map}: finished in {t:.1} s, wet {:.2}, rain {:.2}", race.weather.wet, race.weather.rain);
            assert!(race.all_finished(), "map {map}: not every car finished");
        }
    }

    /// A timed race ends at the first crossing of the leader after the time is up.
    #[test]
    fn timed_race_ends_with_the_flag() {
        let opts = RaceOptions { minutes: 1, ..RaceOptions::default() };
        let setup = RaceSetup { map: 0, laps: 999, mode: Mode::Race, entrants: (0..3).map(|k| ai(&format!("IA {k}"), k, 0.9)).collect(), handling: Handling::default(), quality: 0, opts, ghost: None };
        let mut race = Race::new(&setup);
        let mut t = 0.0;
        while !race.all_finished() && t < 400.0 {
            race.update(1.0 / 60.0, Input::default());
            t += 1.0 / 60.0;
        }
        assert!(race.all_finished());
        let order = race.standings();
        let leader = &race.entrants[order[0]];
        println!("timed race: leader {} laps in {:.1} s", leader.laps_done, leader.finish_time.unwrap());
        assert!(leader.finish_time.unwrap() >= 60.0);
        assert!(race.entrants.iter().all(|e| e.laps_done >= 1 && e.laps_done <= leader.laps_done));
    }

    /// The player's laps: sectors add up to the lap, the best lap becomes the
    /// session ghost, the gap to it is live, and the replay puts the cars back.
    #[test]
    fn player_laps_make_sectors_a_ghost_and_a_replay() {
        let me = EntrantSetup { driver: Driver::Player, ..ai("Moi", 1, 0.95) };
        let setup = RaceSetup { map: 0, laps: 3, mode: Mode::TimeTrial, entrants: vec![me], handling: Handling::default(), quality: 0, opts: RaceOptions::default(), ghost: None };
        let mut race = Race::new(&setup);
        let mut pilot = AiDriver::new(0.95, 0.0);
        let mut deltas = 0;
        let mut t = 0.0;
        while !race.all_finished() && t < 400.0 {
            let e = &race.entrants[0];
            let grip = road_grip(&e.car.params, race.world.map.road);
            let input = pilot.drive(&race.world.track, &e.car, &e.tp, grip, &[], 1.0 / 60.0);
            race.update(1.0 / 60.0, input);
            if race.live_delta().is_some() {
                deltas += 1;
            }
            t += 1.0 / 60.0;
        }
        assert!(race.all_finished(), "3 laps in {t:.0} s");
        let e = &race.entrants[0];
        let ghost = race.session_ghost.as_ref().expect("a session ghost");
        assert!((ghost.lap - e.best_lap.unwrap()).abs() < 1e-4);
        let last: f32 = race.last_sectors.iter().map(|s| s.expect("every sector timed")).sum();
        println!("last lap {:.3}, sectors {:?}, best {:?}, {deltas} frames with a gap", e.last_lap.unwrap(), race.last_sectors, race.best_sectors);
        assert!((last - e.last_lap.unwrap()).abs() < 0.02, "sectors add up to the lap");
        assert!(deltas > 60 * 30, "a live gap during laps 2 and 3");
        // the replay
        let end = race.entrants[0].car.pos;
        assert!(race.recording.duration() > 100.0);
        race.start_replay();
        race.replay = Some(race.recording.duration() * 0.5);
        race.replay_update(1.0 / 60.0);
        let mid = race.entrants[0].car.pos;
        assert!((mid - end).length() > 20.0, "the replay moved the car");
        assert!(race.world.track.on_track(&race.world.track.locate(mid)), "and put it on the road");
    }

    /// Training: no countdown, no laps, no finish, but "R" still knows the last checkpoint.
    #[test]
    fn training_has_no_clock_and_never_ends() {
        let setup = RaceSetup { map: 0, laps: 3, mode: Mode::Training, entrants: vec![ai("Essai", 0, 0.95)], handling: Handling::default(), quality: 0, opts: RaceOptions::default(), ghost: None };
        let mut race = Race::new(&setup);
        assert!(race.started(), "training starts at once");
        let mut events = 0;
        let mut checkpoints = std::collections::HashSet::new();
        for _ in 0..(150 * 60) {
            race.update(1.0 / 60.0, Input::default());
            events += race.events.iter().filter(|e| matches!(e, RaceEvent::Lap { .. } | RaceEvent::Finish { .. } | RaceEvent::Light(_) | RaceEvent::Go)).count();
            checkpoints.insert(race.entrants[0].last_cp_index);
        }
        println!("training: {} checkpoints seen, clock {:.1} s", checkpoints.len(), race.clock);
        assert_eq!(events, 0, "no lap, finish or countdown event in training");
        assert!(race.entrants[0].finish_time.is_none() && race.entrants[0].laps_done == 0);
        assert!(checkpoints.len() >= CHECKPOINTS, "every checkpoint passed: {checkpoints:?}");
    }
}
