//! Closed circuit generated from a polar curve, the lookup that tells where
//! a car is on it, and the scenery props placed around it.
//! Port twin: ../csharp/Track.cs (keep both in step).

use crate::maps::{MapSpec, Scenery, Shape};
use macroquad::math::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const SEGMENTS: usize = 360;
pub const CHECKPOINTS: usize = 8;

/// Road width factor of a narrow (-1) and a wide (+1) layout.
pub const WIDTH_FACTORS: [f32; 3] = [0.85, 1.0, 1.2];

/// A variant of a circuit: driven the other way, narrower or wider, with its
/// alternative section (a chicane where the map defines one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub reverse: bool,
    /// -1 narrow, 0 normal, +1 wide
    pub width: i32,
    pub alt: bool,
}

impl Layout {
    /// Short code for record keys: "" for the standard layout, else letters.
    pub fn code(&self) -> String {
        let mut c = String::new();
        if self.reverse {
            c.push('r');
        }
        match self.width {
            w if w < 0 => c.push('n'),
            w if w > 0 => c.push('w'),
            _ => {}
        }
        if self.alt {
            c.push('a');
        }
        c
    }

    pub fn from_code(code: &str) -> Layout {
        Layout {
            reverse: code.contains('r'),
            width: if code.contains('n') { -1 } else if code.contains('w') { 1 } else { 0 },
            alt: code.contains('a'),
        }
    }

    pub fn width_factor(&self) -> f32 {
        WIDTH_FACTORS[(self.width.clamp(-1, 1) + 1) as usize]
    }

    /// "Inversé · étroit · variante", or "Tracé normal".
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.reverse {
            parts.push("inversé");
        }
        match self.width {
            w if w < 0 => parts.push("étroit"),
            w if w > 0 => parts.push("large"),
            _ => {}
        }
        if self.alt {
            parts.push("variante");
        }
        if parts.is_empty() {
            return "Tracé normal".into();
        }
        let t = parts.join(" · ");
        let mut chars = t.chars();
        let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        first + chars.as_str()
    }

    pub fn sanitize(&mut self) {
        self.width = self.width.clamp(-1, 1);
    }
}

/// Key of a circuit and its layout, for records and leaderboards: "1", "1ra"...
pub fn track_key(map: usize, layout: Layout) -> String {
    format!("{map}{}", layout.code())
}

pub struct Track {
    pub center: Vec<Vec2>,
    /// unit normal pointing to the "left" edge (local +y of a car driving along)
    pub normal: Vec<Vec2>,
    pub dir: Vec<Vec2>,
    pub width: f32,
    pub length: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrackPos {
    pub index: usize,
    /// 0..1 along the segment
    pub t: f32,
    /// signed distance from the centre line (+ = left edge)
    pub offset: f32,
    pub dist: f32,
}

impl Track {
    /// The standard layout of a shape.
    pub fn new(shape: &Shape, width: f32) -> Track {
        Track::build(shape, width, None, false)
    }

    /// A map in one of its layouts.
    pub fn for_map(map: &MapSpec, layout: Layout) -> Track {
        Track::build(&map.shape, map.width * layout.width_factor(), if layout.alt { Some(map.alt) } else { None }, layout.reverse)
    }

