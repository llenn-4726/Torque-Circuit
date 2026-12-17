//! Online races: the host checks the other players instead of trusting them.
//! From the states it receives, it rejects impossible moves (teleports,
//! speeds no car can reach), follows each car through the checkpoints in
//! order, counts the laps and times the finish with its own clock. The host
//! then sends the official progress and finish times to everybody.

use crate::cars::{build_params, measure, specs, Handling, MAX_LEVEL, PART_COUNT};
use crate::maps::maps;
use crate::net::PlayerInfo;
use crate::track::{Track, CHECKPOINTS};
use crate::world::grid_slot;
use crate::track::Layout;
use macroquad::math::Vec2;

/// Margin over the fastest the car could go with every upgrade.
pub(crate) const SPEED_MARGIN: f32 = 1.25;
/// Distance always allowed between two states (m): network jitter, collisions.
pub(crate) const SLACK: f32 = 10.0;
/// Distance a car may creep from its grid box before the start (m).
pub(crate) const GRID_SLACK: f32 = 4.0;
/// Impossible states before the player is sent away.
pub const MAX_STRIKES: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// a believable state: relay it with this official progress
    Accept { progress: f32 },
    /// a believable state that completes the race
    Finished { progress: f32, time: f32 },
    /// an impossible move: do not relay it
    Drop,
    /// too many impossible moves
    Kick,
}

struct Judged {
    id: u8,
    grid: Vec2,
    pos: Vec2,
    seen: f32,
    index: usize,
    t: f32,
    next_cp: usize,
    last_cp_index: usize,
    started: bool,
    laps_done: usize,
    finish: Option<f32>,
    strikes: u32,
    vmax: f32,
}

pub struct Referee {
    track: Track,
    laps: usize,
    cars: Vec<Judged>,
}

impl Referee {
    /// `players` in grid order, as in the start message (player 0, the host, is not checked).
    pub fn new(map: usize, layout: Layout, laps: usize, players: &[PlayerInfo]) -> Referee {
        let m = &maps()[map.min(crate::maps::MAP_COUNT - 1)];
        let track = Track::for_map(m, layout);
        let cars = players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.id != 0)
            .map(|(slot, p)| {
                let (idx, lane) = grid_slot(&track, slot);
                let grid = track.lateral(idx, lane);
                let spec = &specs()[p.car.min(crate::cars::CAR_COUNT - 1)];
                let top = measure(&build_params(spec, &[MAX_LEVEL; PART_COUNT], Handling::default())).top_speed_kmh / 3.6;
                Judged {
                    id: p.id,
                    grid,
                    pos: grid,
                    seen: -10.0,
                    index: track.locate(grid).index,
                    t: 0.0,
                    next_cp: 0,
                    last_cp_index: idx,
                    started: false,
                    laps_done: 0,
                    finish: None,
                    strikes: 0,
                    vmax: top * SPEED_MARGIN,
                }
            })
            .collect();
        Referee { track, laps, cars }
    }

    /// Judges the state of player `id` at position `pos`, received at race time `clock`
    /// (negative during the countdown).
    pub fn observe(&mut self, id: u8, pos: Vec2, clock: f32) -> Verdict {
        let track = &self.track;
        let n = track.len();
        let Some(c) = self.cars.iter_mut().find(|c| c.id == id) else { return Verdict::Drop };
        if !pos.is_finite() {
            return strike(c);
        }
        let elapsed = (clock - c.seen).max(0.0);
        let plausible = if clock < 0.0 {
            // the cars wait on the grid until the lights go out
            pos.distance(c.grid) <= GRID_SLACK
        } else {
            let reach = c.vmax * elapsed + SLACK;
            // "back on the road" puts the car at its last checkpoint; the car may
            // have passed the next one a moment before the host saw it
            let near = |i: usize| pos.distance(track.center[i % n]) <= track.width * 0.5 + 6.0;
            let next = track.checkpoint_index(c.next_cp);
            let respawn = near(c.last_cp_index) || (near(next) && c.pos.distance(track.center[next]) < 60.0);
            pos.distance(c.pos) <= reach || respawn
        };
        if !plausible {
            return strike(c);
        }
        c.pos = pos;
        c.seen = clock.max(c.seen);
        let tp = track.locate_near(pos, c.index);
        c.index = tp.index;
        c.t = tp.t;
        if c.finish.is_some() {
            return Verdict::Accept { progress: self.laps as f32 + 0.01 };
        }

        // checkpoints in order, as in Race::update_laps
        let mut finished = None;
        if clock >= 0.0 {
            let cp_index = track.checkpoint_index(c.next_cp);
            let rel = (tp.index + n - cp_index) % n;
            if rel < 10 && tp.dist < track.width * 0.5 + 14.0 {
                c.last_cp_index = cp_index;
                if c.next_cp == 0 {
                    if !c.started {
                        c.started = true;
                    } else {
                        c.laps_done += 1;
                        if c.laps_done >= self.laps {
                            c.finish = Some(clock);
                            finished = Some(clock);
                        }
                    }
                }
                c.next_cp = (c.next_cp + 1) % CHECKPOINTS;
            }
        }
        let frac = (c.index as f32 + c.t) / n as f32;
        let progress = if c.finish.is_some() {
            self.laps as f32 + 0.01
        } else if c.started {
            c.laps_done as f32 + frac
        } else {
            frac - 1.0
        };
        match finished {
            Some(time) => Verdict::Finished { progress, time },
            None => Verdict::Accept { progress },
        }
    }
}

