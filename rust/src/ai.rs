//! AI driver: looks ahead along the track, works out how fast it can take
//! each coming corner, brakes in time, and steers toward a point on its lane.

use crate::physics::{Car, CarParams, Input, Surface};
use crate::track::{Track, TrackPos};
use std::f32::consts::{PI, TAU};

pub fn wrap_angle(a: f32) -> f32 {
    let mut a = (a + PI) % TAU;
    if a < 0.0 {
        a += TAU;
    }
    a - PI
}

/// Share of the grip used to plan braking for the next corner.
pub(crate) const BRAKE_PLAN: f32 = 0.45;
/// Share of the grip used in the corner itself.
pub(crate) const CORNER_MARGIN: f32 = 0.85;

/// Grip the AI plans with on this road surface (same blend as the physics),
/// trusting loose surfaces a little less: the rear slides out there under power.
pub fn road_grip(params: &CarParams, road: Surface) -> f32 {
    let mu = (params.mu_front + params.mu_rear) * 0.5;
    mu * (road.grip + (1.0 - road.grip) * road.loose * params.offroad) * (1.0 - LOOSE_DOUBT * road.loose)
}

pub(crate) const LOOSE_DOUBT: f32 = 0.10;

/// How an AI driver races.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// share of the corner speed it dares (× CORNER_MARGIN)
    pub corner: f32,
    /// how hard it plans to brake (× BRAKE_PLAN): later braking above 1
    pub brake: f32,
    /// a car this close ahead (m) makes it try to pass
    pub reach: f32,
    /// side gap it wants to a car it passes (m)
    pub gap: f32,
    /// covers the inside when a car comes up behind
    pub defend: bool,
}

/// The personalities: (name, style). 0 is the default driver.
pub const STYLES: [(&str, Style); 4] = [
    ("équilibré", Style { corner: 1.0, brake: 1.0, reach: 14.0, gap: 2.6, defend: false }),
    ("prudent", Style { corner: 0.97, brake: 0.9, reach: 9.0, gap: 3.2, defend: false }),
    ("défensif", Style { corner: 1.0, brake: 1.0, reach: 12.0, gap: 2.6, defend: true }),
    ("agressif", Style { corner: 1.02, brake: 1.1, reach: 22.0, gap: 2.0, defend: false }),
];

#[derive(Clone, Copy, Debug)]
pub struct AiDriver {
    /// 0..1, share of the grip the driver dares to use
    pub skill: f32,
    /// preferred distance from the centre line (m, + = left)
    pub lane: f32,
    /// current lane, eases toward `lane` or an overtaking lane
    pub offset: f32,
    /// index in `STYLES`
    pub style: usize,
}

impl AiDriver {
    pub fn new(skill: f32, lane: f32) -> AiDriver {
        AiDriver { skill, lane, offset: lane, style: 0 }
    }

    pub fn with_style(mut self, style: usize) -> AiDriver {
        self.style = style.min(STYLES.len() - 1);
        self
    }

    /// Highest speed allowed now, given the corners within 90 segments ahead.
    /// `brake_g`: what the brakes alone can do (g), so better brakes let the driver brake later.
    fn safe_speed(track: &Track, from: usize, grip: f32, brake_g: f32, skill: f32, style: &Style) -> f32 {
        let n = track.len();
        let seg = track.length / n as f32;
        let mut best = 80.0f32;
        // planned braking stays well below the grip: the brake law lags a little
        let mut decel = BRAKE_PLAN * style.brake * grip.min(brake_g) * 9.81 * skill;
        // downhill the brakes fight gravity too: plan the braking earlier
        decel = (decel + 9.81 * track.grade(from).min(0.0)).max(1.0);
        for k in 1..90 {
            let i = track.step(from, k);
            // radius from the change of direction over 2 segments: short
            // hairpins hide inside any wider window
            let d1 = track.dir[track.step(i, -1)];
            let d2 = track.dir[track.step(i, 1)];
            let angle = d1.perp_dot(d2).atan2(d1.dot(d2)).abs().max(1e-3);
            let radius = 2.0 * seg / angle;
            let v_corner = (grip * 9.81 * radius * skill * CORNER_MARGIN * style.corner).sqrt();
            let dist = k as f32 * seg;
            best = best.min((v_corner * v_corner + 2.0 * decel * dist).sqrt());
        }
        best.clamp(10.0, 80.0)
    }

