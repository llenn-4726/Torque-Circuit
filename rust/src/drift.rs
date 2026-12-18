//! Drift scoring: points for the angle and the speed while the car slides,
//! a chain that builds a multiplier through long and linked slides, banked
//! when the car straightens up, lost in a crash, off the road or in a spin.

use crate::track::smoothstep;

/// Slip angle (degrees) from which a slide counts, and past which the car is spinning.
const MIN_ANGLE: f32 = 12.0;
const SPIN_ANGLE: f32 = 105.0;
/// Speed from which a slide counts (m/s, about 30 km/h).
const MIN_SPEED: f32 = 8.0;
/// A chain goes on this long without sliding (s): time to swing to the other side.
const GRACE: f32 = 1.3;
/// The multiplier grows by MULT_STEP every MULT_HOLD seconds of sliding and
/// for each switch of side, up to MULT_MAX.
const MULT_STEP: f32 = 0.5;
const MULT_HOLD: f32 = 2.0;
pub const MULT_MAX: f32 = 5.0;
/// Sliding this close to a wall or the edge of the road (m) scores half as much again.
pub const CLOSE: f32 = 1.6;
/// A hit this hard (0..1) ends the chain.
const CRASH: f32 = 0.25;
/// Medals: points per metre of the stage for bronze, silver and gold.
const MEDAL_RATES: [f32; 3] = [1.5, 3.5, 6.0];
pub const MEDALS: [&str; 3] = ["Bronze", "Argent", "Or"];

/// What happened to the chain this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriftEvent {
    /// a chain was banked: its points, multiplier included
    Banked(u32),
    /// a chain was lost: the points that went with it
    Lost(u32),
    /// the car swung to the other side without breaking the chain
    Link,
}

/// The score of a drift run.
#[derive(Clone, Debug)]
pub struct DriftScore {
    /// points banked
    pub total: u32,
    /// the chain in progress: points before the multiplier, the multiplier, its length (s)
    pub chain: f32,
    pub mult: f32,
    pub chain_time: f32,
    /// now: slip angle (degrees), sliding or not, close to the edge, points per second
    pub angle: f32,
    pub sliding: bool,
    pub close: bool,
    pub rate: f32,
    /// for the results: best chain, largest angle, time spent sliding, chains banked
    pub best_chain: u32,
    pub max_angle: f32,
    pub drift_time: f32,
    pub chains: u32,
    /// time since the slide stopped, since the multiplier last grew
    idle: f32,
    hold: f32,
    /// side of the slide (+1 or -1), 0 with no chain
    side: f32,
}

impl Default for DriftScore {
    fn default() -> Self {
        DriftScore { total: 0, chain: 0.0, mult: 1.0, chain_time: 0.0, angle: 0.0, sliding: false, close: false, rate: 0.0, best_chain: 0, max_angle: 0.0, drift_time: 0.0, chains: 0, idle: 0.0, hold: 0.0, side: 0.0 }
    }
}

/// What a chain of `points` is called ("" below the first step).
pub fn grade(points: u32) -> &'static str {
    match points {
        p if p >= 12_000 => "LÉGENDAIRE",
        p if p >= 6_000 => "INCROYABLE",
        p if p >= 3_000 => "ÉNORME",
        p if p >= 1_200 => "SUPER DRIFT",
        p if p >= 400 => "BEAU DRIFT",
        _ => "",
    }
}

/// Scores for bronze, silver and gold on a stage of `metres`, rounded to 500.
pub fn medals(metres: f32) -> [u32; 3] {
    MEDAL_RATES.map(|r| ((r * metres / 500.0).round() as u32).max(1) * 500)
}

/// The medal a score earns: 0 none, 1 bronze, 2 silver, 3 gold.
pub fn medal(score: u32, metres: f32) -> usize {
    medals(metres).iter().filter(|&&m| score >= m).count()
}

impl DriftScore {
    /// The chain in progress, multiplier included.
    pub fn pending(&self) -> u32 {
        (self.chain * self.mult).round() as u32
    }

