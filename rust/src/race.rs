//! One race: the grid, the countdown, physics for every car, laps and
//! checkpoints, standings, collisions (cars, scenery, guard rails), smoke,
//! dust and skid marks, and the camera.
//! Port twin: ../csharp/Race.cs.

use crate::ai::{road_grip, wrap_angle, AiDriver};
use crate::cars::{all_specs, build_params, Handling, Levels};
use crate::gfx::{to3, with_alpha, Batch, Billboards};
use crate::maps::all_maps;
use crate::physics::{Car, Input};
use crate::track::{Rng, TrackPos, CHECKPOINTS};
use crate::world::{draw_car, dust_color, grid_slot, CarPose, World, RAIL_GAP};
use macroquad::prelude::*;
use std::collections::VecDeque;

pub const PHYSICS_DT: f32 = 1.0 / 240.0;
/// Countdown length before the lights go out (s).
pub const COUNTDOWN: f32 = 4.0;
pub const CAMERA_NAMES: [&str; 3] = ["Poursuite", "Poursuite loin", "Capot"];
/// Prize money by finishing position (race against the AI or online).
pub const PRIZES: [u32; 6] = [1200, 800, 500, 300, 200, 100];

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
    pub levels: Levels,
    pub driver: Driver,
    pub skill: f32,
    pub net_id: u8,
}

pub struct RaceSetup {
    pub map: usize,
    pub laps: usize,
    pub mode: Mode,
    pub entrants: Vec<EntrantSetup>,
    pub handling: Handling,
    pub quality: usize,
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
    last_skid: [Option<Vec2>; 2],
    smoke_acc: f32,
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
            heading: self.car.heading,
            steer: self.car.steer,
            roll: self.roll,
            pitch: self.pitch,
            wheel_spin: self.wheel_spin,
            braking: self.input.brake > 0.1 || self.input.handbrake,
        }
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
}

pub struct Race {
    pub world: World,
    pub mode: Mode,
    pub laps: usize,
    pub entrants: Vec<Entrant>,
    /// local player's entrant, None in the menu demo
    pub player: Option<usize>,
    /// race clock: negative during the countdown
    pub clock: f32,
    pub events: Vec<RaceEvent>,
    pub camera: Camera3D,
    pub cam_mode: usize,
    /// camera field of view at rest (degrees), from the settings
    pub fov: f32,
    /// labels of the camera and "back on the road" keys, for the HUD
    pub key_hints: (String, String),
    cam_yaw: f32,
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
        let world = World::new(map, setup.quality);
        let mut entrants = Vec::new();
        for (slot, e) in setup.entrants.iter().enumerate() {
            let spec = &all_specs()[e.car];
            let handling = if e.driver == Driver::Player { setup.handling } else { Handling::default() };
            let params = build_params(spec, &e.levels, handling);
            let (idx, lane) = grid_slot(&world.track, slot);
            let pos = world.track.lateral(idx, lane);
            let car = Car::new(pos, world.track.heading_at(idx), params.clone());
            let tp = world.track.locate(pos);
            let top_kmh = 0.9 * (params.power / params.drag).cbrt() * 3.6;
            entrants.push(Entrant {
                setup: e.clone(),
                car,
                ai: AiDriver::new(e.skill, lane * 0.4),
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
                last_skid: [None, None],
                smoke_acc: 0.0,
                snaps: VecDeque::new(),
                clock_offset: None,
                net: if e.driver == Driver::Remote { Some(NetState { pos, heading: car_heading(&world, idx), progress: tp.index as f32 / world.track.len() as f32 - 1.0, ..Default::default() }) } else { None },
                top_kmh,
            });
        }
        let player = entrants.iter().position(|e| e.setup.driver == Driver::Player);
        let cam_yaw = entrants.first().map_or(0.0, |e| e.car.heading);
        Race {
            world,
            mode: setup.mode,
            laps: setup.laps,
            entrants,
            player,
            clock: if setup.mode == Mode::Training { 0.0 } else { -COUNTDOWN },
            events: Vec::new(),
            camera: Camera3D::default(),
            cam_mode: 0,
            fov: 55.0,
            key_hints: ("C".into(), "R".into()),
            cam_yaw,
            // the demo camera starts behind the last car, where nothing blocks the view
            demo_focus: setup.entrants.len().saturating_sub(1),
            demo_timer: 0.0,
            accumulator: 0.0,
            particles: Vec::new(),
            skids: VecDeque::new(),
            max_particles: [250, 500, 800][setup.quality.min(2)],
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

    /// Puts a car back on the road at its last checkpoint.
    pub fn respawn(&mut self, i: usize) {
        let n = self.n();
        let e = &mut self.entrants[i];
        let idx = e.last_cp_index % n;
        let pos = self.world.track.lateral(idx, e.ai.lane);
        let params = e.car.params.clone();
        e.car = Car::new(pos, self.world.track.heading_at(idx), params);
        e.tp = self.world.track.locate(pos);
        e.last_skid = [None, None];
        e.stuck = 0.0;
    }

    // ---------------------------------------------------------------- update

    /// Advances the race by `dt`; `player_input` drives the local player.
    pub fn update(&mut self, dt: f32, player_input: Input) {
        self.events.clear();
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
        let n = self.n();
        let others: Vec<(Vec2, f32)> = self.entrants.iter().map(|e| (e.car.pos, e.car.speed())).collect();
        let map = self.world.map;
        for i in 0..self.entrants.len() {
            let e = &mut self.entrants[i];
            let finished = e.finish_time.is_some();
            e.input = match e.setup.driver {
                Driver::Player if self.clock >= 0.0 && !finished => player_input,
                Driver::Player if finished => Input { brake: 0.4, ..Default::default() },
                Driver::Ai if self.clock >= 0.0 => {
                    let grip = road_grip(&e.car.params, map.road);
                    let mut near: Vec<(Vec2, f32)> = others.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, o)| *o).collect();
                    near.retain(|(p, _)| p.distance_squared(e.car.pos) < 400.0);
                    let mut input = e.ai.drive(&self.world.track, &e.car, &e.tp, grip, &near, dt);
                    if finished {
                        input.throttle *= 0.5;
                    }
                    input
                }
                _ => Input { handbrake: true, ..Default::default() },
            };
        }

