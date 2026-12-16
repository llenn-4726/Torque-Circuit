//! AI driver: looks ahead along the track, works out how fast it can take
//! each coming corner, brakes in time, and steers toward a point on its lane.
//! Port twin: ../csharp/Ai.cs (keep both in step).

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
const BRAKE_PLAN: f32 = 0.45;
/// Share of the grip used in the corner itself.
const CORNER_MARGIN: f32 = 0.85;

/// Grip the AI plans with on this road surface (same blend as the physics),
/// trusting loose surfaces a little less: the rear slides out there under power.
pub fn road_grip(params: &CarParams, road: Surface) -> f32 {
    let mu = (params.mu_front + params.mu_rear) * 0.5;
    mu * (road.grip + (1.0 - road.grip) * road.loose * params.offroad) * (1.0 - LOOSE_DOUBT * road.loose)
}

const LOOSE_DOUBT: f32 = 0.10;

#[derive(Clone, Copy, Debug)]
pub struct AiDriver {
    /// 0..1, share of the grip the driver dares to use
    pub skill: f32,
    /// preferred distance from the centre line (m, + = left)
    pub lane: f32,
    /// current lane, eases toward `lane` or an overtaking lane
    pub offset: f32,
}

impl AiDriver {
    pub fn new(skill: f32, lane: f32) -> AiDriver {
        AiDriver { skill, lane, offset: lane }
    }

    /// Highest speed allowed now, given the corners within 90 segments ahead.
    fn safe_speed(track: &Track, from: usize, grip: f32, skill: f32) -> f32 {
        let n = track.len();
        let seg = track.length / n as f32;
        let mut best = 80.0f32;
        // planned braking stays well below the grip: the brake law lags a little
        let decel = BRAKE_PLAN * grip * 9.81 * skill;
        for k in 1..90 {
            let i = (from + k) % n;
            // radius from the change of direction over 2 segments: short
            // hairpins hide inside any wider window
            let d1 = track.dir[(i + n - 1) % n];
            let d2 = track.dir[(i + 1) % n];
            let angle = d1.perp_dot(d2).atan2(d1.dot(d2)).abs().max(1e-3);
            let radius = 2.0 * seg / angle;
            let v_corner = (grip * 9.81 * radius * skill * CORNER_MARGIN).sqrt();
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

        // overtaking: if a car is just ahead in our lane, move to the other side
        let mut target_offset = self.lane;
        for (pos, _) in others {
            let rel = *pos - car.pos;
            let ahead = rel.dot(fwd);
            if ahead > 1.0 && ahead < 14.0 {
                let other = track.locate_near(*pos, tp.index);
                if (other.offset - self.offset).abs() < 2.6 {
                    let room = track.width * 0.5 - 2.0;
                    target_offset = if other.offset > 0.0 { -room * 0.6 } else { room * 0.6 };
                }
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
                let c = track.center[(tp.index + j) % n];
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
        let target_speed = Self::safe_speed(track, tp.index, grip, self.skill);
        let slip = car.slip_angle().abs();
        // traction control: cut the power as soon as the car starts to slide
        let traction = ((0.18 - slip) / 0.14).clamp(0.0, 1.0);
        let throttle = ((target_speed - speed) * 0.35).clamp(0.0, 1.0) * traction;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::{build_params, specs, Handling, PART_COUNT};
    use crate::maps::maps;
    use crate::physics::tests::DT;

    /// One lap from the grid; returns (lap time, time off the road, lap done).
    fn lap(map: usize, car_index: usize, skill: f32, lane: f32) -> (f32, f32, bool) {
        let m = &maps()[map];
        let spec = &specs()[car_index];
        let track = Track::new(&m.shape, m.width);
        let n = track.len();
        let params = build_params(spec, &[0; PART_COUNT], Handling::default());
        let grip = road_grip(&params, m.road);
        let mut car = Car::new(track.lateral(n - 6, lane), track.heading_at(n - 6), params);
        let mut ai = AiDriver::new(skill, lane);
        let mut tp = track.locate(car.pos);
        let (mut progress, mut last, mut time, mut off) = (0usize, tp.index, 0.0f32, 0.0f32);
        while progress < n && time < 240.0 {
            // the game runs the AI once per frame and the physics 4 times
            let input = ai.drive(&track, &car, &tp, grip, &[], DT * 4.0);
            let surface = if track.on_track(&tp) { m.road } else { m.off_road };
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
}