    /// `others`: positions and velocities of the other cars, to overtake them.
    pub fn drive(&mut self, track: &Track, car: &Car, tp: &TrackPos, grip: f32, others: &[(macroquad::math::Vec2, f32)], dt: f32) -> Input {
        let n = track.len();
        let speed = car.speed();
        let fwd = car.forward();
        let style = STYLES[self.style.min(STYLES.len() - 1)].1;

        // overtaking: if a car is just ahead in our lane, move to the other side;
        // a defender covers the side of a car coming up behind
        let mut target_offset = self.lane;
        let mut passing = false;
        let mut beside = false;
        let room = track.width * 0.5 - 2.0;
        for (pos, _) in others {
            let rel = *pos - car.pos;
            let ahead = rel.dot(fwd);
            if ahead > 1.0 && ahead < style.reach {
                let other = track.locate_near(*pos, tp.index);
                if (other.offset - self.offset).abs() < style.gap {
                    target_offset = if other.offset > 0.0 { -room * 0.6 } else { room * 0.6 };
                    passing = true;
                }
            } else if style.defend && !passing && ahead < -1.0 && ahead > -12.0 {
                let other = track.locate_near(*pos, tp.index);
                target_offset = other.offset.clamp(-room * 0.5, room * 0.5);
            }
            if ahead.abs() < 4.0 && rel.length() < 4.5 {
                beside = true;
            }
        }
        let max_off = (track.width * 0.5 - 1.8).max(0.0);
        self.offset += (target_offset.clamp(-max_off, max_off) - self.offset).clamp(-2.0 * dt, 2.0 * dt);

        // aim point ahead on the lane, further at speed (in metres, not segments)
        let seg = track.length / n as f32;
        let mut look = ((15.5 + speed * 0.93) / seg).round().max(2.0) as usize;
        // shorten the aim in tight corners on narrow roads, so the straight line
        // to the aim point never leaves the road: the driver would cut the corner
        let margin = (track.width * 0.5 - 1.5).max(0.5);
        let mut target = track.lateral(tp.index + look, self.offset);
        while look > 2 {
            let chord = target - car.pos;
            let len2 = chord.length_squared().max(1e-3);
            let cuts = (1..look).any(|j| {
                let c = track.center[track.step(tp.index, j as isize)];
                let t = ((c - car.pos).dot(chord) / len2).clamp(0.0, 1.0);
                (car.pos + chord * t).distance(c) > margin
            });
            if !cuts {
                break;
            }
            look -= 1;
            target = track.lateral(tp.index + look, self.offset);
        }
        let to = target - car.pos;
        // > 0 when the target is on the car's left
        let err = wrap_angle(to.x.atan2(to.y) - car.heading);
        let brake_g = car.params.brake_force / (car.params.mass * 9.81);
        let target_speed = Self::safe_speed(track, tp.index, grip, brake_g, self.skill, &style);
        let slip = car.slip_angle().abs();
        // traction control: cut the power as soon as the car starts to slide
        let traction = ((0.18 - slip) / 0.14).clamp(0.0, 1.0);
        let mut throttle = ((target_speed - speed) * 0.35).clamp(0.0, 1.0) * traction;
        // a careful driver lifts when wheel to wheel
        if beside && self.style == 1 {
            throttle *= 0.85;
        }
        // firm brake as soon as the car is over the target speed, a little
        // softer while turning hard so the rear does not step out
        let brake = ((speed - target_speed - 0.5) * 0.6).clamp(0.0, 1.0) * (1.0 - err.abs().min(1.0)).clamp(0.4, 1.0);
        // way off the line (spun, pushed): slow down and point back
        let lost = err.abs() > 1.4;
        Input {
            throttle: if lost { 0.35 } else { throttle },
            brake: if lost && speed > 8.0 { 0.6 } else { brake },
            steer: (-err * 2.2).clamp(-1.0, 1.0),
            handbrake: false,
        }
    }
}

/// A driver that slides through the corners on purpose: it follows the AI's
/// line and speed, kicks the tail out with the handbrake as a corner comes,
/// then holds the angle with the throttle while the front wheels catch it.
/// The screenshot tour drives with it, and the tests of the drift mode.
#[derive(Clone, Copy, Debug)]
pub struct DriftPilot {
    pub ai: AiDriver,
    /// slip angle it aims for in a corner (rad)
    pub angle: f32,
    /// handbrake time left (s), and the time until it may pull it again
    kick: f32,
    rest: f32,
    /// how far the tail was out at the last frame (rad)
    last: f32,
    /// the side of the bend the handbrake was pulled for (< 0 left)
    side: f32,
}