    /// `alt`: (from, to, amplitude, half waves): a wavy section between the
    /// angles `from` and `to` (radians), faded in and out.
    fn build(shape: &Shape, width: f32, alt: Option<(f32, f32, f32, f32)>, reverse: bool) -> Track {
        let mut center: Vec<Vec2> = (0..SEGMENTS)
            .map(|i| {
                let t = i as f32 / SEGMENTS as f32 * TAU;
                let mut r = shape.base + shape.harmonics.iter().map(|(a, f, p)| a * (f * t + p).sin()).sum::<f32>();
                if let Some((t0, t1, amp, waves)) = alt {
                    if t > t0 && t < t1 {
                        let u = (t - t0) / (t1 - t0);
                        let fade = (PI * u).sin().powi(2);
                        r += amp * fade * (waves * PI * u).sin();
                    }
                }
                vec2(r * t.cos() * shape.stretch_x, r * t.sin())
            })
            .collect();
        let n = center.len();
        if reverse {
            // the other way round; index 0 (the start line) stays where it is
            center = (0..n).map(|i| center[(n - i) % n]).collect();
        }
        let mut dir = Vec::with_capacity(n);
        let mut normal = Vec::with_capacity(n);
        for i in 0..n {
            let d = (center[(i + 1) % n] - center[(i + n - 1) % n]).normalize();
            dir.push(d);
            // left of direction d=(sin h, cos h) is (cos h, -sin h) = (d.y, -d.x)
            normal.push(vec2(d.y, -d.x));
        }
        let length = (0..n).map(|i| center[i].distance(center[(i + 1) % n])).sum();
        Track { center, normal, dir, width, length }
    }

    pub fn len(&self) -> usize {
        self.center.len()
    }

    pub fn left_edge(&self, i: usize, extra: f32) -> Vec2 {
        let i = i % self.len();
        self.center[i] + self.normal[i] * (self.width * 0.5 + extra)
    }

    pub fn right_edge(&self, i: usize, extra: f32) -> Vec2 {
        let i = i % self.len();
        self.center[i] - self.normal[i] * (self.width * 0.5 + extra)
    }

    /// Point at `offset` metres left of the centre line at index i.
    pub fn lateral(&self, i: usize, offset: f32) -> Vec2 {
        let i = i % self.len();
        self.center[i] + self.normal[i] * offset
    }

    pub fn heading_at(&self, i: usize) -> f32 {
        let d = self.dir[i % self.len()];
        d.x.atan2(d.y)
    }

    pub fn checkpoint_index(&self, cp: usize) -> usize {
        cp * self.len() / CHECKPOINTS
    }

    /// Nearest point on the centre polyline.
    pub fn locate(&self, p: Vec2) -> TrackPos {
        let n = self.len();
        let mut best = TrackPos { dist: f32::MAX, ..Default::default() };
        for i in 0..n {
            let a = self.center[i];
            let ab = self.center[(i + 1) % n] - a;
            let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let q = a + ab * t;
            let d = p.distance(q);
            if d < best.dist {
                let nrm = vec2(ab.y, -ab.x).normalize();
                best = TrackPos { index: i, t, offset: (p - q).dot(nrm), dist: d };
            }
        }
        best
    }

    /// Same as `locate`, but only searches near a previous index (cheap, for every frame).
    pub fn locate_near(&self, p: Vec2, hint: usize) -> TrackPos {
        let n = self.len();
        let mut best = TrackPos { dist: f32::MAX, ..Default::default() };
        for k in 0..41 {
            let i = (hint + n + k - 20) % n;
            let a = self.center[i];
            let ab = self.center[(i + 1) % n] - a;
            let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let q = a + ab * t;
            let d = p.distance(q);
            if d < best.dist {
                let nrm = vec2(ab.y, -ab.x).normalize();
                best = TrackPos { index: i, t, offset: (p - q).dot(nrm), dist: d };
            }
        }
        // lost (teleport, respawn): fall back to the full search
        if best.dist > self.width * 2.0 {
            return self.locate(p);
        }
        best
    }

    pub fn on_track(&self, tp: &TrackPos) -> bool {
        tp.dist <= self.width * 0.5 + 0.6
    }

    /// Distance from p to the closest centre point (cheap, approximate).
    pub fn min_center_distance(&self, p: Vec2) -> f32 {
        self.center.iter().map(|c| c.distance(p)).fold(f32::MAX, f32::min)
    }

    /// Signed turn at index i: < 0 when the track turns toward its left edge.
    pub fn turn_at(&self, i: usize) -> f32 {
        let n = self.len();
        self.dir[(i + n - 1) % n].perp_dot(self.dir[(i + 1) % n])
    }