fn strike(c: &mut Judged) -> Verdict {
    c.strikes += 1;
    if c.strikes >= MAX_STRIKES { Verdict::Kick } else { Verdict::Drop }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{road_grip, AiDriver};
    use crate::physics::{Car, Input};

    fn players() -> Vec<PlayerInfo> {
        vec![PlayerInfo { id: 0, name: "Hôte".into(), car: 0, color: 0, livery: Default::default() }, PlayerInfo { id: 1, name: "Ana".into(), car: 0, color: 1, livery: Default::default() }]
    }

    /// An honest car driven from its grid box: one lap, timed by the referee
    /// like the car's own race clock would time it.
    #[test]
    fn honest_lap_is_counted_and_timed() {
        let map = 0;
        let m = &maps()[map];
        let track = Track::new(&m.shape, m.width);
        let mut referee = Referee::new(map, Layout::default(), 1, &players());
        let (idx, lane) = grid_slot(&track, 1);
        let params = build_params(&specs()[0], &[0; PART_COUNT], Handling::default());
        let grip = road_grip(&params, m.road);
        let mut car = Car::new(track.lateral(idx, lane), track.heading_at(idx), params);
        let mut ai = AiDriver::new(0.95, lane * 0.4);
        let mut tp = track.locate(car.pos);
        let dt = 1.0 / 240.0;
        let mut clock = -4.0f32;
        let mut started = false;
        let mut next_cp = 0;
        let mut own_finish = None;
        let mut official = None;
        let mut frame = 0;
        while clock < 120.0 && official.is_none() {
            let input = if clock >= 0.0 { ai.drive(&track, &car, &tp, grip, &[], dt * 4.0) } else { Input { handbrake: true, ..Default::default() } };
            for _ in 0..4 {
                car.step(&input, if track.on_track(&tp) { m.road } else { m.off_road }, dt);
            }
            clock += dt * 4.0;
            tp = track.locate_near(car.pos, tp.index);
            // the car's own lap logic (Race::update_laps), for comparison
            if clock >= 0.0 && own_finish.is_none() {
                let cp = track.checkpoint_index(next_cp);
                if (tp.index + track.len() - cp) % track.len() < 10 && tp.dist < track.width * 0.5 + 14.0 {
                    if next_cp == 0 {
                        if started {
                            own_finish = Some(clock);
                        }
                        started = true;
                    }
                    next_cp = (next_cp + 1) % CHECKPOINTS;
                }
            }
            // a state every 3 frames (20 Hz at 60 fps)
            frame += 1;
            if frame % 3 == 0 {
                match referee.observe(1, car.pos, clock) {
                    Verdict::Finished { time, .. } => official = Some(time),
                    Verdict::Accept { .. } => {}
                    v => panic!("honest state refused at {clock:.2} s: {v:?}"),
                }
            }
        }
        let (own, official) = (own_finish.expect("lap done"), official.expect("referee saw the lap"));
        println!("own lap {own:.2} s, official {official:.2} s");
        assert!((own - official).abs() < 0.2);
    }

    #[test]
    fn teleports_and_shortcuts_do_not_count() {
        let map = 0;
        let m = &maps()[map];
        let track = Track::new(&m.shape, m.width);
        let mut referee = Referee::new(map, Layout::default(), 1, &players());
        let (idx, lane) = grid_slot(&track, 1);
        let grid = track.lateral(idx, lane);
        // leaving the grid before the start
        assert_eq!(referee.observe(1, grid + Vec2::new(0.0, 20.0), -1.0), Verdict::Drop);
        assert!(matches!(referee.observe(1, grid, -0.5), Verdict::Accept { .. }));
        // a jump half a lap away
        let far = track.center[track.len() / 2];
        assert_eq!(referee.observe(1, far, 0.5), Verdict::Drop);
        // hopping from checkpoint to checkpoint fast enough to look possible,
        // but skipping one: the lap is never completed
        let mut clock = 1.0;
        for round in 0..3 {
            for cp in 0..CHECKPOINTS {
                if round == 1 && cp == 3 {
                    continue;
                }
                clock += 8.0;
                let v = referee.observe(1, track.center[track.checkpoint_index(cp)], clock);
                assert!(!matches!(v, Verdict::Finished { .. }), "a lap with a skipped checkpoint finished the race");
            }
        }
        // too many impossible states: the player is sent away
        let mut last = Verdict::Drop;
        for _ in 0..MAX_STRIKES {
            last = referee.observe(1, Vec2::new(1e6, 1e6), clock);
        }
        assert_eq!(last, Verdict::Kick);
    }
}
