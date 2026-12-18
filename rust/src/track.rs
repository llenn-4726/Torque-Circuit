//! The road: a closed circuit generated from a polar curve, or an open road
//! from A to B laid out piece by piece; the lookup that tells where a car is
//! on it, and the scenery props placed around it.

use crate::maps::{MapSpec, Piece, Route, Scenery, Shape};
use macroquad::math::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const CHECKPOINTS: usize = 8;
/// Metres of straight road before the start line and after the finish line of an open road.
pub const ROAD_END: f32 = 150.0;
/// Spacing of the points along an open road (m).
pub const ROAD_STEP: f32 = 3.0;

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
    /// height of the road at each centre point (m)
    pub height: Vec<f32>,
    /// the hills around (see `relief_field`)
    pub relief: f32,
    pub relief_scale: f32,
    /// an open road from A to B: no segment from the last point back to the first
    pub open: bool,
    /// start and finish lines (indices): 0 and 0 on a circuit
    pub start: usize,
    pub finish: usize,
}

/// 0 below `e0`, 1 above `e1`, smooth between.
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rolling hills: height (m) of the open ground at (x, z), up to about
/// `relief`, the hills about `scale` metres apart. 0 on a flat map.
pub fn relief_field(x: f32, z: f32, relief: f32, scale: f32) -> f32 {
    if relief == 0.0 {
        return 0.0;
    }
    let (u, v) = (x / scale, z / scale);
    relief * (0.5 * (u + 0.7).sin() * (v * 0.8 + 1.3).cos() + 0.3 * ((u * 0.6 + v) * 1.7 + 2.1).sin() + 0.2 * ((u - v * 0.7) * 2.9 + 0.4).sin())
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

    /// A map in one of its layouts (an open road has no alternative section).
    pub fn for_map(map: &MapSpec, layout: Layout) -> Track {
        let width = map.width * layout.width_factor();
        match &map.route {
            Some(route) => Track::road(route, width, layout.reverse),
            None => Track::build(&map.shape, width, if layout.alt { Some(map.alt) } else { None }, layout.reverse),
        }
    }

    /// An open road: its pieces one after the other, a point every
    /// ROAD_STEP metres, centred on the origin; `reverse` drives it from B to A.
    fn road(route: &Route, width: f32, reverse: bool) -> Track {
        let end = [Piece::Straight(ROAD_END)];
        let mut center = vec![Vec2::ZERO];
        // heading h: direction (sin h, cos h), left of it (cos h, -sin h)
        let mut h = 0.0f32;
        let left = |h: f32| vec2(h.cos(), -h.sin());
        for piece in end.iter().chain(route.pieces).chain(&end) {
            let p = center[center.len() - 1];
            match *piece {
                Piece::Straight(len) => {
                    let k = (len / ROAD_STEP).ceil().max(1.0) as usize;
                    let d = vec2(h.sin(), h.cos());
                    center.extend((1..=k).map(|j| p + d * (len * j as f32 / k as f32)));
                }
                Piece::Bend(degrees, r) => {
                    let a = degrees.to_radians();
                    let s = a.signum();
                    let k = (r * a.abs() / ROAD_STEP).ceil().max(1.0) as usize;
                    // around the centre of the bend, on the side it turns to
                    let c = p + left(h) * r * s;
                    center.extend((1..=k).map(|j| c - left(h + a * j as f32 / k as f32) * r * s));
                    h += a;
                }
            }
        }
        let (lo, hi) = center.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
        let mid = (lo + hi) * 0.5;
        for c in &mut center {
            *c -= mid;
        }
        if reverse {
            center.reverse();
        }
        let n = center.len();
        let dir: Vec<Vec2> = (0..n).map(|i| (center[(i + 1).min(n - 1)] - center[i.saturating_sub(1)]).normalize()).collect();
        let normal = dir.iter().map(|d| vec2(d.y, -d.x)).collect();
        let mut along = vec![0.0f32; n];
        for i in 1..n {
            along[i] = along[i - 1] + center[i].distance(center[i - 1]);
        }
        let length = along[n - 1];
        let start = along.iter().position(|&s| s >= ROAD_END).unwrap_or(0);
        let finish = along.iter().rposition(|&s| s <= length - ROAD_END).unwrap_or(n - 1);
        let mut track = Track { center, normal, dir, width, length, height: Vec::new(), relief: route.relief, relief_scale: route.relief_scale, open: true, start, finish };
        track.height = track.road_heights();
        track
    }

    /// `alt`: (from, to, amplitude, half waves): a wavy section between the
    /// angles `from` and `to` (radians), faded in and out.
    fn build(shape: &Shape, width: f32, alt: Option<(f32, f32, f32, f32)>, reverse: bool) -> Track {
        let segments = shape.segments;
        let mut center: Vec<Vec2> = (0..segments)
            .map(|i| {
                let t = i as f32 / segments as f32 * TAU;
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
        let length: f32 = (0..n).map(|i| center[i].distance(center[(i + 1) % n])).sum();
        let mut track = Track { center, normal, dir, width, length, height: Vec::new(), relief: shape.relief, relief_scale: shape.relief_scale, open: false, start: 0, finish: 0 };
        track.height = track.road_heights();
        track
    }

    /// The road follows the hills, smoothed over about 60 m so that it climbs
    /// and dips without steps.
    fn road_heights(&self) -> Vec<f32> {
        let n = self.len();
        let mut height: Vec<f32> = self.center.iter().map(|c| relief_field(c.x, c.y, self.relief, self.relief_scale)).collect();
        if self.relief != 0.0 {
            let r = ((30.0 / (self.length / n as f32)).round() as usize).max(1);
            for _ in 0..3 {
                let prev = height.clone();
                for (i, h) in height.iter_mut().enumerate() {
                    let mut sum = 0.0;
                    for k in 0..=2 * r {
                        sum += prev[self.step(i, k as isize - r as isize)];
                    }
                    *h = sum / (2 * r + 1) as f32;
                }
            }
        }
        height
    }

    /// Index `i` moved `k` points along the road: round a circuit, or up to
    /// the ends of an open road.
    pub fn step(&self, i: usize, k: isize) -> usize {
        let n = self.len() as isize;
        let j = i as isize + k;
        if self.open {
            j.clamp(0, n - 1) as usize
        } else {
            j.rem_euclid(n) as usize
        }
    }

    /// The point after i.
    pub fn next(&self, i: usize) -> usize {
        self.step(i, 1)
    }

    /// Segments of the centre line, from each point to the next: an open road
    /// has no closing one.
    pub fn segments(&self) -> usize {
        if self.open { self.len() - 1 } else { self.len() }
    }

    /// Metres from the start line to the finish line: a lap of a circuit.
    pub fn stage(&self) -> f32 {
        if self.open { (self.finish - self.start) as f32 * self.length / self.len() as f32 } else { self.length }
    }

    /// How many points `i` is past `from` along the road: round a circuit
    /// always, on an open road usize::MAX when i is behind.
    pub fn past(&self, from: usize, i: usize) -> usize {
        let n = self.len();
        if self.open {
            i.checked_sub(from).unwrap_or(usize::MAX)
        } else {
            (i % n + n - from % n) % n
        }
    }

    /// Height of the road at a located point.
    pub fn road_height(&self, tp: &TrackPos) -> f32 {
        let i = self.step(tp.index, 0);
        self.height[i] + (self.height[self.next(i)] - self.height[i]) * tp.t
    }

    /// Height of the ground at `p` (`tp`: p located on the track): the road's
    /// height on it, a shallow ditch beside it, the rolling hills further away.
    pub fn ground_height(&self, p: Vec2, tp: &TrackPos) -> f32 {
        let road = self.road_height(tp);
        let off = tp.dist - self.width * 0.5;
        if self.relief == 0.0 || off <= 0.0 {
            return road;
        }
        let low = road - 0.25 * smoothstep(0.0, 6.0, off);
        low + (relief_field(p.x, p.y, self.relief, self.relief_scale) - low) * smoothstep(2.0, 40.0, off)
    }

    /// Height of the ground under a car and how it tilts the car:
    /// (y, pitch, roll), pitch > 0 nose down, roll > 0 left side up.
    pub fn tilt(&self, p: Vec2, heading: f32, tp: &TrackPos) -> (f32, f32, f32) {
        let g = self.slope(p, tp);
        let f = vec2(heading.sin(), heading.cos());
        let l = vec2(heading.cos(), -heading.sin());
        (self.ground_height(p, tp), -g.dot(f).atan(), g.dot(l).atan())
    }

    /// Slope of the ground at `p` as (dh/dx, dh/dz): gravity pulls a car down it.
    pub fn slope(&self, p: Vec2, tp: &TrackPos) -> Vec2 {
        if self.relief == 0.0 {
            return Vec2::ZERO;
        }
        let (i, j) = (self.step(tp.index, 0), self.step(tp.index, 1));
        let road = self.dir[i] * ((self.height[j] - self.height[i]) / self.center[i].distance(self.center[j]).max(0.01));
        let w = smoothstep(2.0, 40.0, tp.dist - self.width * 0.5);
        if w <= 0.0 {
            return road;
        }
        let f = |x: f32, z: f32| relief_field(x, z, self.relief, self.relief_scale);
        let field = vec2(f(p.x + 0.5, p.y) - f(p.x - 0.5, p.y), f(p.x, p.y + 0.5) - f(p.x, p.y - 0.5));
        road + (field - road) * w
    }

    /// Climb of the road at index i (m per m, < 0 downhill).
    pub fn grade(&self, i: usize) -> f32 {
        let (i, j) = (self.step(i, 0), self.step(i, 1));
        (self.height[j] - self.height[i]) / self.center[i].distance(self.center[j]).max(0.01)
    }

    pub fn len(&self) -> usize {
        self.center.len()
    }

    pub fn left_edge(&self, i: usize, extra: f32) -> Vec2 {
        let i = self.step(i, 0);
        self.center[i] + self.normal[i] * (self.width * 0.5 + extra)
    }

    pub fn right_edge(&self, i: usize, extra: f32) -> Vec2 {
        let i = self.step(i, 0);
        self.center[i] - self.normal[i] * (self.width * 0.5 + extra)
    }

    /// Point at `offset` metres left of the centre line at index i.
    pub fn lateral(&self, i: usize, offset: f32) -> Vec2 {
        let i = self.step(i, 0);
        self.center[i] + self.normal[i] * offset
    }

    pub fn heading_at(&self, i: usize) -> f32 {
        let d = self.dir[self.step(i, 0)];
        d.x.atan2(d.y)
    }

    /// Index of checkpoint `cp`: 0 is the start line; on an open road
    /// CHECKPOINTS is the finish line.
    pub fn checkpoint_index(&self, cp: usize) -> usize {
        if self.open {
            self.start + cp.min(CHECKPOINTS) * (self.finish - self.start) / CHECKPOINTS
        } else {
            cp * self.len() / CHECKPOINTS
        }
    }

    /// Nearest point on the centre polyline.
    pub fn locate(&self, p: Vec2) -> TrackPos {
        let mut best = TrackPos { dist: f32::MAX, ..Default::default() };
        for i in 0..self.segments() {
            let a = self.center[i];
            let ab = self.center[self.next(i)] - a;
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
        let last = self.segments() - 1;
        let mut best = TrackPos { dist: f32::MAX, ..Default::default() };
        for k in -20..=20 {
            let i = self.step(hint, k).min(last);
            let a = self.center[i];
            let ab = self.center[self.next(i)] - a;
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
        self.dir[self.step(i, -1)].perp_dot(self.dir[self.step(i, 1)])
    }

    /// The turn averaged over `2 * half + 1` segments around i: how much of a corner i is in.
    pub fn bend_at(&self, i: usize, half: usize) -> f32 {
        (0..=2 * half).map(|k| self.turn_at(self.step(i, k as isize - half as isize))).sum::<f32>() / (2 * half + 1) as f32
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
        // start on a straight so that no corner is cut in two (an open road at its start)
        let start = if self.open { 0 } else { (0..n).find(|&i| bend[i].abs() <= threshold).unwrap_or(0) };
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

/// Tiny deterministic RNG so that scenery always lands in the same places.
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
    /// a stack of shipping containers along the road (scale: how many high)
    Container,
    /// a gantry crane on the quay, its boom over the water (local +x)
    Crane,
    /// a long dock warehouse along the road
    Warehouse,
}

impl PropKind {
    /// Big pieces of the horizon: drawn at any distance.
    pub fn far(self) -> bool {
        matches!(self, PropKind::Peak | PropKind::Mesa | PropKind::Building | PropKind::Dune | PropKind::Crane)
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
    /// height of its foot (m): the ground under it
    pub y: f32,
}

/// Places the scenery of a map. `density` scales the number of small props (graphics quality).
pub fn generate_props(map: &MapSpec, track: &Track, density: f32) -> Vec<Prop> {
    let mut rng = Rng(0x00C0_FFEE);
    let mut props = Vec::new();
    let n = track.len();
    let clear = track.width * 0.5 + 12.0;
    // a long stage: scenery over its whole area, but only near the road
    let long = Long::of(track);
    let scatter = |props: &mut Vec<Prop>, rng: &mut Rng, count: usize, kinds: &[(PropKind, f32)], area: f32| {
        let (count, area) = long.map_or((count, area), |l| ((count as f32 * l.k) as usize, l.extent));
        let target = (count as f32 * density) as usize;
        let mut placed = 0;
        let mut tries = 0;
        while placed < target && tries < target * 20 {
            tries += 1;
            let pos = vec2(rng.range(-area * 1.25, area * 1.25), rng.range(-area, area));
            let d = track.min_center_distance(pos);
            if d < clear || long.is_some_and(|_| d > 190.0) {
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
            props.push(Prop { kind, pos, scale, yaw: rng.range(0.0, TAU), tint: rng.range(0.85, 1.15), radius, y: 0.0 });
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
                props.push(Prop { kind: PropKind::Lamp, pos: p, scale: 1.0, yaw, tint: 1.0, radius: 0.35, y: 0.0 });
                side = -side;
                i += 9;
            }
            // grandstand facing the start straight
            let g = track.step(track.start, 6);
            let p = track.right_edge(g, 9.0);
            props.push(Prop {
                kind: PropKind::Grandstand,
                pos: p,
                scale: 1.0,
                yaw: track.heading_at(g),
                tint: 1.0,
                radius: 0.0,
                y: 0.0,
            });
        }
        Scenery::Mountain => {
            scatter(&mut props, &mut rng, 380, &[(PropKind::Pine, 0.8), (PropKind::Rock, 0.2)], 380.0);
            if track.open {
                far_along(&mut props, &mut rng, track, 26, PropKind::Peak, (420.0, 760.0), (0.7, 1.3), 210.0);
            }
            for k in 0..if track.open { 0 } else { 14 } {
                let a = k as f32 / 14.0 * TAU + rng.range(-0.15, 0.15);
                let r = rng.range(650.0, 900.0) * long.map_or(1.0, |l| l.ring);
                props.push(Prop {
                    kind: PropKind::Peak,
                    pos: vec2(a.cos() * r * 1.2, a.sin() * r),
                    scale: rng.range(0.8, 1.5),
                    yaw: rng.range(0.0, TAU),
                    tint: rng.range(0.9, 1.1),
                    radius: 0.0,
                    y: 0.0,
                });
            }
        }
        Scenery::Desert => {
            scatter(&mut props, &mut rng, 160, &[(PropKind::Cactus, 0.6), (PropKind::Rock, 0.4)], 420.0);
            if track.open {
                // the canyon walls: mesas close on both sides
                far_along(&mut props, &mut rng, track, 34, PropKind::Mesa, (190.0, 420.0), (0.8, 1.4), 110.0);
            }
            for k in 0..if track.open { 0 } else { 10 } {
                let a = k as f32 / 10.0 * TAU + rng.range(-0.2, 0.2);
                let r = rng.range(600.0, 850.0);
                props.push(Prop {
                    kind: PropKind::Mesa,
                    pos: vec2(a.cos() * r * 1.3, a.sin() * r),
                    scale: rng.range(0.8, 1.4),
                    yaw: rng.range(0.0, TAU),
                    tint: rng.range(0.9, 1.1),
                    radius: 0.0,
                    y: 0.0,
                });
            }
        }
        Scenery::Docks => {
            // lamps behind the walls, alternating sides
            let mut i = 0;
            let mut side = 1.0;
            while i < n {
                let p = if side > 0.0 { track.left_edge(i, 3.0) } else { track.right_edge(i, 3.0) };
                let yaw = track.heading_at(i) + if side > 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
                props.push(Prop { kind: PropKind::Lamp, pos: p, scale: 1.0, yaw, tint: 1.0, radius: 0.0, y: 0.0 });
                side = -side;
                i += 8;
            }
        }
    }

    decor(map, track, density, &mut props);

    // an open road ends in a wall of tyres across it, past the run-off
    if track.open {
        for i in [1, n - 2] {
            let w = track.width * 0.5 + 1.5;
            let mut d = -w;
            while d <= w {
                props.push(Prop { kind: PropKind::TyreStack, pos: track.lateral(i, d), scale: 1.0, yaw: rng.range(0.0, TAU), tint: 1.0, radius: 0.9, y: 0.0 });
                d += 1.25;
            }
        }
    }

    // cones on the inside of the tight corners
    if !map.barriers {
        let mut i = 0;
        while i < n {
            let turn = track.turn_at(i);
            if turn.abs() > 0.07 {
                let p = if turn < 0.0 { track.left_edge(i, 2.0) } else { track.right_edge(i, 2.0) };
                props.push(Prop { kind: PropKind::Cone, pos: p, scale: 1.0, yaw: 0.0, tint: 1.0, radius: 0.0, y: 0.0 });
                i += 5;
            } else {
                i += 1;
            }
        }
    }
    // on hills: each prop stands on the ground, trees and houses a little sunk in
    if track.relief != 0.0 {
        for p in &mut props {
            let tp = track.locate(p.pos);
            let sink = if matches!(p.kind, PropKind::Pine | PropKind::Tree | PropKind::Rock | PropKind::Chalet) { 0.4 } else { 0.0 };
            p.y = track.ground_height(p.pos, &tp) - sink;
        }
    }
    props
}

/// A long stage (over 2 km): its scenery is spread over the whole area.
#[derive(Clone, Copy)]
struct Long {
    /// length in km: more props
    k: f32,
    /// half size of the area (m, x is 1.25 times wider)
    extent: f32,
    /// mountains this much further out
    ring: f32,
}

impl Long {
    fn of(track: &Track) -> Option<Long> {
        if track.length < 2000.0 && !track.open {
            return None;
        }
        let ext = track.center.iter().fold(0.0f32, |m, c| m.max(c.x.abs() / 1.25).max(c.y.abs())) + 150.0;
        Some(Long { k: track.length / 1000.0, extent: ext, ring: (ext + 350.0) / 650.0 })
    }
}

/// Big pieces of the horizon beside an open road: `count` of them spread
/// along it, on both sides, `dist` metres from it, each one (`size` metres of
/// radius at scale 1) clear of the road.
#[allow(clippy::too_many_arguments)]
fn far_along(props: &mut Vec<Prop>, rng: &mut Rng, track: &Track, count: usize, kind: PropKind, dist: (f32, f32), scale: (f32, f32), size: f32) {
    let n = track.len();
    for k in 0..count {
        let i = ((k as f32 + rng.next()) * n as f32 / count as f32) as usize;
        let d = rng.range(dist.0, dist.1);
        let pos = if k % 2 == 0 { track.left_edge(i, d) } else { track.right_edge(i, d) };
        let s = rng.range(scale.0, scale.1);
        let (yaw, tint) = (rng.range(0.0, TAU), rng.range(0.9, 1.1));
        if track.min_center_distance(pos) > size * s + track.width + 30.0 {
            props.push(Prop { kind, pos, scale: s, yaw, tint, radius: 0.0, y: 0.0 });
        }
    }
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
    let long = Long::of(track);
    let count = |c: usize| (c as f32 * density * long.map_or(1.0, |l| l.k)) as usize;
    let prop = |kind: PropKind, pos: Vec2, scale: f32, yaw: f32, tint: f32, radius: f32| Prop { kind, pos, scale, yaw, tint, radius, y: 0.0 };
    // a point beside the road: d metres past the edge, on the outside of a turn (or the given side)
    let beside = |i: usize, left: bool, d: f32| if left { track.left_edge(i, d) } else { track.right_edge(i, d) };
    let corners = track.corners(0.08);
    // braking markers before the sharpest corners, on the outside
    let markers = |props: &mut Vec<Prop>, gap: f32| {
        for &(apex, turn) in corners.iter().filter(|c| c.1.abs() > 0.1) {
            for (bars, d) in [(3.0, 150.0), (2.0, 100.0), (1.0, 50.0)] {
                let i = track.step(apex, -((d / seg).round() as isize));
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
                for di in [-5, 0, 5] {
                    let i = track.step(apex, di);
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
            // wooden fences beside the gentle parts (flat roads only: they do not follow slopes)
            let mut i = if track.relief != 0.0 { n } else { 0 };
            while i < n {
                if track.bend_at(i, 3).abs() < 0.045 {
                    let j = track.step(i, 3);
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
            for _ in 0..long.map_or(7, |l| (7.0 * l.k) as usize) {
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
            if track.open {
                far_along(props, &mut rng, track, 30, PropKind::Dune, (120.0, 300.0), (0.8, 1.6), 45.0);
            }
            for _ in 0..if track.open { 0 } else { 26 } {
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
            let w = track.step(track.start, 24);
            props.push(prop(PropKind::WaterTower, track.right_edge(w, 34.0), 1.0, track.heading_at(w), 1.0, 0.0));
        }
        Scenery::Docks => {
            // stacks of containers along the straight parts, behind the walls
            let mut i = 4;
            while i < n {
                if track.bend_at(i, 4).abs() < 0.03 {
                    let left = rng.next() < 0.5;
                    let pos = beside(i, left, rng.range(7.0, 16.0));
                    let high = 1.0 + (rng.next() * 3.0).floor();
                    let yaw = track.heading_at(i) + rng.range(-0.04, 0.04);
                    if track.min_center_distance(pos) > half + 6.0 {
                        props.push(prop(PropKind::Container, pos, high, yaw, rng.next(), 0.0));
                    }
                }
                i += 5 + (rng.next() * 4.0) as usize;
            }
            // warehouses further back
            for _ in 0..count(24) {
                let i = (rng.next() * n as f32) as usize % n;
                let left = rng.next() < 0.5;
                let pos = beside(i, left, rng.range(34.0, 70.0));
                let (scale, tint) = (rng.range(0.8, 1.3), rng.range(0.85, 1.15));
                if track.min_center_distance(pos) > half + 30.0 {
                    props.push(prop(PropKind::Warehouse, pos, scale, track.heading_at(i), tint, 0.0));
                }
            }
            // gantry cranes on the quay beside the long straights, booms away from the road
            let mut i = 10;
            while i < n {
                if track.bend_at(i, 10).abs() < 0.008 {
                    let pos = beside(i, true, 26.0);
                    if track.min_center_distance(pos) > half + 20.0 {
                        props.push(prop(PropKind::Crane, pos, rng.range(0.9, 1.1), track.heading_at(i) - FRAC_PI_2, rng.next(), 0.0));
                        i += 26;
                        continue;
                    }
                }
                i += 4;
            }
            // the city in the distance
            far_along(props, &mut rng, track, 36, PropKind::Building, (260.0, 560.0), (0.6, 2.4), 30.0);
        }
    }
}

/// Braking markers on the mountain road stand behind the guard rails.
const RAIL_BEHIND: f32 = 2.5;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::{maps, roads};

    #[test]
    fn every_road_is_open_smooth_and_never_crosses_itself() {
        for m in roads() {
            for reverse in [false, true] {
                let t = Track::for_map(&m, Layout { reverse, ..Layout::default() });
                let n = t.len();
                assert!(t.open && t.start < t.finish && t.finish < n, "{}: start {} finish {} of {n}", m.name, t.start, t.finish);
                let stage = (t.finish - t.start) as f32 * t.length / n as f32;
                let seg = t.length / n as f32;
                let mut min_r = f32::MAX;
                for i in 1..n - 1 {
                    let (a, b, c) = (t.center[i - 1], t.center[i], t.center[i + 1]);
                    let area2 = (b - a).perp_dot(c - a).abs();
                    if area2 > 1e-6 {
                        min_r = min_r.min(a.distance(b) * b.distance(c) * c.distance(a) / (2.0 * area2));
                    }
                }
                // two parts of the road far apart along it stay well apart on the ground
                let mut closest = f32::MAX;
                for i in (0..n).step_by(2) {
                    for j in (i + 60..n).step_by(2) {
                        closest = closest.min(t.center[i].distance(t.center[j]));
                    }
                }
                let steepest = (0..n - 1).map(|i| t.grade(i).abs()).fold(0.0, f32::max);
                let reach = t.center.iter().fold(0.0f32, |r, c| r.max(c.x.abs()).max(c.y.abs()));
                println!("{:20} {} stage {stage:4.0} m, tightest {min_r:5.1} m, closest {closest:5.1} m, steepest {:.1} %, reach {reach:.0} m", m.name, if reverse { "B→A" } else { "A→B" }, steepest * 100.0);
                assert!(stage > 1500.0, "{}: {stage} m", m.name);
                assert!(min_r > m.width * 0.75, "{}: a corner folds the road mesh", m.name);
                assert!(seg > 2.0 && seg < 4.5, "{}: {seg} m per point", m.name);
                assert!(closest > m.width + 25.0, "{}: the road passes {closest} m from itself", m.name);
                assert!(steepest < 0.14, "{}: a {:.0} % slope", m.name, steepest * 100.0);
                assert!(reach < 1600.0, "{}: {reach} m from the middle", m.name);
                // the checkpoints run from the start line to the finish line
                assert_eq!(t.checkpoint_index(0), t.start);
                assert_eq!(t.checkpoint_index(CHECKPOINTS), t.finish);
            }
        }
    }

    #[test]
    fn an_open_road_does_not_wrap_around() {
        let m = &roads()[0];
        let t = Track::for_map(m, Layout::default());
        let n = t.len();
        // past the far end: on the last segment, not back at the start
        let beyond = t.center[n - 1] + t.dir[n - 1] * 30.0;
        let tp = t.locate(beyond);
        assert_eq!(tp.index, n - 2);
        assert_eq!(t.locate_near(beyond, n - 3).index, n - 2);
        // behind the start: on the first segment
        let behind = t.center[0] - t.dir[0] * 30.0;
        assert_eq!(t.locate_near(behind, 2).index, 0);
        assert_eq!(t.step(3, -10), 0);
        assert_eq!(t.step(n - 3, 10), n - 1);
        assert_eq!(t.past(10, 5), usize::MAX);
        assert_eq!(t.past(5, 10), 5);
        assert!(t.road_height(&tp).is_finite() && t.grade(n - 1).is_finite());
    }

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
            let steepest = (0..n).map(|i| t.grade(i).abs()).fold(0.0, f32::max);
            let (low, high) = t.height.iter().fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
            let seg = t.length / n as f32;
            println!("{:20} tightest corner {:5.1} m, lap {:4.0} m, width {} m, {seg:.2} m per point, climb {:.0} m, steepest {:.1} %", m.name, min_r, t.length, m.width, high - low, steepest * 100.0);
            assert!(min_r > m.width * 0.75, "{}: a corner folds the road mesh", m.name);
            assert!(seg > 2.0 && seg < 4.5, "{}: {seg} m per point", m.name);
            assert!(steepest < 0.14, "{}: a {:.0} % slope", m.name, steepest * 100.0);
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