    /// The turn averaged over `2 * half + 1` segments around i: how much of a corner i is in.
    pub fn bend_at(&self, i: usize, half: usize) -> f32 {
        let n = self.len();
        (0..=2 * half).map(|k| self.turn_at((i + n + k - half) % n)).sum::<f32>() / (2 * half + 1) as f32
    }

    /// Radius (m) of the tightest corner, from the smoothed bend.
    pub fn tightest_radius(&self) -> f32 {
        let seg = self.length / self.len() as f32;
        (0..self.len()).map(|i| 2.0 * seg / self.bend_at(i, 3).abs().max(1e-4)).fold(f32::MAX, f32::min)
    }

    /// Offset of the racing line (m, + = left) at each index: toward the inside of the corners.
    pub fn racing_line(&self) -> Vec<f32> {
        let half = self.width * 0.5;
        (0..self.len()).map(|i| (-self.bend_at(i, 10) * 70.0).clamp(-(half - 2.4), half - 2.4)).collect()
    }

    /// The corners: (apex index, turn there), where the bend goes past `threshold`.
    pub fn corners(&self, threshold: f32) -> Vec<(usize, f32)> {
        let n = self.len();
        let bend: Vec<f32> = (0..n).map(|i| self.bend_at(i, 3)).collect();
        // start on a straight so that no corner is cut in two
        let start = (0..n).find(|&i| bend[i].abs() <= threshold).unwrap_or(0);
        let mut out = Vec::new();
        let mut best: Option<(usize, f32)> = None;
        for k in 0..n {
            let i = (start + k) % n;
            if bend[i].abs() > threshold {
                if best.is_none_or(|(_, b)| bend[i].abs() > b.abs()) {
                    best = Some((i, bend[i]));
                }
            } else if let Some(b) = best.take() {
                out.push(b);
            }
        }
        out.extend(best);
        out
    }
}

/// Tiny deterministic RNG so that both ports place scenery the same way.
pub struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> f32 {
        // xorshift32
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PropKind {
    Pine,
    Tree,
    Lamp,
    Cone,
    Rock,
    Cactus,
    Peak,
    Mesa,
    Grandstand,
    /// a tower of the city skyline (scale: height / 40 m)
    Building,
    /// a stack of old tyres on the outside of a corner
    TyreStack,
    /// an advertising board facing the track
    Billboard,
    /// a braking marker before a corner (scale: 3, 2 or 1 bars for 150, 100, 50 m)
    BrakeBoard,
    /// a wooden fence along the road (scale: its length)
    Fence,
    Bush,
    Chalet,
    Dune,
    /// a telegraph pole; the wires run `scale` metres along `yaw` to the next one
    Pole,
    WaterTower,
}

impl PropKind {
    /// Big pieces of the horizon: drawn at any distance.
    pub fn far(self) -> bool {
        matches!(self, PropKind::Peak | PropKind::Mesa | PropKind::Building | PropKind::Dune)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub kind: PropKind,
    pub pos: Vec2,
    pub scale: f32,
    pub yaw: f32,
    pub tint: f32,
    /// collision radius (0 = no collision)
    pub radius: f32,
}

/// Places the scenery of a map. `density` scales the number of small props (graphics quality).
pub fn generate_props(map: &MapSpec, track: &Track, density: f32) -> Vec<Prop> {
    let mut rng = Rng(0x00C0_FFEE);
    let mut props = Vec::new();
    let n = track.len();
    let clear = track.width * 0.5 + 12.0;
    let scatter = |props: &mut Vec<Prop>, rng: &mut Rng, count: usize, kinds: &[(PropKind, f32)], area: f32| {
        let target = (count as f32 * density) as usize;
        let mut placed = 0;
        let mut tries = 0;
        while placed < target && tries < target * 20 {
            tries += 1;
            let pos = vec2(rng.range(-area * 1.25, area * 1.25), rng.range(-area, area));
            if track.min_center_distance(pos) < clear {
                continue;
            }
            let pick = rng.next();
            let mut acc = 0.0;
            let mut kind = kinds[0].0;
            for (k, w) in kinds {
                acc += w;
                if pick <= acc {
                    kind = *k;
                    break;
                }
            }
            let scale = rng.range(0.8, 1.3);
            let radius = match kind {
                PropKind::Rock => 1.2 * scale,
                PropKind::Cactus => 0.5,
                _ => 0.45,
            };
            props.push(Prop { kind, pos, scale, yaw: rng.range(0.0, TAU), tint: rng.range(0.85, 1.15), radius });
            placed += 1;
        }
    };

    match map.scenery {
        Scenery::NightCity => {
            scatter(&mut props, &mut rng, 220, &[(PropKind::Tree, 0.5), (PropKind::Pine, 0.5)], 400.0);
            // lamps along the edges, alternating sides
            let mut i = 0;
            let mut side = 1.0;
            while i < n {
                let p = if side > 0.0 { track.left_edge(i, 3.0) } else { track.right_edge(i, 3.0) };
                let yaw = track.heading_at(i) + if side > 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
                props.push(Prop { kind: PropKind::Lamp, pos: p, scale: 1.0, yaw, tint: 1.0, radius: 0.35 });
                side = -side;
                i += 9;
            }
            // grandstand facing the start straight
            let p = track.right_edge(6, 9.0);
            props.push(Prop {
                kind: PropKind::Grandstand,
                pos: p,
                scale: 1.0,
                yaw: track.heading_at(6),
                tint: 1.0,
                radius: 0.0,
            });
        }
        Scenery::Mountain => {
            scatter(&mut props, &mut rng, 380, &[(PropKind::Pine, 0.8), (PropKind::Rock, 0.2)], 380.0);
            for k in 0..14 {
                let a = k as f32 / 14.0 * TAU + rng.range(-0.15, 0.15);
                let r = rng.range(650.0, 900.0);
                props.push(Prop {
                    kind: PropKind::Peak,
                    pos: vec2(a.cos() * r * 1.2, a.sin() * r),
                    scale: rng.range(0.8, 1.5),
                    yaw: rng.range(0.0, TAU),
                    tint: rng.range(0.9, 1.1),
                    radius: 0.0,
                });
            }
        }
        Scenery::Desert => {
            scatter(&mut props, &mut rng, 160, &[(PropKind::Cactus, 0.6), (PropKind::Rock, 0.4)], 420.0);
            for k in 0..10 {
                let a = k as f32 / 10.0 * TAU + rng.range(-0.2, 0.2);
                let r = rng.range(600.0, 850.0);
                props.push(Prop {
                    kind: PropKind::Mesa,
                    pos: vec2(a.cos() * r * 1.3, a.sin() * r),
                    scale: rng.range(0.8, 1.4),
                    yaw: rng.range(0.0, TAU),
                    tint: rng.range(0.9, 1.1),
                    radius: 0.0,
                });
            }
        }
    }

    decor(map, track, density, &mut props);

    // cones on the inside of the tight corners
    if !map.barriers {
        let mut i = 0;
        while i < n {
            let turn = track.turn_at(i);
            if turn.abs() > 0.07 {
                let p = if turn < 0.0 { track.left_edge(i, 2.0) } else { track.right_edge(i, 2.0) };
                props.push(Prop { kind: PropKind::Cone, pos: p, scale: 1.0, yaw: 0.0, tint: 1.0, radius: 0.0 });
                i += 5;
            } else {
                i += 1;
            }
        }
    }
    props
}

/// The extra scenery of each map, with its own random numbers (so the older
/// props keep their places): skyline, tyre stacks, boards, fences, bushes,
/// chalets, dunes, telegraph poles.
fn decor(map: &MapSpec, track: &Track, density: f32, props: &mut Vec<Prop>) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut rng = Rng(0xDEC0_2026);
    let n = track.len();
    let seg = track.length / n as f32;
    let half = track.width * 0.5;
    let count = |c: usize| (c as f32 * density) as usize;
    let prop = |kind: PropKind, pos: Vec2, scale: f32, yaw: f32, tint: f32, radius: f32| Prop { kind, pos, scale, yaw, tint, radius };
    // a point beside the road: d metres past the edge, on the outside of a turn (or the given side)
    let beside = |i: usize, left: bool, d: f32| if left { track.left_edge(i, d) } else { track.right_edge(i, d) };
    let corners = track.corners(0.08);
    // braking markers before the sharpest corners, on the outside
    let markers = |props: &mut Vec<Prop>, gap: f32| {
        for &(apex, turn) in corners.iter().filter(|c| c.1.abs() > 0.1) {
            for (bars, d) in [(3.0, 150.0), (2.0, 100.0), (1.0, 50.0)] {
                let i = (apex + n - ((d / seg).round() as usize) % n) % n;
                // turn < 0 bends toward the left edge: the outside is on the right
                let pos = beside(i, turn > 0.0, gap);
                props.push(prop(PropKind::BrakeBoard, pos, bars, track.heading_at(i), 1.0, 0.0));
            }
        }
    };
    match map.scenery {
        Scenery::NightCity => {
            // skyline around the circuit
            let towers = 46;
            for k in 0..towers {
                let a = k as f32 / towers as f32 * TAU + rng.range(-0.06, 0.06);
                let r = rng.range(340.0, 620.0);
                let pos = vec2(a.cos() * r * 1.3, a.sin() * r);
                let scale = rng.range(0.6, 3.0);
                let yaw = rng.range(0.0, FRAC_PI_2);
                let tint = rng.range(0.8, 1.2);
                if track.min_center_distance(pos) > 90.0 {
                    props.push(prop(PropKind::Building, pos, scale, yaw, tint, 0.0));
                }
            }
            // tyre stacks on the outside of the corners
            for &(apex, turn) in &corners {
                for di in [-5i32, 0, 5] {
                    let i = (apex as i32 + di).rem_euclid(n as i32) as usize;
                    props.push(prop(PropKind::TyreStack, beside(i, turn > 0.0, 7.0), 1.0, rng.range(0.0, TAU), rng.range(0.85, 1.15), 0.9));
                }
            }
            // advertising boards along the straights
            let mut side = true;
            let mut i = 10;
            let step = (30.0 / density.max(0.3)) as usize;
            while i < n {
                if track.bend_at(i, 3).abs() < 0.04 {
                    let yaw = track.heading_at(i) + if side { -FRAC_PI_2 } else { FRAC_PI_2 };
                    props.push(prop(PropKind::Billboard, beside(i, side, 12.0), 1.0, yaw, rng.range(0.0, 1.0), 0.0));
                    side = !side;
                }
                i += step;
            }
            markers(props, 4.0);
        }
        Scenery::Mountain => {
            // bushes near the road
            for _ in 0..count(170) {
                let i = (rng.next() * n as f32) as usize % n;
                let left = rng.next() < 0.5;
                let pos = beside(i, left, rng.range(5.0, 45.0));
                if track.min_center_distance(pos) > half + 4.0 {
                    props.push(prop(PropKind::Bush, pos, rng.range(0.7, 1.4), rng.range(0.0, TAU), rng.range(0.85, 1.15), 0.0));
                }
            }
            // wooden fences beside the gentle parts
            let mut i = 0;
            while i < n {
                if track.bend_at(i, 3).abs() < 0.045 {
                    let j = (i + 3) % n;
                    for left in [true, false] {
                        let (a, b) = (beside(i, left, 8.0), beside(j, left, 8.0));
                        let d = b - a;
                        if track.min_center_distance(a) > half + 6.0 {
                            props.push(prop(PropKind::Fence, a, d.length(), d.x.atan2(d.y), 1.0, 0.0));
                        }
                    }
                }
                i += 4;
            }
            // chalets on the slopes
            for _ in 0..7 {
                let i = (rng.next() * n as f32) as usize % n;
                let pos = beside(i, rng.next() < 0.5, rng.range(45.0, 95.0));
                if track.min_center_distance(pos) > half + 35.0 {
                    props.push(prop(PropKind::Chalet, pos, rng.range(0.9, 1.2), rng.range(0.0, TAU), rng.range(0.9, 1.1), 0.0));
                }
            }
            markers(props, RAIL_BEHIND);
        }
        Scenery::Desert => {
            // dunes in the distance
            for _ in 0..26 {
                let a = rng.range(0.0, TAU);
                let r = rng.range(260.0, 620.0);
                let pos = vec2(a.cos() * r * 1.3, a.sin() * r);
                if track.min_center_distance(pos) > 120.0 {
                    props.push(prop(PropKind::Dune, pos, rng.range(0.7, 1.6), rng.range(0.0, PI), rng.range(0.9, 1.1), 0.0));
                }
            }
            // a telegraph line beside the road
            let mut poles: Vec<Vec2> = Vec::new();
            let mut i = 0;
            while i < n {
                let p = track.right_edge(i, 16.0);
                if track.min_center_distance(p) > half + 12.0 {
                    poles.push(p);
                } else {
                    poles.push(vec2(f32::NAN, f32::NAN));
                }
                i += 10;
            }
            for k in 0..poles.len() {
                let (p, q) = (poles[k], poles[(k + 1) % poles.len()]);
                if p.x.is_nan() {
                    continue;
                }
                let d = q - p;
                let (span, yaw) = if q.x.is_nan() || d.length() > 70.0 { (0.0, 0.0) } else { (d.length(), d.x.atan2(d.y)) };
                props.push(prop(PropKind::Pole, p, span, yaw, rng.range(0.9, 1.1), 0.25));
            }
            // dry bushes
            for _ in 0..count(140) {
                let i = (rng.next() * n as f32) as usize % n;
                let pos = beside(i, rng.next() < 0.5, rng.range(6.0, 70.0));
                if track.min_center_distance(pos) > half + 5.0 {
                    props.push(prop(PropKind::Bush, pos, rng.range(0.5, 1.0), rng.range(0.0, TAU), rng.range(0.85, 1.15), 0.0));
                }
            }
            // a water tower near the start
            props.push(prop(PropKind::WaterTower, track.right_edge(24, 34.0), 1.0, track.heading_at(24), 1.0, 0.0));
        }
    }
}

/// Braking markers on the mountain road stand behind the guard rails.
const RAIL_BEHIND: f32 = 2.5;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::maps;

    #[test]
    fn every_map_has_wide_enough_corners() {
        for m in maps() {
            let t = Track::new(&m.shape, m.width);
            let n = t.len();
            let mut min_r = f32::MAX;
            for i in 0..n {
                let a = t.center[(i + n - 1) % n];
                let b = t.center[i];
                let c = t.center[(i + 1) % n];
                let area2 = (b - a).perp_dot(c - a).abs();
                if area2 > 1e-6 {
                    min_r = min_r.min(a.distance(b) * b.distance(c) * c.distance(a) / (2.0 * area2));
                }
            }
            println!("{:18} tightest corner {:5.1} m, lap {:4.0} m, width {} m", m.name, min_r, t.length, m.width);
            assert!(min_r > m.width * 0.75, "{}: a corner folds the road mesh", m.name);
        }
    }

    #[test]
    fn locate_finds_the_line() {
        let m = &maps()[0];
        let t = Track::new(&m.shape, m.width);
        let p = t.center[40] + t.normal[40] * 3.0;
        let tp = t.locate(p);
        assert!((tp.index as i32 - 40).abs() <= 1);
        assert!((tp.offset - 3.0).abs() < 0.3);
        let near = t.locate_near(p, 45);
        assert_eq!(near.index, tp.index);
    }
}