impl DriftPilot {
    pub fn new() -> DriftPilot {
        DriftPilot { ai: AiDriver::new(0.9, 0.0), angle: 0.5, kick: 0.0, rest: 0.0, last: 0.0, side: 0.0 }
    }

    pub fn drive(&mut self, track: &Track, car: &Car, tp: &TrackPos, grip: f32, dt: f32) -> Input {
        let mut input = self.ai.drive(track, car, tp, grip, &[], dt);
        let speed = car.speed();
        let seg = track.length / track.len() as f32;
        let slip = car.slip_angle();
        // the bend coming (< 0 to the left), and how far the tail is out toward
        // its outside (in a left bend the car points left of where it goes: slip < 0)
        let bend = track.bend_at(track.step(tp.index, (10.0 / seg) as isize), 5);
        let out = slip * bend.signum();
        let swing = (out - self.last) / dt.max(1e-3);
        self.last = out;
        self.kick -= dt;
        self.rest -= dt;
        if slip.abs() > 0.12 && speed > 5.0 {
            // sliding: steer the path from where the car goes, the front
            // wheels' own pull toward the direction of travel catches the angle
            let look = ((12.0 + speed * 0.8) / seg).round().max(2.0) as isize;
            let to = track.lateral(track.step(tp.index, look), self.ai.offset) - car.pos;
            let err = wrap_angle(to.x.atan2(to.y) - car.vel.x.atan2(car.vel.y));
            // and damp the spin: the yaw the bend asks for against the car's
            let yaw_want = -bend / (2.0 * seg) * speed;
            input.steer = (-err * 1.2 - (yaw_want - car.yaw_rate) * 0.4).clamp(-1.0, 1.0);
        }
        if speed > 10.0 && bend.abs() > 0.012 {
            if out < 0.08 && self.rest <= 0.0 && speed > 13.0 && input.brake < 0.1 {
                self.kick = 0.25;
                self.rest = 1.5;
                self.side = bend.signum();
            }
            // more power swings the tail further out, none past the angle
            input.throttle = if out > self.angle + 0.25 { 0.0 } else { (0.5 + (self.angle - out) * 2.0 - swing * 0.4).clamp(0.0, 1.0) };
        } else if slip.abs() > 0.2 {
            // out of the bend: ease off and let the car straighten
            input.throttle = input.throttle.min(0.4);
        }
        if self.kick > 0.0 {
            // a tug of the handbrake, the wheel turned into the bend
            input.handbrake = true;
            input.throttle = 0.4;
            input.brake = 0.0;
            input.steer = self.side * 0.6;
        }
        input
    }
}