        // physics at a fixed step
        self.accumulator += dt;
        while self.accumulator >= PHYSICS_DT {
            for e in self.entrants.iter_mut().filter(|e| e.is_local()) {
                let surface = if e.off_road { map.off_road } else { map.road };
                e.car.step(&e.input, surface, PHYSICS_DT);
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
        }

        self.collide_rails();
        self.collide_props();
        self.collide_cars();
        if self.started() {
            self.update_laps(n);
        }
        self.update_stuck(dt);
        self.update_body(dt);
        self.update_effects(dt);
        self.update_camera(dt);
    }

    fn update_laps(&mut self, n: usize) {
        let width = self.world.track.width;
        for i in 0..self.entrants.len() {
            let e = &mut self.entrants[i];
            if !e.is_local() || e.finish_time.is_some() {
                continue;
            }
            let cp_index = self.world.track.checkpoint_index(e.next_cp);
            let rel = (e.tp.index + n - cp_index) % n;
            if rel < 10 && e.tp.dist < width * 0.5 + 14.0 {
                e.last_cp_index = cp_index;
                // training: checkpoints only say where "R" puts the car back
                if self.mode != Mode::Training && e.next_cp == 0 {
                    if !e.started {
                        e.started = true;
                    } else {
                        let lap_time = self.clock - e.lap_start;
                        e.lap_start = self.clock;
                        e.laps_done += 1;
                        e.last_lap = Some(lap_time);
                        let best = e.best_lap.is_none_or(|b| lap_time < b);
                        if best {
                            e.best_lap = Some(lap_time);
                        }
                        self.events.push(RaceEvent::Lap { entrant: i, time: lap_time, best });
                        if e.laps_done >= self.laps {
                            e.finish_time = Some(self.clock);
                            self.events.push(RaceEvent::Finish { entrant: i, time: self.clock });
                        }
                    }
                }
                e.next_cp = (e.next_cp + 1) % CHECKPOINTS;
            }
            let dir = self.world.track.dir[e.tp.index];
            e.wrong_way = e.car.speed() > 4.0 && e.car.vel.normalize_or_zero().dot(dir) < -0.3;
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
                            self.skids.push_back(([to3(last - side, 0.03), to3(last + side, 0.03), to3(w + side, 0.03), to3(w - side, 0.03)], intensity));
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
            let rate = if dusty { (speed / 30.0).min(1.0) * 18.0 + intensity * 30.0 } else { intensity * 45.0 };
            e.smoke_acc += rate * dt;
            let color = dust_color(map, e.off_road);
            while e.smoke_acc >= 1.0 {
                e.smoke_acc -= 1.0;
                for w in wheels {
                    if self.particles.len() >= self.max_particles {
                        break;
                    }
                    let r = &mut self.rng;
                    self.particles.push(Particle {
                        pos: vec3(w.x + r.range(-0.25, 0.25), 0.3, w.y + r.range(-0.25, 0.25)),
                        vel: vec3(e.car.vel.x * 0.2 + r.range(-0.8, 0.8), r.range(0.4, 1.2), e.car.vel.y * 0.2 + r.range(-0.8, 0.8)),
                        age: 0.0,
                        life: r.range(1.0, 2.0),
                        size0: 0.5,
                        size1: r.range(2.6, 4.0),
                        color,
                    });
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
        self.player.unwrap_or(self.demo_focus.min(self.entrants.len().saturating_sub(1)))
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
        let car = to3(e.car.pos, 0.0);
        let speed = e.car.speed();
        let vel_heading = if speed > 3.0 { e.car.vel.x.atan2(e.car.vel.y) } else { e.car.heading };
        let desired = e.car.heading + wrap_angle(vel_heading - e.car.heading) * 0.55;
        self.cam_yaw += wrap_angle(desired - self.cam_yaw) * (1.0 - (-dt * 5.0).exp());
        let back = vec3(self.cam_yaw.sin(), 0.0, self.cam_yaw.cos());
        let fwd = to3(e.car.forward(), 0.0);
        let fov = self.fov + (speed * 3.6 * 0.05).min(14.0);
        let tall = all_specs()[e.setup.car].model.deck();
        let mode = if self.player.is_none() { 1 } else { self.cam_mode };
        let (position, target) = match mode {
            0 => (car - back * 7.5 + Vec3::Y * (2.3 + tall), car + back * 3.0 + Vec3::Y * 1.0),
            1 => (car - back * 12.0 + Vec3::Y * (4.0 + tall), car + back * 3.0 + Vec3::Y * 1.2),
            _ => (car + fwd * 0.4 + Vec3::Y * (tall + 0.35), car + fwd * 10.0 + Vec3::Y * (tall * 0.8)),
        };
        self.camera = Camera3D { position, target, up: Vec3::Y, fovy: fov.to_radians(), z_near: 0.3, z_far: 3000.0, ..Default::default() };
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
        self.world.draw_sky(b, self.camera.position);
        self.world.draw_static(glows, self.camera.position);
        for (quad, a) in &self.skids {
            b.quad(*quad, Color::new(0.05, 0.05, 0.06, 0.5 * a));
        }
        let (lit, green) = self.lights();
        self.world.draw_gantry(b, lit, green);
        let night = self.world.map.night;
        let cam = self.camera.position;
        for e in &self.entrants {
            if e.car.pos.distance_squared(vec2(cam.x, cam.z)) > 700.0 * 700.0 {
                continue;
            }
            draw_car(b, Some(&mut *glows), &all_specs()[e.setup.car], e.setup.paint, &e.pose(), night);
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
        EntrantSetup { name: name.into(), car, paint: car, levels: [0; PART_COUNT], driver: Driver::Ai, skill, net_id: 0 }
    }

    /// A full 2-lap race with 6 AI cars on every map: everybody finishes, in a sane time.
    #[test]
    fn six_ai_cars_finish_a_race_on_every_map() {
        for map in 0..3 {
            let setup = RaceSetup {
                map,
                laps: 2,
                mode: Mode::Race,
                entrants: (0..6).map(|k| ai(&format!("IA {k}"), k % 3, 0.86 + 0.025 * k as f32)).collect(),
                handling: Handling::default(),
                quality: 0,
            };
            let mut race = Race::new(&setup);
            let mut t = 0.0;
            while !race.all_finished() && t < 300.0 {
                race.update(1.0 / 60.0, Input::default());
                t += 1.0 / 60.0;
            }
            let order = race.standings();
            let times: Vec<String> = order.iter().map(|&i| format!("{}:{:.1}", race.entrants[i].setup.name, race.entrants[i].finish_time.unwrap_or(-1.0))).collect();
            println!("map {map}: {}", times.join("  "));
            assert!(race.all_finished(), "map {map}: not every car finished in 300 s");
            let first = race.entrants[order[0]].finish_time.unwrap();
            let last = race.entrants[*order.last().unwrap()].finish_time.unwrap();
            assert!(last - first < 40.0, "map {map}: the field is spread too far ({first:.1} .. {last:.1})");
        }
    }

    /// Training: no countdown, no laps, no finish, but "R" still knows the last checkpoint.
    #[test]
    fn training_has_no_clock_and_never_ends() {
        let setup = RaceSetup { map: 0, laps: 3, mode: Mode::Training, entrants: vec![ai("Essai", 0, 0.95)], handling: Handling::default(), quality: 0 };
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
