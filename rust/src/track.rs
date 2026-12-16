//! Closed circuit generated from a polar curve, the lookup that tells where
//! a car is on it, and the scenery props placed around it.
//! Port twin: ../csharp/Track.cs (keep both in step).

use crate::maps::{MapSpec, Scenery, Shape};
use macroquad::math::{vec2, Vec2};
use std::f32::consts::TAU;

pub const SEGMENTS: usize = 360;
pub const CHECKPOINTS: usize = 8;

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
    pub fn new(shape: &Shape, width: f32) -> Track {
        let center: Vec<Vec2> = (0..SEGMENTS)
            .map(|i| {
                let t = i as f32 / SEGMENTS as f32 * TAU;
                let r = shape.base + shape.harmonics.iter().map(|(a, f, p)| a * (f * t + p).sin()).sum::<f32>();
                vec2(r * t.cos() * shape.stretch_x, r * t.sin())
            })
            .collect();
        let n = center.len();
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