/// One flying lap by an AI driver from just behind the line; returns (lap
/// time, time off the road, lap done). The garage uses it to estimate a lap.
pub fn lap_time(track: &Track, road: Surface, off_road: Surface, params: &CarParams, skill: f32, lane: f32) -> (f32, f32, bool) {
    // the game runs the AI once per frame and the physics 4 times
    const DT: f32 = 1.0 / 240.0;
    let n = track.len();
    let grip = road_grip(params, road);
    let mut car = Car::new(track.lateral(n - 6, lane), track.heading_at(n - 6), params.clone());
    let mut ai = AiDriver::new(skill, lane);
    let mut tp = track.locate(car.pos);
    let (mut progress, mut last, mut time, mut off) = (0usize, tp.index, 0.0f32, 0.0f32);
    let limit = 240.0 * (track.length / 1000.0).max(1.0);
    while progress < n && time < limit {
        let input = ai.drive(track, &car, &tp, grip, &[], DT * 4.0);
        let surface = if track.on_track(&tp) { road } else { off_road };
        car.slope = track.slope(car.pos, &tp);
        for _ in 0..4 {
            car.step(&input, surface, DT);
        }
        time += DT * 4.0;
        tp = track.locate_near(car.pos, tp.index);
        if !track.on_track(&tp) {
            off += DT * 4.0;
        }
        let step = (tp.index + n - last) % n;
        if step < n / 2 {
            progress += step;
        }
        last = tp.index;
    }
    (time, off, progress >= n)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cars::{build_params, specs, Handling, PART_COUNT};
    use crate::maps::maps;

    /// One lap from the grid; returns (lap time, time off the road, lap done).
    fn lap(map: usize, car_index: usize, skill: f32, lane: f32) -> (f32, f32, bool) {
        lap_with(map, car_index, skill, lane, [0; PART_COUNT])
    }

    pub(crate) fn lap_with(map: usize, car_index: usize, skill: f32, lane: f32, levels: [usize; PART_COUNT]) -> (f32, f32, bool) {
        let m = &maps()[map];
        let spec = &specs()[car_index];
        let track = Track::new(&m.shape, m.width);
        let params = build_params(spec, &levels, Handling::default());
        lap_time(&track, m.road, m.off_road, &params, skill, lane)
    }

    /// The drift pilot on every open road: how far it gets and what it scores.
    #[test]
    fn drift_pilot_slides_along_every_road() {
        use crate::drift::{DriftEvent, DriftScore};
        use crate::maps::roads;
        for (ri, m) in roads().iter().enumerate() {
            let mut best = 0;
            for car_index in [0usize, 1] {
                let track = Track::for_map(m, crate::track::Layout::default());
                let params = build_params(&specs()[car_index], &[0; PART_COUNT], Handling::default());
                let grip = road_grip(&params, m.road);
                let (idx, lane) = crate::world::grid_slot(&track, 0);
                let mut car = Car::new(track.lateral(idx, lane), track.heading_at(idx), params);
                car.gearbox = Some(crate::physics::Gearbox::new(crate::race::gear_speed(&car.params), false));
                let mut pilot = DriftPilot::new();
                let mut tp = track.locate(car.pos);
                let mut score = DriftScore::default();
                let (mut t, mut lost, mut links) = (0.0f32, 0, 0);
                let dt = 1.0 / 60.0;
                while tp.index < track.finish && t < 300.0 {
                    let input = pilot.drive(&track, &car, &tp, grip, dt);
                    let surface = if track.on_track(&tp) { m.road } else { m.off_road };
                    for _ in 0..4 {
                        car.step(&input, surface, dt / 4.0);
                    }
                    tp = track.locate_near(car.pos, tp.index);
                    // the walls of a road with barriers
                    let limit = track.width * 0.5 + 0.8 - 1.0;
                    let hit = if m.barriers && tp.offset.abs() > limit {
                        let nrm = track.normal[tp.index] * -tp.offset.signum();
                        car.pos += nrm * (tp.offset.abs() - limit);
                        let vn = car.vel.dot(nrm);
                        if vn < 0.0 {
                            car.vel -= nrm * vn * 1.3;
                        }
                        (-vn / 15.0).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let edge = track.width * 0.5 + if m.barriers { 0.8 } else { 0.0 } - tp.offset.abs() - 1.0;
                    match score.update(dt, car.slip_angle(), car.speed(), track.on_track(&tp), edge, hit) {
                        Some(DriftEvent::Lost(_)) => lost += 1,
                        Some(DriftEvent::Link) => links += 1,
                        _ => {}
                    }
                    t += dt;
                }
                score.bank();
                println!("road {ri} car {car_index}: {:.0} s, {} pts in {} chains ({lost} lost, {links} links), sliding {:.0} s, max {:.0}°, best chain {}", t, score.total, score.chains, score.drift_time, score.max_angle, score.best_chain);
                assert!(tp.index >= track.finish, "the drift pilot never reached the end of {}", m.name);
                best = best.max(score.total);
            }
            // the physics must let a sliding car string a few chains together on every road
            assert!(best > 100, "nobody could hold a slide on {}: {best} pts", m.name);
        }
    }

    #[test]
    fn ai_laps_every_map_with_every_car() {
        let mut failures = Vec::new();
        for (mi, m) in maps().iter().enumerate() {
            for (ci, spec) in specs().iter().enumerate() {
                for skill in [0.86, 0.985] {
                    for lane in [-2.0, 0.0, 2.0] {
                        let (time, off, done) = lap(mi, ci, skill, lane);
                        if lane == 0.0 {
                            println!("map {mi} {:18} {:10} skill {skill:.3}: lap {time:5.1} s, off road {off:4.1} s, avg {:5.1} km/h", m.name, spec.name, Track::new(&m.shape, m.width).length / time * 3.6);
                        }
                        if !done || off > time * 0.05 {
                            failures.push(format!("{} / {} skill {skill} lane {lane}: {time:.1} s, {off:.1} s off", m.name, spec.name));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "AI leaves the road too often: {failures:#?}");
    }

    /// Every layout of every circuit (reversed, alternative section, narrow,
    /// wide) is drivable by the AI.
    #[test]
    fn ai_laps_every_layout() {
        use crate::cars::build_tuned;
        use crate::track::Layout;
        let mut failures = Vec::new();
        for (mi, m) in maps().iter().enumerate() {
            for code in ["r", "a", "ra", "n", "w", "rna", "raw"] {
                let layout = Layout::from_code(code);
                let track = Track::for_map(m, layout);
                let params = build_tuned(&specs()[mi % specs().len()], &[0; PART_COUNT], 0, Handling::default());
                let (time, off, done) = lap_time(&track, m.road, m.off_road, &params, 0.93, 0.0);
                println!("map {mi} {:18} {:24}: lap {time:5.1} s, off road {off:4.1} s, {:.2} km", m.name, layout.label(), track.length / 1000.0);
                if !done || off > time * 0.05 {
                    failures.push(format!("{} / {}: {time:.1} s, {off:.1} s off", m.name, layout.label()));
                }
            }
        }
        assert!(failures.is_empty(), "AI leaves the road too often: {failures:#?}");
    }

    /// Tunes are trade-offs: the road tune wins on asphalt, the dirt tune on the dirt.
    #[test]
    fn tunes_trade_off() {
        use crate::cars::build_tuned;
        let lap_tuned = |mi: usize, tune: usize| {
            let m = &maps()[mi];
            let track = Track::new(&m.shape, m.width);
            let params = build_tuned(&specs()[1], &[1; PART_COUNT], tune, Handling::default());
            lap_time(&track, m.road, m.off_road, &params, 0.95, 0.0).0
        };
        let night: Vec<f32> = (0..3).map(|t| lap_tuned(0, t)).collect();
        let canyon: Vec<f32> = (0..3).map(|t| lap_tuned(2, t)).collect();
        println!("tunes (polyvalent, asphalte, terre): night {night:.2?}, canyon {canyon:.2?}");
        assert!(night[1] < night[2], "the road tune beats the dirt tune on asphalt");
        assert!(canyon[2] < canyon[1], "the dirt tune beats the road tune on the dirt");
    }

    /// Balance that the tables must keep: every car has a circuit, and upgrades pay off.
    #[test]
    fn each_car_has_a_home_and_upgrades_pay() {
        let stock: Vec<Vec<f32>> = (0..3).map(|mi| (0..3).map(|ci| lap_with(mi, ci, 0.95, 0.0, [0; PART_COUNT]).0).collect()).collect();
        let maxed: Vec<Vec<f32>> = (0..3).map(|mi| (0..3).map(|ci| lap_with(mi, ci, 0.95, 0.0, [3; PART_COUNT]).0).collect()).collect();
        println!("stock laps {stock:.1?}, maxed {maxed:.1?}");
        let best = |mi: usize| stock[mi].iter().cloned().fold(f32::MAX, f32::min);
        // Bison: the fast night circuit; Lynx: the narrow mountain road; Ridge: the dirt
        assert!(stock[0][1] <= best(0) + 0.15, "Bison should be (about) fastest at night");
        assert!(stock[1][0] <= best(1), "Lynx should be fastest in the mountains");
        assert!(stock[2][2] <= best(2), "Ridge should be fastest on the dirt");
        for mi in 0..3 {
            for ci in 0..3 {
                assert!(maxed[mi][ci] < stock[mi][ci] * 0.92, "map {mi} car {ci}: level 3 should save over 8 %");
            }
        }
    }

    /// Balance numbers (not a check): lap times by car, map, upgrades and AI level.
    /// `cargo test --release balance_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn balance_report() {
        let levels = |l: usize| [l; PART_COUNT];
        for (mi, m) in maps().iter().enumerate() {
            println!("{}", m.name);
            for ci in 0..specs().len() {
                let stock = lap_with(mi, ci, 0.95, 0.0, levels(0)).0;
                let parts: Vec<String> = (0..PART_COUNT)
                    .map(|p| {
                        let mut l = levels(0);
                        l[p] = 3;
                        format!("{:+.1}", lap_with(mi, ci, 0.95, 0.0, l).0 - stock)
                    })
                    .collect();
                let maxed = lap_with(mi, ci, 0.95, 0.0, levels(3)).0;
                let ai: Vec<String> = [(0.86, 0), (0.93, 1), (0.985, 2)].iter().map(|&(s, l)| format!("{:.1}", lap_with(mi, ci, s, 0.0, levels(l)).0)).collect();
                println!("  {:10} stock {stock:.1}  parts L3 {}  all L3 {maxed:.1}  AI F/N/D {}", specs()[ci].name, parts.join(" "), ai.join(" / "));
            }
        }
    }
}