    /// One frame of the car: `slip` its slip angle (rad, signed), `speed`
    /// (m/s), `on_road`, `edge` the room left to the wall or the edge of the
    /// road (m), `hit` the hardest hit this frame (0..1).
    pub fn update(&mut self, dt: f32, slip: f32, speed: f32, on_road: bool, edge: f32, hit: f32) -> Option<DriftEvent> {
        let angle = slip.abs().to_degrees();
        self.angle = if speed > 3.0 { angle } else { 0.0 };
        let spin = angle >= SPIN_ANGLE && speed > 3.0;
        if self.chain > 0.0 && (hit > CRASH || !on_road || spin) {
            let lost = self.pending();
            self.drop_chain();
            return Some(DriftEvent::Lost(lost));
        }
        self.sliding = on_road && speed > MIN_SPEED && angle > MIN_ANGLE && !spin;
        if !self.sliding {
            self.rate = 0.0;
            self.close = false;
            if self.chain > 0.0 {
                self.idle += dt;
                if self.idle > GRACE {
                    return Some(DriftEvent::Banked(self.bank()));
                }
            }
            return None;
        }
        let mut event = None;
        let side = slip.signum();
        if self.side != 0.0 && side != self.side && self.chain > 0.0 {
            self.mult = (self.mult + MULT_STEP).min(MULT_MAX);
            event = Some(DriftEvent::Link);
        }
        self.side = side;
        self.idle = 0.0;
        self.hold += dt;
        if self.hold >= MULT_HOLD {
            self.hold -= MULT_HOLD;
            self.mult = (self.mult + MULT_STEP).min(MULT_MAX);
        }
        // the angle counts fully from 35°, the speed a little more than linearly
        self.close = edge < CLOSE;
        let kmh = speed * 3.6;
        self.rate = smoothstep(MIN_ANGLE, 35.0, angle) * kmh * (0.5 + speed / 40.0) * if self.close { 1.5 } else { 1.0 };
        self.chain += self.rate * dt;
        self.chain_time += dt;
        self.drift_time += dt;
        self.max_angle = self.max_angle.max(angle);
        event
    }

    /// Share of the pause left before the chain is banked: 1 while sliding.
    pub fn grace_left(&self) -> f32 {
        if self.chain > 0.0 && !self.sliding { (1.0 - self.idle / GRACE).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// Adds the chain in progress to the total; returns its points.
    pub fn bank(&mut self) -> u32 {
        let points = self.pending();
        self.total += points;
        self.best_chain = self.best_chain.max(points);
        if points > 0 {
            self.chains += 1;
        }
        self.drop_chain();
        points
    }

    /// Forgets the chain in progress (a crash, the car put back on the road).
    pub fn drop_chain(&mut self) {
        self.chain = 0.0;
        self.mult = 1.0;
        self.chain_time = 0.0;
        self.idle = 0.0;
        self.hold = 0.0;
        self.side = 0.0;
        self.rate = 0.0;
        self.close = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slides at `deg` (sign = side) and `speed` for `secs`, 60 frames a second.
    fn slide(d: &mut DriftScore, deg: f32, speed: f32, secs: f32) -> Vec<DriftEvent> {
        let mut out = Vec::new();
        for _ in 0..(secs * 60.0) as usize {
            out.extend(d.update(1.0 / 60.0, deg.to_radians(), speed, true, 5.0, 0.0));
        }
        out
    }

    #[test]
    fn linked_slides_build_the_multiplier_and_bank() {
        let mut d = DriftScore::default();
        assert!(slide(&mut d, 40.0, 25.0, 3.0).is_empty());
        assert!(d.chain > 0.0 && d.mult > 1.0);
        // a swing to the other side through a short straight moment
        slide(&mut d, 0.0, 25.0, 0.4);
        let ev = slide(&mut d, -40.0, 25.0, 3.0);
        assert_eq!(ev, vec![DriftEvent::Link]);
        assert!(d.mult >= 2.0, "{}", d.mult);
        let pending = d.pending();
        // straight again: banked after the grace time
        let ev = slide(&mut d, 0.0, 25.0, 2.0);
        assert_eq!(ev, vec![DriftEvent::Banked(pending)]);
        assert_eq!(d.total, pending);
        assert_eq!(d.mult, 1.0);
        assert!(pending > 1000, "{pending}");
        assert!(!grade(pending).is_empty());
    }

    #[test]
    fn a_crash_or_a_spin_loses_the_chain() {
        let mut d = DriftScore::default();
        slide(&mut d, 35.0, 20.0, 2.0);
        let pending = d.pending();
        assert_eq!(d.update(1.0 / 60.0, 0.6, 20.0, true, 5.0, 0.6), Some(DriftEvent::Lost(pending)));
        assert_eq!(d.total, 0);
        slide(&mut d, 35.0, 20.0, 2.0);
        assert!(matches!(d.update(1.0 / 60.0, 2.5, 20.0, true, 5.0, 0.0), Some(DriftEvent::Lost(_))));
        // slow or straight: nothing
        let mut d = DriftScore::default();
        slide(&mut d, 40.0, 5.0, 2.0);
        slide(&mut d, 5.0, 30.0, 2.0);
        assert_eq!((d.total, d.chain), (0, 0.0));
    }

    #[test]
    fn close_to_the_wall_scores_more_and_medals_rise_with_the_stage() {
        let (mut far, mut near) = (DriftScore::default(), DriftScore::default());
        for _ in 0..60 {
            far.update(1.0 / 60.0, 0.7, 22.0, true, 3.0, 0.0);
            near.update(1.0 / 60.0, 0.7, 22.0, true, 0.5, 0.0);
        }
        assert!((near.chain / far.chain - 1.5).abs() < 0.01);
        let m = medals(2000.0);
        assert!(m[0] < m[1] && m[1] < m[2]);
        assert_eq!(medal(m[1], 2000.0), 2);
        assert_eq!(medal(0, 2000.0), 0);
    }
}
