//! The car models as meshes. A smooth body and cabin are lofted through the
//! model's sections; graphics are laid on them like stickers (windows,
//! lamps, grilles, the livery, the race number); 3D parts with rounded edges
//! (wings, mirrors, spot lamps) and detailed wheels complete them. A look is
//! built once (car, paint, livery) and kept on the graphics card.

use crate::cars::{body_rgb, custom_rgb, CarSpec, Livery, CALIPERS, EXHAUSTS, FINISHES, LIGHTS, PAINTS, RIM_COLORS, RIM_SIZES, TINTS};
use crate::gpu::{CarVertex, Paints, CARBON, LAMP_HEAD, LAMP_TAIL, PAINT_BODY, PAINT_FADE, PAINT_RIM, PAINT_SECOND};
use crate::models::{Arch, CarModel, Station};
use macroquad::prelude::{vec2, vec3, Color, Mat4, Vec2, Vec3};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

// ------------------------------------------------------------------ materials

/// What a piece of a car is made of; the palette turns it into a material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// the body colour
    Paint,
    /// the livery's second colour
    Second,
    /// the roof: the body colour, or the second one in two tones
    Roof,
    /// matt black plastic (bumpers, grilles, arches)
    Dark,
    /// glossy black trim
    Black,
    Glass,
    Chrome,
    /// headlight lens (glows at night)
    Head,
    /// tail light lens (glows at night and when braking)
    Tail,
    /// indicator
    Amber,
    White,
    Rubber,
    /// bare metal (brake discs, exhaust tips)
    Metal,
    /// the underside
    Under,
    Rim,
    Caliper,
    /// race number roundel and its digits
    Plate,
    Digit,
    /// between the body colour (0) and the second one (255)
    Fade(u8),
    /// bare carbon fibre: the shader weaves it
    Carbon,
}

/// A surface finish: colour, gloss, metal, lamp group, clear coat (0..255 each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    pub color: [u8; 4],
    pub gloss: u8,
    pub metal: u8,
    pub lamp: u8,
    pub coat: u8,
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn finish(c: Color, gloss: f32, metal: f32, lamp: u8, coat: f32) -> Mat {
    Mat { color: [byte(c.r), byte(c.g), byte(c.b), 255], gloss: byte(gloss), metal: byte(metal), lamp, coat: byte(coat) }
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

fn from_u8((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgba(r, g, b, 255)
}

/// The paints of a car when it is drawn: body, second colour, rims, finish.
pub fn paints(model: &CarModel, paint_index: usize, livery: &Livery) -> Paints {
    let body = from_u8(body_rgb(paint_index, livery));
    let second = match custom_rgb(livery.second_rgb) {
        Some(c) => from_u8(c),
        None if livery.paint2 == 0 => {
            // a lighter or darker shade of the paint, so it always shows
            let lum = body.r * 0.3 + body.g * 0.55 + body.b * 0.15;
            if lum > 0.55 { rgb(0.08, 0.08, 0.1) } else { rgb(0.95, 0.95, 0.95) }
        }
        None => from_u8(PAINTS[(livery.paint2 - 1) % PAINTS.len()]),
    };
    let own = match model.rim {
        Role::Dark => rgb(0.12, 0.12, 0.13),
        Role::Paint => body,
        Role::Second => second,
        Role::White => rgb(0.92, 0.92, 0.92),
        _ => rgb(0.8, 0.81, 0.84),
    };
    let rim = match (custom_rgb(livery.rim_rgb), RIM_COLORS[livery.rim_color % RIM_COLORS.len()]) {
        (Some(c), _) => from_u8(c),
        (None, (_, Some(c))) => from_u8(c),
        _ if livery.rim_color == RIM_COLORS.len() - 1 => body,
        _ => own,
    };
    let (_, gloss, metal, coat, effect) = FINISHES[livery.finish % FINISHES.len()];
    Paints { body, second, rim, finish: [gloss, metal, coat, effect] }
}

/// The colours of a look.
pub struct Palette {
    pub body: Color,
    pub second: Color,
    /// the roof takes the second colour (two tones)
    pub roof_second: bool,
    pub head: Color,
    pub rim: Color,
    /// the rim is painted (no chrome shine)
    pub rim_painted: bool,
    pub caliper: Color,
    pub glass: Mat,
    pub tail: Color,
}

impl Palette {
    pub fn new(model: &CarModel, paint_index: usize, livery: &Livery) -> Palette {
        let p = paints(model, paint_index, livery);
        let head = from_u8(LIGHTS[livery.lights % LIGHTS.len()].1);
        let own_painted = !matches!(model.rim, Role::Chrome | Role::Metal | Role::Rim);
        let rim_painted = livery.rim_rgb != 0 || match livery.rim_color {
            0 => own_painted,
            1 => false,
            _ => true,
        };
        let caliper = match CALIPERS[livery.calipers % CALIPERS.len()].1 {
            Some(c) => from_u8(c),
            None => model.caliper.unwrap_or(rgb(0.75, 0.1, 0.08)),
        };
        let (_, tint) = TINTS[livery.tint % TINTS.len()];
        // the mirror tint shines like metal
        let glass = if livery.tint == 3 { finish(from_u8(tint), 0.97, 0.55, 0, 1.0) } else { finish(from_u8(tint), 0.96, 0.0, 0, 1.0) };
        let tail = match livery.tails {
            1 => rgb(0.16, 0.02, 0.025),
            2 => rgb(0.78, 0.72, 0.72),
            _ => rgb(0.55, 0.035, 0.035),
        };
        Palette { body: p.body, second: p.second, roof_second: livery.design == 3, head, rim: p.rim, rim_painted, caliper, glass, tail }
    }

    pub fn mat(&self, role: Role) -> Mat {
        let paint = |c: Color| finish(c, 0.82, 0.0, 0, 1.0);
        let group = |c: Color, lamp: u8| finish(c, 0.82, 0.0, lamp, 1.0);
        match role {
            Role::Paint => group(self.body, PAINT_BODY),
            Role::Second => group(self.second, PAINT_SECOND),
            Role::Roof if self.roof_second => group(self.second, PAINT_SECOND),
            Role::Roof => group(self.body, PAINT_BODY),
            Role::Fade(k) => Mat { color: [k, 0, 0, 255], gloss: 209, metal: 0, lamp: PAINT_FADE, coat: 255 },
            Role::Carbon => finish(rgb(0.06, 0.062, 0.068), 0.9, 0.2, CARBON, 1.0),
            Role::Dark => finish(rgb(0.06, 0.06, 0.065), 0.3, 0.0, 0, 0.12),
            Role::Black => finish(rgb(0.025, 0.025, 0.03), 0.8, 0.0, 0, 0.8),
            Role::Glass => self.glass,
            Role::Chrome => finish(rgb(0.92, 0.93, 0.95), 0.92, 0.8, 0, 0.0),
            Role::Head => {
                let h = self.head;
                finish(rgb(0.72 + 0.25 * h.r, 0.72 + 0.25 * h.g, 0.72 + 0.25 * h.b), 0.95, 0.35, LAMP_HEAD, 0.9)
            }
            Role::Tail => finish(self.tail, 0.92, 0.0, LAMP_TAIL, 0.9),
            Role::Amber => finish(rgb(0.95, 0.48, 0.06), 0.9, 0.0, 0, 0.8),
            Role::White => paint(rgb(0.94, 0.94, 0.94)),
            Role::Rubber => finish(rgb(0.04, 0.04, 0.045), 0.18, 0.0, 0, 0.0),
            Role::Metal => finish(rgb(0.42, 0.43, 0.45), 0.55, 0.75, 0, 0.0),
            Role::Under => finish(rgb(0.04, 0.04, 0.045), 0.05, 0.0, 0, 0.0),
            Role::Rim => {
                if self.rim_painted {
                    finish(self.rim, 0.75, 0.2, PAINT_RIM, 0.7)
                } else {
                    // polished alloy: half mirror, half light grey
                    finish(self.rim, 0.85, 0.55, PAINT_RIM, 0.3)
                }
            }
            Role::Caliper => finish(self.caliper, 0.6, 0.0, 0, 0.5),
            Role::Plate => paint(rgb(0.96, 0.96, 0.95)),
            Role::Digit => finish(rgb(0.05, 0.05, 0.06), 0.6, 0.0, 0, 0.6),
        }
    }
}

// ------------------------------------------------------------------ mesh

/// Triangles being built (car space).
#[derive(Default)]
pub struct MeshBuilder {
    pub v: Vec<CarVertex>,
    pub i: Vec<u32>,
}

impl MeshBuilder {
    pub fn vert(&mut self, p: Vec3, n: Vec3, m: Mat) -> u32 {
        self.v.push(CarVertex { pos: p.to_array(), normal: n.to_array(), color: m.color, mat: [m.gloss, m.metal, m.lamp, m.coat] });
        (self.v.len() - 1) as u32
    }

    pub fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.i.extend_from_slice(&[a, b, c]);
    }

    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.i.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// A flat convex polygon with one normal.
    pub fn flat(&mut self, pts: &[Vec3], n: Vec3, m: Mat) {
        if pts.len() < 3 {
            return;
        }
        let first = self.vert(pts[0], n, m);
        let mut prev = self.vert(pts[1], n, m);
        for p in &pts[2..] {
            let cur = self.vert(*p, n, m);
            self.tri(first, prev, cur);
            prev = cur;
        }
    }
}

fn tp(m: &Mat4, p: Vec3) -> Vec3 {
    m.transform_point3(p)
}

fn tn(m: &Mat4, n: Vec3) -> Vec3 {
    m.transform_vector3(n).normalize_or_zero()
}

/// A box with rounded (chamfered) edges, centred on `center` in the space of `m`.
pub fn rbox(mb: &mut MeshBuilder, m: &Mat4, center: Vec3, size: Vec3, bevel: f32, mat: Mat) {
    let h = (size * 0.5).abs();
    let b = bevel.clamp(0.0, h.min_element() * 0.9);
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let sign = [-1.0f32, 1.0];
    // vertex of the face (axis i, sign si) at corner (cj, ck) of its other two axes
    let mut idx = [[[[0u32; 2]; 2]; 2]; 3];
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        for si in 0..2 {
            for cj in 0..2 {
                for ck in 0..2 {
                    let mut p = [0.0f32; 3];
                    p[i] = sign[si] * h[i];
                    p[j] = sign[cj] * (h[j] - b);
                    p[k] = sign[ck] * (h[k] - b);
                    idx[i][si][cj][ck] = mb.vert(tp(m, center + Vec3::from(p)), tn(m, axes[i] * sign[si]), mat);
                }
            }
        }
    }
    for face in idx.iter() {
        for f in face.iter() {
            mb.quad(f[0][0], f[1][0], f[1][1], f[0][1]);
        }
    }
    for i in 0..3 {
        let j = (i + 1) % 3;
        for si in 0..2 {
            for sj in 0..2 {
                mb.quad(idx[i][si][sj][0], idx[i][si][sj][1], idx[j][sj][1][si], idx[j][sj][0][si]);
            }
        }
    }
    for s in 0..8usize {
        let c = [s & 1, (s >> 1) & 1, (s >> 2) & 1];
        let t: Vec<u32> = (0..3).map(|i| idx[i][c[i]][c[(i + 1) % 3]][c[(i + 2) % 3]]).collect();
        mb.tri(t[0], t[1], t[2]);
    }
}

/// A frustum from `a` (radius `ra`) to `b` (radius `rb`), smooth sides, flat caps.
#[allow(clippy::too_many_arguments)]
pub fn cyl(mb: &mut MeshBuilder, m: &Mat4, a: Vec3, b: Vec3, ra: f32, rb: f32, sides: usize, mat: Mat, caps: bool) {
    let axis = b - a;
    let len = axis.length();
    if len < 1e-5 {
        return;
    }
    let z = axis / len;
    let x = if z.y.abs() < 0.9 { Vec3::Y.cross(z).normalize() } else { Vec3::X.cross(z).normalize() };
    let y = z.cross(x);
    let slope = (ra - rb) / len;
    let ring = |r: f32, c: Vec3, k: usize| {
        let ang = k as f32 / sides as f32 * TAU;
        c + (x * ang.cos() + y * ang.sin()) * r
    };
    let mut prev: Option<(u32, u32)> = None;
    for k in 0..=sides {
        let ang = k as f32 / sides as f32 * TAU;
        let dir = x * ang.cos() + y * ang.sin();
        let n = tn(m, (dir + z * slope).normalize());
        let i0 = mb.vert(tp(m, a + dir * ra), n, mat);
        let i1 = mb.vert(tp(m, b + dir * rb), n, mat);
        if let Some((p0, p1)) = prev {
            mb.quad(p0, i0, i1, p1);
        }
        prev = Some((i0, i1));
    }
    if caps {
        if ra > 0.0 {
            let pts: Vec<Vec3> = (0..sides).rev().map(|k| tp(m, ring(ra, a, k))).collect();
            mb.flat(&pts, tn(m, -z), mat);
        }
        if rb > 0.0 {
            let pts: Vec<Vec3> = (0..sides).map(|k| tp(m, ring(rb, b, k))).collect();
            mb.flat(&pts, tn(m, z), mat);
        }
    }
}

/// A surface of revolution around the x axis through (x, r) profile points,
/// smooth along the profile unless it folds.
pub fn revolve(mb: &mut MeshBuilder, m: &Mat4, profile: &[(f32, f32)], sides: usize, mat: Mat, phase: f32) {
    let n = profile.len();
    if n < 2 {
        return;
    }
    // normals of the profile in its (x, r) plane, averaged at each point
    let seg: Vec<Vec2> = (0..n - 1)
        .map(|k| {
            let d = vec2(profile[k + 1].0 - profile[k].0, profile[k + 1].1 - profile[k].1);
            vec2(d.y, -d.x).normalize_or_zero()
        })
        .collect();
    let pn: Vec<Vec2> = (0..n)
        .map(|k| {
            let a = if k > 0 { seg[k - 1] } else { seg[0] };
            let b = if k < n - 1 { seg[k] } else { seg[n - 2] };
            if a.dot(b) > 0.5 { (a + b).normalize_or_zero() } else { b }
        })
        .collect();
    let mut rows: Vec<Vec<u32>> = Vec::with_capacity(sides + 1);
    for s in 0..=sides {
        let ang = phase + s as f32 / sides as f32 * TAU;
        let (sa, ca) = ang.sin_cos();
        let row = (0..n)
            .map(|k| {
                let (x, r) = profile[k];
                let nn = pn[k];
                mb.vert(tp(m, vec3(x, r * ca, r * sa)), tn(m, vec3(nn.x, nn.y * ca, nn.y * sa)), mat)
            })
            .collect();
        rows.push(row);
    }
    for s in 0..sides {
        for k in 0..n - 1 {
            mb.quad(rows[s][k], rows[s][k + 1], rows[s + 1][k + 1], rows[s + 1][k]);
        }
    }
}

// ------------------------------------------------------------------ shapes (2D, convex)

pub fn rect(cx: f32, cy: f32, hw: f32, hh: f32) -> Vec<Vec2> {
    vec![vec2(cx - hw, cy - hh), vec2(cx + hw, cy - hh), vec2(cx + hw, cy + hh), vec2(cx - hw, cy + hh)]
}

/// A rectangle with round corners of radius `r`.
pub fn rrect(cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> Vec<Vec2> {
    let r = r.min(hw).min(hh).max(0.0);
    let mut pts = Vec::new();
    let corners = [(hw - r, -(hh - r), -FRAC_PI_2_), (hw - r, hh - r, 0.0), (-(hw - r), hh - r, PI * 0.5), (-(hw - r), -(hh - r), PI)];
    for (x, y, a0) in corners {
        for k in 0..=4 {
            let a = a0 + k as f32 / 4.0 * PI * 0.5;
            pts.push(vec2(cx + x + a.cos() * r, cy + y + a.sin() * r));
        }
    }
    pts
}

const FRAC_PI_2_: f32 = PI * 0.5;

pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Vec2> {
    (0..28).map(|k| {
        let a = k as f32 / 28.0 * TAU;
        vec2(cx + a.cos() * rx, cy + a.sin() * ry)
    }).collect()
}

pub fn circle(cx: f32, cy: f32, r: f32) -> Vec<Vec2> {
    ellipse(cx, cy, r, r)
}

pub fn poly(pts: &[(f32, f32)]) -> Vec<Vec2> {
    pts.iter().map(|&(x, y)| vec2(x, y)).collect()
}

fn area(p: &[Vec2]) -> f32 {
    let mut a = 0.0;
    for k in 0..p.len() {
        let (u, v) = (p[k], p[(k + 1) % p.len()]);
        a += u.x * v.y - v.x * u.y;
    }
    a * 0.5
}

/// The part of `subject` inside the convex counter-clockwise polygon `clip`.
fn clip_convex(subject: &[Vec2], clip: &[Vec2]) -> Vec<Vec2> {
    let mut out = subject.to_vec();
    for k in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[k], clip[(k + 1) % clip.len()]);
        let edge = b - a;
        let inside = |p: Vec2| edge.x * (p.y - a.y) - edge.y * (p.x - a.x) >= -1e-7;
        let input = std::mem::take(&mut out);
        for i in 0..input.len() {
            let (p, q) = (input[i], input[(i + 1) % input.len()]);
            let (pi, qi) = (inside(p), inside(q));
            if pi {
                out.push(p);
            }
            if pi != qi {
                let dp = edge.x * (p.y - a.y) - edge.y * (p.x - a.x);
                let dq = edge.x * (q.y - a.y) - edge.y * (q.x - a.x);
                let t = dp / (dp - dq);
                out.push(p + (q - p) * t);
            }
        }
    }
    out
}

// ------------------------------------------------------------------ lofted surfaces

/// Monotone cubic interpolation (no overshoot) through (x, y) knots, x increasing.
struct Spline {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ms: Vec<f32>,
}

impl Spline {
    fn new(xs: Vec<f32>, ys: Vec<f32>) -> Spline {
        let n = xs.len();
        let d: Vec<f32> = (0..n.saturating_sub(1)).map(|k| (ys[k + 1] - ys[k]) / (xs[k + 1] - xs[k]).max(1e-6)).collect();
        let mut ms = vec![0.0; n];
        if n >= 2 {
            ms[0] = d[0];
            ms[n - 1] = d[n - 2];
            for k in 1..n - 1 {
                ms[k] = if d[k - 1] * d[k] <= 0.0 { 0.0 } else { 2.0 / (1.0 / d[k - 1] + 1.0 / d[k]) };
            }
        }
        Spline { xs, ys, ms }
    }

    fn at(&self, x: f32) -> f32 {
        let n = self.xs.len();
        if n == 1 || x <= self.xs[0] {
            return self.ys[0];
        }
        if x >= self.xs[n - 1] {
            return self.ys[n - 1];
        }
        let k = self.xs.iter().position(|&v| v > x).unwrap_or(n - 1).max(1) - 1;
        let h = self.xs[k + 1] - self.xs[k];
        let t = (x - self.xs[k]) / h;
        let (t2, t3) = (t * t, t * t * t);
        self.ys[k] * (2.0 * t3 - 3.0 * t2 + 1.0) + self.ms[k] * h * (t3 - 2.0 * t2 + t) + self.ys[k + 1] * (-2.0 * t3 + 3.0 * t2) + self.ms[k + 1] * h * (t3 - t2)
    }
}

/// The sections of a model, smooth between them.
pub struct Loft {
    splines: Vec<Spline>,
    pub front: f32,
    pub back: f32,
}

impl Loft {
    pub fn new(st: &[Station]) -> Loft {
        let xs: Vec<f32> = st.iter().map(|s| -s.z).collect();
        let splines = (0..6)
            .map(|c| Spline::new(xs.clone(), st.iter().map(|s| if c < 3 { s.y[c] } else { s.w[c - 3] }).collect()))
            .collect();
        Loft { splines, front: st[0].z, back: st[st.len() - 1].z }
    }

    /// The section at `z` (clamped to the ends).
    pub fn at(&self, z: f32) -> Station {
        let v = |c: usize| self.splines[c].at(-z);
        Station { z, y: [v(0), v(1), v(2)], w: [v(3), v(4), v(5)] }
    }
}

/// Points of the left half of a section (x >= 0), from the middle of the
/// underside round the sill, the shoulder and the top edge to the middle of the top.
pub const RING: usize = 14;
/// first point of the sides (the underside comes before)
const SIDE_START: usize = 2;
/// first point of the top
pub const TOP_START: usize = 10;

fn corner(out: &mut Vec<Vec2>, a: Vec2, p: Vec2, b: Vec2, r: f32, k: usize) {
    let (la, lb) = ((a - p).length(), (b - p).length());
    let d = r.min(la * 0.45).min(lb * 0.45);
    let (u, v) = if d < 1e-5 { (p, p) } else { (p + (a - p) / la * d, p + (b - p) / lb * d) };
    for i in 0..k {
        let t = i as f32 / (k - 1) as f32;
        out.push(u * (1.0 - t) * (1.0 - t) + p * 2.0 * t * (1.0 - t) + v * t * t);
    }
}

/// A section as RING points; `round`: radii of the sill, shoulder and top edge.
pub fn section_ring(s: &Station, round: [f32; 3], crown: f32) -> Vec<Vec2> {
    let tall = ((s.y[2] - s.y[0]) / 0.25).clamp(0.0, 1.0);
    let crown = crown * tall;
    let bottom = vec2(0.0, s.y[0]);
    let sill = vec2(s.w[0], s.y[0]);
    let shoulder = vec2(s.w[1], s.y[1]);
    let edge = vec2(s.w[2], s.y[2]);
    let mid = vec2(s.w[2] * 0.5, s.y[2] + crown * 0.8);
    let top = vec2(0.0, s.y[2] + crown);
    let mut out = Vec::with_capacity(RING);
    out.push(bottom);
    out.push(vec2(s.w[0] * 0.5, s.y[0]));
    corner(&mut out, bottom, sill, shoulder, round[0], 3);
    corner(&mut out, sill, shoulder, edge, round[1], 3);
    corner(&mut out, shoulder, edge, mid, round[2], 4);
    out.push(mid);
    out.push(top);
    debug_assert_eq!(out.len(), RING);
    out
}

/// How a lofted surface is coloured and cut.
pub struct LoftLook {
    pub side: Mat,
    pub top: Mat,
    pub under: Mat,
    /// no top between these z (front, back): the cabin seen from inside
    pub open: Option<(f32, f32)>,
    /// ends closed with a flat face
    pub caps: bool,
    /// openings cut through the sides (seen from the side), where the
    /// surface is further out than `cut_x`: the wheel arches
    pub holes: Vec<Hole>,
    pub cut_x: f32,
    /// size of the pieces where a hole's edge crosses the surface
    pub cell: f32,
}

/// A round opening in the side of a loft, in the (z, y) plane.
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub z: f32,
    pub y: f32,
    pub r: f32,
}

impl Hole {
    fn dist(&self, p: Vec3) -> f32 {
        vec2(p.z - self.z, p.y - self.y).length()
    }
}

enum Cut {
    None,
    All,
    Part,
}

/// How the holes meet a quad of the surface (corners in the (z, y) plane).
fn cut_state(c: &[Vec3; 4], holes: &[Hole]) -> Cut {
    let mut part = false;
    for h in holes {
        if c.iter().all(|p| h.dist(*p) < h.r) {
            return Cut::All;
        }
        let (lo, hi) = (c.iter().fold(vec2(f32::MAX, f32::MAX), |a, p| a.min(vec2(p.z, p.y))), c.iter().fold(vec2(f32::MIN, f32::MIN), |a, p| a.max(vec2(p.z, p.y))));
        let near = vec2(h.z, h.y).clamp(lo, hi);
        if near.distance(vec2(h.z, h.y)) < h.r {
            part = true;
        }
    }
    if part { Cut::Part } else { Cut::None }
}

/// A quad cut into pieces about a centimetre wide, keeping those outside the holes.
fn cut_quad(mb: &mut MeshBuilder, c: &[Vec3; 4], n: &[Vec3; 4], side: f32, mat: Mat, holes: &[Hole], cell: f32) {
    let along = c[1].distance(c[0]).max(c[2].distance(c[3]));
    let round = c[3].distance(c[0]).max(c[2].distance(c[1]));
    let (nv, nu) = (((along / cell).ceil() as usize).clamp(1, 48), ((round / cell).ceil() as usize).clamp(1, 48));
    let at = |s: f32, t: f32| {
        let p = c[0].lerp(c[1], s).lerp(c[3].lerp(c[2], s), t);
        let nn = n[0].lerp(n[1], s).lerp(n[3].lerp(n[2], s), t).normalize_or_zero();
        (p, nn)
    };
    let mut ids: Vec<Option<u32>> = vec![None; (nv + 1) * (nu + 1)];
    let mut id = |mb: &mut MeshBuilder, a: usize, b: usize| -> u32 {
        let slot = &mut ids[b * (nv + 1) + a];
        *slot.get_or_insert_with(|| {
            let (p, nn) = at(a as f32 / nv as f32, b as f32 / nu as f32);
            mb.vert(vec3(p.x * side, p.y, p.z), vec3(nn.x * side, nn.y, nn.z), mat)
        })
    };
    for b in 0..nu {
        for a in 0..nv {
            let (centre, _) = at((a as f32 + 0.5) / nv as f32, (b as f32 + 0.5) / nu as f32);
            if holes.iter().any(|h| h.dist(centre) < h.r) {
                continue;
            }
            let q = [id(mb, a, b), id(mb, a + 1, b), id(mb, a + 1, b + 1), id(mb, a, b + 1)];
            mb.quad(q[0], q[1], q[2], q[3]);
        }
    }
}

/// Builds a lofted surface; returns the z of its rows.
pub fn loft_mesh(mb: &mut MeshBuilder, loft: &Loft, round: [f32; 3], crown: f32, look: &LoftLook) -> Vec<f32> {
    // rows: every station, and more in between (every 7 cm)
    let mut zs = vec![loft.front];
    let mut z = loft.front;
    let step = 0.07;
    while z - step > loft.back + step * 0.3 {
        z -= step;
        zs.push(z);
    }
    zs.push(loft.back);
    let rings: Vec<Vec<Vec2>> = zs.iter().map(|&z| section_ring(&loft.at(z), round, crown)).collect();
    let rows = zs.len();
    let pt = |k: usize, j: i32| -> Vec3 {
        // j in -1..=RING: mirrored past the middle lines
        let (jj, mirror) = if j < 0 {
            ((-j) as usize, true)
        } else if j as usize >= RING {
            (2 * (RING - 1) - j as usize, true)
        } else {
            (j as usize, false)
        };
        let p = rings[k][jj];
        vec3(if mirror { -p.x } else { p.x }, p.y, zs[k])
    };
    // smooth normals from the neighbours along the car and round the section
    let mut normals = vec![[Vec3::ZERO; RING]; rows];
    for k in 0..rows {
        let (ka, kb) = (k.saturating_sub(1), (k + 1).min(rows - 1));
        let s = loft.at(zs[k]);
        let mid_y = (s.y[0] + s.y[2]) * 0.5;
        for j in 0..RING {
            let along = pt(ka, j as i32) - pt(kb, j as i32);
            let round_dir = pt(k, j as i32 + 1) - pt(k, j as i32 - 1);
            let mut n = round_dir.cross(along).normalize_or_zero();
            let p = pt(k, j as i32);
            let hint = vec3(p.x, p.y - mid_y, 0.0);
            if n == Vec3::ZERO {
                n = hint.normalize_or_zero();
            }
            if n.dot(hint) < 0.0 {
                n = -n;
            }
            normals[k][j] = n;
        }
    }
    for side in [1.0f32, -1.0] {
        let mut idx = vec![[0u32; RING]; rows];
        for k in 0..rows {
            for j in 0..RING {
                let p = pt(k, j as i32);
                let n = normals[k][j];
                let mat = if j < SIDE_START { look.under } else if j >= TOP_START { look.top } else { look.side };
                idx[k][j] = mb.vert(vec3(p.x * side, p.y, p.z), vec3(n.x * side, n.y, n.z), mat);
            }
        }
        for k in 0..rows - 1 {
            let mid_z = (zs[k] + zs[k + 1]) * 0.5;
            let open = look.open.is_some_and(|(f, b)| mid_z < f && mid_z > b);
            for j in 0..RING - 1 {
                if open && j >= TOP_START - 1 {
                    continue;
                }
                let c = [pt(k, j as i32), pt(k + 1, j as i32), pt(k + 1, j as i32 + 1), pt(k, j as i32 + 1)];
                let state = if j >= 1 && !look.holes.is_empty() && c.iter().all(|p| p.x > look.cut_x) { cut_state(&c, &look.holes) } else { Cut::None };
                match state {
                    Cut::None => mb.quad(idx[k][j], idx[k + 1][j], idx[k + 1][j + 1], idx[k][j + 1]),
                    Cut::All => {}
                    Cut::Part => {
                        let n = [normals[k][j], normals[k + 1][j], normals[k + 1][j + 1], normals[k][j + 1]];
                        let mat = if j < SIDE_START { look.under } else if j >= TOP_START { look.top } else { look.side };
                        cut_quad(mb, &c, &n, side, mat, &look.holes, look.cell);
                    }
                }
            }
        }
    }
    if look.caps {
        for (k, dir) in [(0usize, 1.0f32), (rows - 1, -1.0)] {
            let s = loft.at(zs[k]);
            if s.y[2] - s.y[0] < 0.02 {
                continue;
            }
            let mut ring: Vec<Vec3> = (0..RING).map(|j| pt(k, j as i32)).collect();
            ring.extend((1..RING - 1).rev().map(|j| {
                let p = pt(k, j as i32);
                vec3(-p.x, p.y, p.z)
            }));
            let center = ring.iter().copied().sum::<Vec3>() / ring.len() as f32 + vec3(0.0, 0.0, dir * 0.025);
            let n = vec3(0.0, 0.0, dir);
            let c = mb.vert(center, n, look.side);
            let ids: Vec<u32> = ring.iter().map(|p| mb.vert(*p, (n * 3.0 + vec3(p.x, 0.0, 0.0)).normalize(), look.side)).collect();
            for i in 0..ids.len() {
                mb.tri(c, ids[i], ids[(i + 1) % ids.len()]);
            }
        }
    }
    zs
}

// ------------------------------------------------------------------ projection onto the surface

/// Which way a sticker is laid on the car: from the left side (+x), the right
/// side, from above, from the front or from the back. Its 2D points are
/// (z, y) on the sides, (x, z) from above and (x, y) from the front or back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proj {
    Left,
    Right,
    Top,
    Front,
    Back,
}

impl Proj {
    fn axis(self) -> usize {
        match self {
            Proj::Left | Proj::Right => 0,
            Proj::Top => 1,
            Proj::Front | Proj::Back => 2,
        }
    }

    fn sign(self) -> f32 {
        match self {
            Proj::Right | Proj::Back => -1.0,
            _ => 1.0,
        }
    }

    /// Unit vector from the car toward the viewer of this side.
    fn out(self) -> Vec3 {
        match self {
            Proj::Left => Vec3::X,
            Proj::Right => Vec3::NEG_X,
            Proj::Top => Vec3::Y,
            Proj::Front => Vec3::Z,
            Proj::Back => Vec3::NEG_Z,
        }
    }
}

fn plane(axis: usize, p: Vec3) -> Vec2 {
    match axis {
        0 => vec2(p.z, p.y),
        1 => vec2(p.x, p.z),
        _ => vec2(p.x, p.y),
    }
}

fn depth(axis: usize, p: Vec3) -> f32 {
    match axis {
        0 => p.x,
        1 => p.y,
        _ => p.z,
    }
}

struct Grid2 {
    min: Vec2,
    cell: f32,
    nx: usize,
    ny: usize,
    /// the triangles of cell `c` are `items[start[c]..start[c + 1]]`
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Grid2 {
    /// The triangles seen along `axis`, sorted into square cells of `cell` metres.
    fn new(tris: &[([Vec3; 3], [Vec3; 3])], axis: usize, cell: f32) -> Grid2 {
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for (p, _) in tris {
            for v in p {
                lo = lo.min(plane(axis, *v));
                hi = hi.max(plane(axis, *v));
            }
        }
        if lo.x > hi.x {
            lo = Vec2::ZERO;
            hi = Vec2::ZERO;
        }
        let nx = ((hi.x - lo.x) / cell) as usize + 1;
        let ny = ((hi.y - lo.y) / cell) as usize + 1;
        // the cells each triangle covers, counted, then laid out in one array
        let spans: Vec<[usize; 4]> = tris
            .iter()
            .map(|(p, _)| {
                let q = p.map(|v| plane(axis, v));
                let (a, b) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
                let (x0, y0) = (((a.x - lo.x) / cell) as usize, ((a.y - lo.y) / cell) as usize);
                [x0, y0, (((b.x - lo.x) / cell) as usize).min(nx - 1), (((b.y - lo.y) / cell) as usize).min(ny - 1)]
            })
            .collect();
        let mut start = vec![0u32; nx * ny + 1];
        for &[x0, y0, x1, y1] in &spans {
            for iy in y0..=y1 {
                for ix in x0..=x1 {
                    start[iy * nx + ix + 1] += 1;
                }
            }
        }
        for c in 0..nx * ny {
            start[c + 1] += start[c];
        }
        let mut fill = start[..nx * ny].to_vec();
        let mut items = vec![0u32; start[nx * ny] as usize];
        for (t, &[x0, y0, x1, y1]) in spans.iter().enumerate() {
            for iy in y0..=y1 {
                for ix in x0..=x1 {
                    let c = iy * nx + ix;
                    items[fill[c] as usize] = t as u32;
                    fill[c] += 1;
                }
            }
        }
        Grid2 { min: lo, cell, nx, ny, start, items }
    }

    fn index(&self, q: Vec2) -> Option<usize> {
        let f = (q - self.min) / self.cell;
        if f.x < 0.0 || f.y < 0.0 {
            return None;
        }
        let (ix, iy) = (f.x as usize, f.y as usize);
        (ix < self.nx && iy < self.ny).then_some(iy * self.nx + ix)
    }
}

/// Finds where a straight line along an axis first meets the car's surface.
pub struct Raycaster {
    tris: Vec<([Vec3; 3], [Vec3; 3])>,
    grids: Vec<Grid2>,
}

impl Raycaster {
    pub fn new(mb: &MeshBuilder) -> Raycaster {
        let tris: Vec<([Vec3; 3], [Vec3; 3])> = mb
            .i
            .chunks(3)
            .map(|t| {
                let v = |k: usize| &mb.v[t[k] as usize];
                ([Vec3::from(v(0).pos), Vec3::from(v(1).pos), Vec3::from(v(2).pos)], [Vec3::from(v(0).normal), Vec3::from(v(1).normal), Vec3::from(v(2).normal)])
            })
            .collect();
        let cell = 0.06;
        // one grid per axis, each on its own thread
        let grids = std::thread::scope(|scope| {
            let tris = &tris;
            let work: Vec<_> = (0..3).map(|axis| scope.spawn(move || Grid2::new(tris, axis, cell))).collect();
            work.into_iter().map(|w| w.join().expect("raycaster grid")).collect()
        });
        Raycaster { tris, grids }
    }

    /// The first point of the surface met from the side `proj` at 2D point
    /// `q`, and the surface normal there.
    pub fn cast(&self, proj: Proj, q: Vec2) -> Option<(Vec3, Vec3)> {
        let axis = proj.axis();
        let sign = proj.sign();
        let grid = &self.grids[axis];
        let cell = grid.index(q)?;
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        for &t in &grid.items[grid.start[cell] as usize..grid.start[cell + 1] as usize] {
            let (p, n) = &self.tris[t as usize];
            let (a, b, c) = (plane(axis, p[0]), plane(axis, p[1]), plane(axis, p[2]));
            let (v0, v1, v2) = (b - a, c - a, q - a);
            let d = v0.x * v1.y - v1.x * v0.y;
            if d.abs() < 1e-12 {
                continue;
            }
            let u = (v2.x * v1.y - v1.x * v2.y) / d;
            let v = (v0.x * v2.y - v2.x * v0.y) / d;
            let w = 1.0 - u - v;
            let e = -1e-4;
            if u < e || v < e || w < e {
                continue;
            }
            let hit = p[0] * w + p[1] * u + p[2] * v;
            let s = depth(axis, hit) * sign;
            if best.is_none_or(|(bs, _, _)| s > bs) {
                best = Some((s, hit, (n[0] * w + n[1] * u + n[2] * v).normalize_or_zero()));
            }
        }
        best.map(|(_, p, n)| (p, n))
    }
}

// ------------------------------------------------------------------ race numbers

/// Segments of a digit (seven-segment, slanted like a racing number) in a
/// box `w` x `h` centred on (cx, cy): u to the right, v up.
fn digit_segments(d: u32, cx: f32, cy: f32, w: f32, h: f32) -> Vec<Vec<Vec2>> {
    const ON: [u8; 10] = [0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111, 0b1111111, 0b1101111];
    let t = w * 0.24;
    let (hw, hh) = (w * 0.5, h * 0.5);
    let gap = t * 0.18;
    // a, b, c, d, e, f, g: (centre u, centre v, half width, half height)
    let seg = [
        (0.0, hh - t * 0.5, hw - gap, t * 0.5),
        (hw - t * 0.5, hh * 0.5, t * 0.5, hh * 0.5 - gap),
        (hw - t * 0.5, -hh * 0.5, t * 0.5, hh * 0.5 - gap),
        (0.0, -hh + t * 0.5, hw - gap, t * 0.5),
        (-hw + t * 0.5, -hh * 0.5, t * 0.5, hh * 0.5 - gap),
        (-hw + t * 0.5, hh * 0.5, t * 0.5, hh * 0.5 - gap),
        (0.0, 0.0, hw - gap, t * 0.5),
    ];
    let slant = 0.2;
    let mut out = Vec::new();
    for (k, (u, v, a, b)) in seg.iter().enumerate() {
        if ON[d as usize % 10] & (1 << k) == 0 {
            continue;
        }
        out.push(rect(*u, *v, *a, *b).into_iter().map(|p| vec2(cx + p.x + p.y * slant, cy + p.y)).collect());
    }
    out
}

/// The digits of `n` side by side, centred on (cx, cy), `h` high.
pub fn number_segments(n: u32, cx: f32, cy: f32, h: f32) -> Vec<Vec<Vec2>> {
    let text = n.to_string();
    let w = h * 0.55;
    let pitch = w * 1.25;
    let count = text.len() as f32;
    let mut out = Vec::new();
    for (k, ch) in text.chars().enumerate() {
        let x = cx + (k as f32 - (count - 1.0) * 0.5) * pitch;
        out.extend(digit_segments(ch.to_digit(10).unwrap_or(0), x, cy, w, h));
    }
    out
}

// ------------------------------------------------------------------ the kit

/// What a model's dressing function works with: stickers laid on the body,
/// parts added to it, and where the lamps are (for their glow at night).
pub struct Kit<'a> {
    pub spec: &'a CarSpec,
    pub model: &'a CarModel,
    pub livery: Livery,
    pub interior: bool,
    /// fewer, bigger pieces: the look seen from afar
    pub coarse: bool,
    pub body: &'a Loft,
    pub cabin: &'a Loft,
    mb: &'a mut MeshBuilder,
    rc: &'a Raycaster,
    pal: &'a Palette,
    pub heads: Vec<Vec3>,
    pub tails: Vec<Vec3>,
    /// parts above this height are left out from the driver's seat
    roof_line: f32,
    /// from the seat, no top between these z: nothing is laid there from above
    open: Option<(f32, f32)>,
}

impl Kit<'_> {
    /// Lays a convex sticker; returns the centre of what was laid.
    pub fn decal(&mut self, proj: Proj, shape: &[Vec2], role: Role, layer: u8) -> Option<Vec3> {
        if shape.len() < 3 {
            return None;
        }
        let mut shape = shape.to_vec();
        if area(&shape) < 0.0 {
            shape.reverse();
        }
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for p in &shape {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let size = hi - lo;
        let step = if self.coarse { (size.min_element() / 2.0).clamp(0.03, 0.1) } else { (size.min_element() / 3.0).clamp(0.012, 0.04) };
        let finest = if self.coarse { 0.04 } else { 0.016 };
        let (nx, ny) = (((size.x / step).ceil() as usize).max(1), ((size.y / step).ceil() as usize).max(1));
        let (sx, sy) = (size.x / nx as f32, size.y / ny as f32);
        let mat = self.pal.mat(role);
        let off = 0.003 + 0.0016 * layer as f32;
        let out = proj.out();
        let facing = if proj == Proj::Top { 0.3 } else { 0.12 };
        let mut cache: HashMap<(i64, i64), Option<(Vec3, Vec3)>> = HashMap::new();
        let (mut sum, mut count) = (Vec3::ZERO, 0usize);
        // cells of the sticker; one that is partly off the surface (at an
        // edge or a wheel arch) is split until it is about a centimetre wide
        let mut todo: Vec<(Vec2, Vec2)> = Vec::with_capacity(nx * ny);
        for iy in 0..ny {
            for ix in 0..nx {
                let a = vec2(lo.x + ix as f32 * sx, lo.y + iy as f32 * sy);
                todo.push((a, a + vec2(sx, sy)));
            }
        }
        while let Some((a, b)) = todo.pop() {
            let cell = [a, vec2(b.x, a.y), b, vec2(a.x, b.y)];
            let piece = clip_convex(&cell, &shape);
            if piece.len() < 3 || area(&piece).abs() < 1e-9 {
                continue;
            }
            let mut hits = Vec::with_capacity(piece.len());
            for q in &piece {
                if proj == Proj::Top && self.open.is_some_and(|(f, b)| q.y < f + 0.1 && q.y > b - 0.1) {
                    break;
                }
                let key = ((q.x * 20000.0).round() as i64, (q.y * 20000.0).round() as i64);
                // only on surfaces that face this way (not smeared down a steep side)
                let h = *cache.entry(key).or_insert_with(|| self.rc.cast(proj, *q).filter(|(_, n)| n.dot(out) > facing));
                if let Some(h) = h {
                    hits.push(h);
                }
            }
            if hits.len() != piece.len() {
                if !hits.is_empty() && (b - a).max_element() > finest {
                    let m = (a + b) * 0.5;
                    todo.extend([(a, m), (vec2(m.x, a.y), vec2(b.x, m.y)), (vec2(a.x, m.y), vec2(m.x, b.y)), (m, b)]);
                }
                continue;
            }
            let ids: Vec<u32> = hits
                .iter()
                .map(|(p, n)| {
                    let n = *n;
                    sum += *p;
                    count += 1;
                    self.mb.vert(*p + n * off, n, mat)
                })
                .collect();
            for i in 1..ids.len() - 1 {
                self.mb.tri(ids[0], ids[i], ids[i + 1]);
            }
        }
        if count == 0 {
            return None;
        }
        let center = sum / count as f32;
        match role {
            Role::Head if layer >= 3 => self.heads.push(center),
            Role::Tail if layer >= 3 => self.tails.push(center),
            _ => {}
        }
        Some(center)
    }

    /// A sticker on both sides of the car ((z, y) points).
    pub fn sides(&mut self, shape: &[Vec2], role: Role, layer: u8) {
        self.decal(Proj::Left, shape, role, layer);
        self.decal(Proj::Right, shape, role, layer);
    }

    /// A sticker from above, front or back, and its mirror image across the
    /// middle when `mirror` ((x, ...) points).
    pub fn laid(&mut self, proj: Proj, shape: &[Vec2], role: Role, layer: u8, mirror: bool) {
        self.decal(proj, shape, role, layer);
        if mirror {
            let other: Vec<Vec2> = shape.iter().map(|p| vec2(-p.x, p.y)).collect();
            self.decal(proj, &other, role, layer);
        }
    }

    /// The car keeps its own wing (the livery fits none of the others).
    pub fn own_wing(&self) -> bool {
        self.livery.wing == 0
    }

    /// The car keeps its own bonnet, roof parts and tailpipes.
    pub fn own_bonnet(&self) -> bool {
        self.livery.bonnet == 0
    }

    pub fn own_roof(&self) -> bool {
        self.livery.roof == 0
    }

    pub fn own_exhaust(&self) -> bool {
        self.livery.exhaust == 0
    }

    /// The flat of the roof: from the front to the back z where the cabin is
    /// within 3 cm of its highest.
    pub fn roof_span(&self) -> Option<(f32, f32)> {
        let peak = self.model.cabin.iter().map(|s| s.y[2]).fold(f32::MIN, f32::max);
        let (mut front, mut back) = (f32::MIN, f32::MAX);
        let steps = 80;
        for i in 0..=steps {
            let z = self.cabin.front + (self.cabin.back - self.cabin.front) * i as f32 / steps as f32;
            if self.cabin_at(z).y[2] > peak - 0.03 {
                front = front.max(z);
                back = back.min(z);
            }
        }
        (front > back).then_some((front, back))
    }

    /// The top of the car (body, cabin or what was laid before the stickers)
    /// seen from above at (x, z): the point and the normal there.
    fn top_at(&self, x: f32, z: f32) -> Option<(Vec3, Vec3)> {
        self.rc.cast(Proj::Top, vec2(x, z))
    }

    fn keep(&self, top: f32) -> bool {
        !self.interior || top < self.roof_line
    }

    /// A part with rounded edges, and its mirror image on the right when `mirror`.
    pub fn part(&mut self, center: [f32; 3], size: [f32; 3], bevel: f32, role: Role, mirror: bool) {
        self.part_at(&Mat4::IDENTITY, center, size, bevel, role, mirror);
    }

    /// The same, turned and placed by `m`.
    pub fn part_at(&mut self, m: &Mat4, center: [f32; 3], size: [f32; 3], bevel: f32, role: Role, mirror: bool) {
        let top = m.transform_point3(Vec3::from(center)).y;
        if !self.keep(top - size[1] * 0.5) {
            return;
        }
        let mat = self.pal.mat(role);
        rbox(self.mb, m, Vec3::from(center), Vec3::from(size), bevel, mat);
        if mirror {
            let mm = Mat4::from_scale(vec3(-1.0, 1.0, 1.0)) * *m;
            rbox(self.mb, &mm, Vec3::from(center), Vec3::from(size), bevel, mat);
        }
    }

    /// A round part from `a` to `b` (radii `ra`, `rb`).
    #[allow(clippy::too_many_arguments)]
    pub fn rod(&mut self, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, sides: usize, role: Role, caps: bool, mirror: bool) {
        if !self.keep(a[1].min(b[1])) {
            return;
        }
        let mat = self.pal.mat(role);
        cyl(self.mb, &Mat4::IDENTITY, Vec3::from(a), Vec3::from(b), ra, rb, sides, mat, caps);
        if mirror {
            let f = |p: [f32; 3]| vec3(-p[0], p[1], p[2]);
            cyl(self.mb, &Mat4::IDENTITY, f(a), f(b), ra, rb, sides, mat, caps);
        }
    }

    /// A round spot lamp looking forward: a black can, a chrome ring and the lens.
    pub fn spot(&mut self, c: [f32; 3], r: f32, depth: f32, mirror: bool) {
        for x in if mirror { vec![c[0], -c[0]] } else { vec![c[0]] } {
            let at = vec3(x, c[1], c[2]);
            let (k, ring, lens) = (self.pal.mat(Role::Black), self.pal.mat(Role::Chrome), self.pal.mat(Role::Head));
            cyl(self.mb, &Mat4::IDENTITY, at - vec3(0.0, 0.0, depth), at, r * 0.8, r, 18, k, true);
            cyl(self.mb, &Mat4::IDENTITY, at, at + vec3(0.0, 0.0, 0.012), r, r * 0.97, 18, ring, false);
            cyl(self.mb, &Mat4::IDENTITY, at, at + vec3(0.0, 0.0, 0.01), r * 0.86, r * 0.84, 18, lens, true);
            self.heads.push(at + vec3(0.0, 0.0, 0.02));
        }
    }

    /// A door mirror on each side: an arm from the door and a body-coloured shell.
    pub fn mirrors(&mut self, z: f32, y: f32, x: f32, shell: Role) {
        self.part([x - 0.06, y - 0.03, z], [0.12, 0.04, 0.05], 0.015, Role::Dark, true);
        self.part([x + 0.02, y, z - 0.01], [0.12, 0.1, 0.16], 0.04, shell, true);
        self.part([x + 0.02, y, z - 0.092], [0.1, 0.075, 0.01], 0.004, Role::Glass, true);
    }

    /// The race number on a roundel on each door (if the livery has one).
    pub fn door_numbers(&mut self, z: f32, y: f32, size: f32) {
        let n = self.livery.number;
        if n == 0 {
            return;
        }
        self.sides(&ellipse(z, y, size * 0.62, size * 0.62), Role::Plate, 1);
        for (proj, dir) in [(Proj::Left, -1.0f32), (Proj::Right, 1.0)] {
            // read from the outside: on the left side the text runs to the back
            for seg in number_segments(n as u32, 0.0, 0.0, size * 0.62) {
                let pts: Vec<Vec2> = seg.iter().map(|p| vec2(z + dir * p.x, y + p.y)).collect();
                self.decal(proj, &pts, Role::Digit, 2);
            }
        }
    }

    /// The race number from above (roof or bonnet), read from behind the car.
    pub fn top_number(&mut self, z: f32, size: f32, plate: bool) {
        let n = self.livery.number;
        if n == 0 {
            return;
        }
        // above a carbon roof
        if plate {
            self.decal(Proj::Top, &rrect(0.0, z, size * 0.75, size * 0.62, 0.05), Role::Plate, 2);
        }
        for seg in number_segments(n as u32, 0.0, 0.0, size * 0.75) {
            let pts: Vec<Vec2> = seg.iter().map(|p| vec2(-p.x, z + p.y)).collect();
            self.decal(Proj::Top, &pts, Role::Digit, 3);
        }
    }

    /// The section of the body or cabin at `z`.
    pub fn body_at(&self, z: f32) -> Station {
        self.body.at(z)
    }

    pub fn cabin_at(&self, z: f32) -> Station {
        self.cabin.at(z)
    }

    /// A side window from `front` to `back` (z at the bottom and the top
    /// edge), `inset` below the roof rail and above the cabin's foot.
    pub fn side_window(&mut self, front: (f32, f32), back: (f32, f32), low: f32, high: f32, role: Role) {
        if self.interior {
            return;
        }
        let at = |z: f32, y: f32| vec2(z, y);
        let (fb, ft, bt, bb) = (self.cabin_at(front.0), self.cabin_at(front.1), self.cabin_at(back.1), self.cabin_at(back.0));
        let shape = vec![at(front.0, fb.y[0] + low), at(front.1, ft.y[1] - high), at(back.1, bt.y[1] - high), at(back.0, bb.y[0] + low)];
        self.sides(&shape, role, 3);
    }

    /// Glass on the top of the cabin between z0 and z1 (windscreen, rear
    /// window), `pillar` in from the top edges.
    pub fn top_glass(&mut self, z0: f32, z1: f32, pillar: f32) {
        if self.interior {
            return;
        }
        let (a, b) = (self.cabin_at(z0), self.cabin_at(z1));
        let shape = vec![vec2(a.w[2] - pillar, z0), vec2(b.w[2] - pillar, z1), vec2(-(b.w[2] - pillar), z1), vec2(-(a.w[2] - pillar), z0)];
        self.decal(Proj::Top, &shape, Role::Glass, 3);
    }
}

// ------------------------------------------------------------------ wheel arches

/// How far out (x) the section `ring` reaches at height `y`; `floor` where
/// it does not reach that height at all.
fn reach(ring: &[Vec2], y: f32, floor: f32) -> f32 {
    ring.windows(2)
        .filter(|w| (w[0].y - y) * (w[1].y - y) <= 0.0 && (w[1].y - w[0].y).abs() > 1e-6)
        .map(|w| w[0].x + (w[1].x - w[0].x) * (y - w[0].y) / (w[1].y - w[0].y))
        .fold(floor, f32::max)
}

/// The arches as fitted: the wide kit bolts plastic extensions on them.
fn fitted_arch(model: &CarModel, livery: &Livery) -> Arch {
    let a = model.arch;
    if livery.kit == 2 {
        Arch { gap: a.gap, lip: a.lip.max(0.1), out: a.out.max(0.05), role: Role::Dark, flare: true }
    } else {
        a
    }
}

/// The openings round the wheels.
pub fn wheel_holes(spec: &CarSpec, arch: &Arch) -> Vec<Hole> {
    let r = spec.wheel_radius;
    [spec.base.cg_front, -spec.base.cg_rear].iter().map(|&z| Hole { z, y: r, r: r + arch.gap }).collect()
}

/// Behind each opening a dark well (a liner round the wheel and a wall on
/// its inner side), and round its edge a lip or a plastic flare, on both
/// sides. `rc` sees the body before it was cut; `round` and `crown` shape
/// its sections.
#[allow(clippy::too_many_arguments)]
fn wheel_arches(mb: &mut MeshBuilder, rc: &Raycaster, body: &Loft, round: [f32; 3], crown: f32, holes: &[Hole], x_in: f32, arch: &Arch, pal: &Palette) {
    let under = pal.mat(Role::Under);
    let lip_m = pal.mat(arch.role);
    let steps = 40;
    for h in holes {
        let floor = body.at(h.z).y[0];
        let a0 = ((floor + 0.004 - h.y) / h.r).clamp(-1.0, 1.0).asin();
        let angles: Vec<f32> = (0..=steps).map(|i| a0 + (PI - 2.0 * a0) * i as f32 / steps as f32).collect();
        let at = |r: f32, a: f32| vec2(h.z + a.cos() * r, h.y + a.sin() * r);
        // where no side is seen (the opening rises above a low bonnet): the
        // body's own width at that height, nothing above its top
        let side_w = |q: Vec2| reach(&section_ring(&body.at(q.x), round, crown), q.y, x_in);
        let surface = |q: Vec2| rc.cast(Proj::Left, q).filter(|(_, n)| n.x > 0.05);
        // the edge of the opening, the outer edge of the lip, the foot of a flare
        let (r_in, r_out) = (h.r - 0.012, h.r + arch.lip);
        let cols: Vec<Option<[(Vec3, Vec3); 3]>> = angles
            .iter()
            .map(|&a| {
                let foot = surface(at(r_out + 0.006, a))?;
                let edge = surface(at(r_in, a)).or_else(|| surface(at(h.r + 0.004, a)))?;
                let outer = surface(at(r_out, a))?;
                Some([edge, outer, foot])
            })
            .collect();
        for side in [1.0f32, -1.0] {
            let s = |p: Vec3| vec3(p.x * side, p.y, p.z);
            // the liner, from the body's surface in to the wall
            let mut prev: Option<(u32, u32)> = None;
            for &a in &angles {
                let q = at(h.r, a);
                let x_out = surface(q).map_or_else(|| side_w(q), |(p, _)| p.x) - 0.004;
                let n = s(vec3(0.0, -a.sin(), -a.cos()));
                let i0 = mb.vert(s(vec3(x_in, q.y, q.x)), n, under);
                let i1 = mb.vert(s(vec3(x_out.max(x_in), q.y, q.x)), n, under);
                if let Some((p0, p1)) = prev {
                    mb.quad(p0, i0, i1, p1);
                }
                prev = Some((i0, i1));
            }
            let wall: Vec<Vec3> = angles.iter().map(|&a| at(h.r, a)).map(|q| s(vec3(x_in, q.y, q.x))).collect();
            mb.flat(&wall, vec3(side, 0.0, 0.0), under);
            // the lip: tucked into the well, raised by `out` at the edge, then
            // sloping down to the body (or a flat flare with a step down)
            let mut prev: Option<[u32; 6]> = None;
            for (k, &a) in angles.iter().enumerate() {
                let Some([(pe, ne), (po, no), (pf, nf)]) = cols[k] else {
                    prev = None;
                    continue;
                };
                let radial = vec3(0.0, a.sin(), a.cos());
                let top = pe + ne * arch.out;
                let tuck = vec3(pe.x - 0.03, pe.y, pe.z);
                let (rim_p, face_n, wall_n) = if arch.flare {
                    // a flat extension bolted on: level with the raised edge, then a
                    // wall straight back to the body
                    let q = at(r_out, a);
                    let rim = vec3(top.x, q.y, q.x);
                    (rim, vec3(1.0, 0.0, 0.0), (radial + Vec3::X * 0.3).normalize_or_zero())
                } else {
                    (po + no * 0.0015, (ne + no + radial * (arch.out / arch.lip.max(0.01))).normalize_or_zero(), no)
                };
                let inward = s(-radial);
                let ids = [
                    mb.vert(s(tuck), inward, lip_m),
                    mb.vert(s(top), inward, lip_m),
                    mb.vert(s(top), s(face_n), lip_m),
                    mb.vert(s(rim_p), s(face_n), lip_m),
                    mb.vert(s(rim_p), s(wall_n), lip_m),
                    mb.vert(s(if arch.flare { vec3(pf.x.min(top.x) - 0.01, pf.y, pf.z) } else { pf + nf * 0.0015 }), s(wall_n), lip_m),
                ];
                if let Some(p) = prev {
                    mb.quad(p[0], ids[0], ids[1], p[1]);
                    mb.quad(p[2], ids[2], ids[3], p[3]);
                    if arch.flare {
                        mb.quad(p[4], ids[4], ids[5], p[5]);
                    }
                }
                prev = Some(ids);
            }
        }
    }
}

// ------------------------------------------------------------------ wheels

/// How the rims look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RimStyle {
    /// straight spokes
    Spokes(usize),
    /// a solid gravel wheel with a ring of holes
    Dish,
    /// angled vanes over a dark face
    Turbine,
    /// pairs of thin spokes opening toward the lip
    Split(usize),
    /// a wide polished lip, the spokes set far back
    Deep(usize),
}

impl RimStyle {
    pub fn new(model: &CarModel, rims: usize) -> RimStyle {
        match rims {
            1 => RimStyle::Spokes(5),
            2 => RimStyle::Spokes(10),
            3 => RimStyle::Dish,
            4 => RimStyle::Turbine,
            5 => RimStyle::Split(6),
            6 => RimStyle::Deep(5),
            _ if model.dish => RimStyle::Dish,
            _ => RimStyle::Spokes(model.spokes),
        }
    }

    /// How much further back the hub, the disc and the calliper sit.
    pub fn inset(self) -> f32 {
        if matches!(self, RimStyle::Deep(_)) { 0.05 } else { 0.0 }
    }
}

/// The share of a wheel's radius taken by the rim: the size of the livery,
/// else smaller on knobbly tyres.
pub fn rim_share(lugs: bool, size: usize) -> f32 {
    match RIM_SIZES[size.min(RIM_SIZES.len() - 1)].1 {
        s if s > 0.0 => s,
        _ if lugs => 0.6,
        _ => 0.68,
    }
}

/// A bar with rounded edges from `a` to `b`: `width` across, `thick` along the axle (x).
fn beam(mb: &mut MeshBuilder, a: Vec3, b: Vec3, width: f32, thick: f32, bevel: f32, mat: Mat) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let y = d / len;
    let z = Vec3::X.cross(y).normalize_or_zero();
    let x = y.cross(z);
    let m = Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), ((a + b) * 0.5).extend(1.0));
    rbox(mb, &m, Vec3::ZERO, vec3(thick, len, width), bevel, mat);
}

/// A wheel in its own space: the axle along x, the outer face toward +x.
/// `share`: the part of the radius taken by the rim (`rim_share`).
#[allow(clippy::too_many_arguments)]
pub fn build_wheel(mb: &mut MeshBuilder, pal: &Palette, r: f32, ww: f32, style: RimStyle, lugs: bool, coarse: bool, tyres: usize, share: f32) {
    // fewer sides from afar
    let n = |k: usize| if coarse { (k / 2).max(8) } else { k };
    let id = Mat4::IDENTITY;
    let hw = ww * 0.5;
    let rim_r = r * share;
    let tyre = pal.mat(Role::Rubber);
    // tyre: beads, bulging sidewalls, rounded shoulders, flat tread; a big
    // rim leaves a thin sidewall
    let wall = r - rim_r;
    let shoulder = r - (wall * 0.5).min(0.05);
    let side_r = (rim_r + wall * 0.45).min(shoulder - 0.005);
    let profile = [
        (-hw * 0.8, rim_r - 0.005),
        (-hw * 0.97, side_r),
        (-hw, shoulder),
        (-hw * 0.9, r - 0.012),
        (-hw * 0.7, r),
        (hw * 0.7, r),
        (hw * 0.9, r - 0.012),
        (hw, shoulder),
        (hw * 0.97, side_r),
        (hw * 0.8, rim_r - 0.005),
    ];
    revolve(mb, &id, &profile, n(36), tyre, 0.0);
    // the outer sidewall: white letters, a white wall or a red line
    let wall_x = |rad: f32| {
        let (a, b, c) = ((hw * 0.8, rim_r - 0.005), (hw * 0.97, side_r), (hw, shoulder));
        let (p, q) = if rad < b.1 { (a, b) } else { (b, c) };
        p.0 + (q.0 - p.0) * ((rad - p.1) / (q.1 - p.1)).clamp(0.0, 1.0) + 0.0025
    };
    let band = |mb: &mut MeshBuilder, r0: f32, r1: f32, m: Mat| revolve(mb, &id, &[(wall_x(r0), r0), (wall_x(r1), r1)], n(36), m, 0.0);
    match tyres {
        1 if !coarse => {
            let white = pal.mat(Role::White);
            let rad = (side_r + shoulder) * 0.5;
            let tall_max = (shoulder - side_r).max(0.012) * 0.9;
            for arc in [0.0f32, PI] {
                for i in 0..10 {
                    let a = arc - 0.55 + i as f32 * 0.12;
                    let tall = [0.03f32, 0.026, 0.03, 0.022, 0.03, 0.028, 0.03, 0.024, 0.03, 0.026][i].min(tall_max);
                    let m = Mat4::from_rotation_x(a);
                    rbox(mb, &m, vec3(wall_x(rad) + 0.001, rad, 0.0), vec3(0.004, tall, 0.022), 0.002, white);
                }
            }
        }
        2 => band(mb, rim_r + 0.012, side_r + (r - side_r) * 0.3, pal.mat(Role::White)),
        3 => band(mb, side_r - 0.006, side_r + 0.006, finish(rgb(0.8, 0.06, 0.05), 0.5, 0.0, 0, 0.3)),
        _ => {}
    }
    if lugs {
        // big tread blocks, staggered on two rows
        let blocks = if coarse { 12 } else { 18 };
        for k in 0..blocks {
            let a = k as f32 / blocks as f32 * TAU;
            for (row, x) in [(0, -hw * 0.45), (1, hw * 0.45)] {
                let a = a + row as f32 * TAU / (2 * blocks) as f32;
                let m = Mat4::from_rotation_x(a);
                rbox(mb, &m, vec3(x, r + 0.008, 0.0), vec3(hw * 0.75, 0.03, 0.09), 0.01, tyre);
            }
        }
    }
    // the rim: a dark barrel inside, a lip at the face, set back a little
    let face = hw * 0.72;
    let inset = style.inset();
    let inner = pal.mat(Role::Metal);
    let rim = pal.mat(Role::Rim);
    let chrome = pal.mat(Role::Chrome);
    let deep = matches!(style, RimStyle::Deep(_));
    cyl(mb, &id, vec3(-hw * 0.75, 0.0, 0.0), vec3(face - 0.02, 0.0, 0.0), rim_r, rim_r, n(28), finish(rgb(0.12, 0.12, 0.13), 0.4, 0.5, 0, 0.0), false);
    revolve(mb, &id, &[(face - 0.03, rim_r - 0.002), (face, rim_r + 0.006), (face + 0.006, rim_r - 0.012), (face - 0.004, rim_r - 0.03)], n(32), if deep { chrome } else { rim }, 0.0);
    // brake disc behind the spokes
    cyl(mb, &id, vec3(face - 0.11 - inset, 0.0, 0.0), vec3(face - 0.085 - inset, 0.0, 0.0), rim_r * 0.8, rim_r * 0.8, n(24), inner, true);
    let hub_x = face - 0.035 - inset;
    match style {
        RimStyle::Dish => {
            // a solid gravel wheel: a dished face with a ring of holes
            revolve(mb, &id, &[(face - 0.02, rim_r - 0.03), (face - 0.008, rim_r * 0.75), (hub_x + 0.005, rim_r * 0.35), (hub_x + 0.01, 0.0)], n(28), rim, 0.0);
            let hole = pal.mat(Role::Under);
            for k in 0..8 {
                let a = k as f32 / 8.0 * TAU;
                let (s, c) = a.sin_cos();
                let center = vec3(face - 0.006, c * rim_r * 0.58, s * rim_r * 0.58);
                let m = Mat4::from_translation(center) * Mat4::from_rotation_x(a);
                cyl(mb, &m, vec3(0.0, 0.0, 0.0), vec3(0.004, 0.0, 0.0), rim_r * 0.12, rim_r * 0.12, 12, hole, true);
            }
        }
        RimStyle::Spokes(count) => {
            let count = count.max(3);
            let width = if count > 7 { 0.028 } else { 0.055 };
            for k in 0..count {
                let a = k as f32 / count as f32 * TAU;
                // each spoke leans from the recessed hub out to the lip
                let len = rim_r - 0.055;
                let lean = (0.03f32).atan2(len);
                let m = Mat4::from_rotation_x(a) * Mat4::from_translation(vec3(hub_x + 0.012, 0.05 + len * 0.5, 0.0)) * Mat4::from_rotation_z(-lean);
                rbox(mb, &m, Vec3::ZERO, vec3(0.022, len, width), 0.008, rim);
            }
        }
        RimStyle::Turbine => {
            // a dark face, and over it vanes pitched like a turbine's
            revolve(mb, &id, &[(face - 0.022, rim_r - 0.028), (face - 0.03, rim_r * 0.55), (hub_x, 0.07)], n(28), finish(rgb(0.09, 0.09, 0.1), 0.5, 0.4, 0, 0.0), 0.0);
            let vanes = if coarse { 10 } else { 14 };
            let len = rim_r - 0.1;
            for k in 0..vanes {
                let a = k as f32 / vanes as f32 * TAU;
                let m = Mat4::from_rotation_x(a) * Mat4::from_translation(vec3(face - 0.016, 0.075 + len * 0.5, 0.0)) * Mat4::from_rotation_y(0.75);
                rbox(mb, &m, Vec3::ZERO, vec3(0.012, len, 0.055), 0.004, rim);
            }
            // a ring holding the tips
            revolve(mb, &id, &[(face - 0.012, rim_r - 0.022), (face - 0.004, rim_r - 0.026), (face - 0.004, rim_r - 0.04), (face - 0.012, rim_r - 0.044)], n(32), rim, 0.0);
        }
        RimStyle::Split(pairs) => {
            for k in 0..pairs.max(3) {
                let a = k as f32 / pairs.max(3) as f32 * TAU;
                for side in [-1.0f32, 1.0] {
                    let (from, to) = (a + side * 0.2, a + side * 0.1);
                    let p0 = vec3(hub_x + 0.012, from.cos() * 0.055, from.sin() * 0.055);
                    let p1 = vec3(face + 0.004, to.cos() * (rim_r - 0.01), to.sin() * (rim_r - 0.01));
                    beam(mb, p0, p1, 0.022, 0.022, 0.007, rim);
                }
            }
        }
        RimStyle::Deep(count) => {
            // the flat of the polished lip, a step down into the barrel, the
            // spokes far back
            revolve(mb, &id, &[(face + 0.005, rim_r - 0.01), (face + 0.005, rim_r - 0.046), (face - 0.003, rim_r - 0.052), (hub_x + 0.03, rim_r - 0.056)], n(32), chrome, 0.0);
            for k in 0..count.max(3) {
                let a = k as f32 / count.max(3) as f32 * TAU;
                let dir = vec3(0.0, a.cos(), a.sin());
                beam(mb, vec3(hub_x + 0.012, 0.0, 0.0) + dir * 0.05, vec3(hub_x + 0.03, 0.0, 0.0) + dir * (rim_r - 0.058), 0.05, 0.024, 0.008, rim);
            }
            if !coarse {
                for k in 0..18 {
                    let a = k as f32 / 18.0 * TAU;
                    let c = vec3(face + 0.005, a.cos() * (rim_r - 0.028), a.sin() * (rim_r - 0.028));
                    cyl(mb, &id, c, c + vec3(0.005, 0.0, 0.0), 0.0045, 0.004, 6, chrome, true);
                }
            }
        }
    }
    // hub, nuts and centre cap
    cyl(mb, &id, vec3(hub_x - 0.01, 0.0, 0.0), vec3(hub_x + 0.016, 0.0, 0.0), 0.075, 0.07, 18, rim, true);
    for k in 0..if coarse { 0 } else { 5 } {
        let a = k as f32 / 5.0 * TAU;
        let c = vec3(hub_x + 0.016, a.cos() * 0.045, a.sin() * 0.045);
        cyl(mb, &id, c, c + vec3(0.012, 0.0, 0.0), 0.009, 0.008, 6, chrome, true);
    }
    cyl(mb, &id, vec3(hub_x + 0.016, 0.0, 0.0), vec3(hub_x + 0.026, 0.0, 0.0), 0.028, 0.022, 14, chrome, true);
}

/// The brake calliper (it does not turn with the wheel), in wheel space.
pub fn build_caliper(mb: &mut MeshBuilder, pal: &Palette, r: f32, ww: f32, share: f32, inset: f32) {
    let rim_r = r * share;
    let face = ww * 0.5 * 0.72;
    let m = Mat4::from_rotation_x(0.75);
    rbox(mb, &m, vec3(face - 0.075 - inset, rim_r * 0.72, 0.0), vec3(0.045, 0.09, 0.17), 0.015, pal.mat(Role::Caliper));
}

// ------------------------------------------------------------------ a whole car

/// A car's look as triangles, before it goes to the graphics card.
pub struct CarMeshData {
    pub body: MeshBuilder,
    pub wheel: MeshBuilder,
    pub caliper: MeshBuilder,
    /// where the headlights and tail lights are (car space)
    pub heads: Vec<Vec3>,
    pub tails: Vec<Vec3>,
}

/// Builds a car's look: `interior` leaves the cabin out (seen from the seat).
/// `coarse`: the cheaper look for cars seen from afar.
pub fn build_car(spec: &CarSpec, paint_index: usize, livery: &Livery, interior: bool, coarse: bool) -> CarMeshData {
    let model = spec.model;
    let livery = livery.sanitized();
    let pal = Palette::new(model, paint_index, &livery);
    let body_loft = Loft::new(model.body);
    let cabin_loft = Loft::new(model.cabin);
    let mut mb = MeshBuilder::default();
    let open = interior.then(|| (cabin_loft.front + 0.05, cabin_loft.back));
    let paint_m = pal.mat(Role::Paint);
    let arch = fitted_arch(model, &livery);
    let holes = wheel_holes(spec, &arch);
    // the well's inner wall, just inside the tyre
    let x_in = spec.half_track - spec.wheel_width * 0.5 - 0.04;
    let body_look = |holes: Vec<Hole>| LoftLook { side: paint_m, top: paint_m, under: pal.mat(Role::Under), open, caps: true, holes, cut_x: x_in + 0.01, cell: if coarse { 0.03 } else { 0.01 } };
    let whole = {
        let mut whole = MeshBuilder::default();
        loft_mesh(&mut whole, &body_loft, model.round, model.crown, &body_look(Vec::new()));
        Raycaster::new(&whole)
    };
    loft_mesh(&mut mb, &body_loft, model.round, model.crown, &body_look(holes.clone()));
    if !interior {
        let roof = pal.mat(Role::Roof);
        loft_mesh(&mut mb, &cabin_loft, model.cabin_round, model.roof_crown, &LoftLook { side: roof, top: roof, under: roof, open: None, caps: true, holes: Vec::new(), cut_x: 0.0, cell: 0.01 });
    }
    // a scoop or a bulge on the bonnet: before the stickers, so they follow it
    bonnet_shell(&mut mb, &whole, &body_loft, &cabin_loft, &livery, &pal);
    let rc = Raycaster::new(&mb);
    wheel_arches(&mut mb, &whole, &body_loft, model.round, model.crown, &holes, x_in, &arch, &pal);
    let roof_line = model.cabin.iter().map(|s| s.y[0]).fold(f32::MAX, f32::min) + 0.25;
    let mut kit = Kit { spec, model, livery, interior, coarse, body: &body_loft, cabin: &cabin_loft, mb: &mut mb, rc: &rc, pal: &pal, heads: Vec::new(), tails: Vec::new(), roof_line, open };
    (model.dress)(&mut kit);
    apply_design(&mut kit);
    fit_parts(&mut kit);
    let (heads, tails) = (dedup(kit.heads), dedup(kit.tails));
    if livery.design == 8 {
        fade_paint(&mut mb, &body_loft);
    }
    let lugs = model.lugs;
    let style = RimStyle::new(model, livery.rims);
    let share = rim_share(lugs, livery.rim_size);
    let mut wheel = MeshBuilder::default();
    build_wheel(&mut wheel, &pal, spec.wheel_radius, spec.wheel_width, style, lugs, coarse, livery.tyres, share);
    let mut caliper = MeshBuilder::default();
    if model.caliper.is_some() || livery.calipers > 0 {
        build_caliper(&mut caliper, &pal, spec.wheel_radius, spec.wheel_width, share, style.inset());
    }
    CarMeshData { body: mb, wheel, caliper, heads, tails }
}

/// The livery's design (`DESIGNS`), and the race number on the doors. The
/// gradient is laid on the paint itself at the end (`fade_paint`).
fn apply_design(k: &mut Kit) {
    let m = k.model;
    match k.livery.design {
        5 => flames(k),
        6 => checker(k),
        7 => lightning(k),
        9 => race_colours(k),
        0 => (m.livery)(k),
        2 => k.top_stripes(m.stripes.0, m.stripes.1, Role::Second),
        3 => k.side_strip(k.body.front - 0.05, k.body.back + 0.05, 0.0, 0.32, Role::Second, 0),
        4 => {
            let (zf, zr) = (k.spec.base.cg_front, -k.spec.base.cg_rear);
            let mid = (zf + zr) * 0.5;
            for dz in [0.32f32, -0.05] {
                let z = mid + dz;
                let (lo, hi) = (k.body_at(z + 0.25), k.body_at(z - 0.2));
                let shape = vec![vec2(z + 0.42, lo.y[0] + 0.03), vec2(z + 0.22, lo.y[0] + 0.03), vec2(z - 0.2, hi.y[1] - 0.03), vec2(z, hi.y[1] - 0.03)];
                k.sides(&shape, Role::Second, 0);
            }
            let front = k.body.front;
            let screen = k.cabin.front;
            k.decal(Proj::Top, &rect(0.0, (front + screen) * 0.5, 0.16, (front - screen) * 0.5 - 0.02), Role::Second, 0);
            roof_number(k);
        }
        _ => {}
    }
    let (z, y, size) = m.door;
    k.door_numbers(z, y, size);
}

/// The race number in the middle of the roof, read from behind.
fn roof_number(k: &mut Kit) {
    if let (false, Some((front, back))) = (k.interior, k.roof_span()) {
        k.top_number((front + back) * 0.5, 0.42, true);
    }
}

/// A ribbon along `path`, `widths` wide at its points: convex pieces, one
/// per stretch, for `decal`. Pieces with no width are left out.
fn ribbon(path: &[Vec2], widths: &[f32]) -> Vec<Vec<Vec2>> {
    let n = path.len();
    let across = |i: usize| {
        let d = path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)];
        vec2(-d.y, d.x).normalize_or_zero()
    };
    (0..n.saturating_sub(1))
        .filter(|&i| widths[i] + widths[i + 1] > 0.004)
        .map(|i| {
            let (na, nb) = (across(i), across(i + 1));
            let (wa, wb) = (widths[i] * 0.5, widths[i + 1] * 0.5);
            let (a, b) = (path[i], path[i + 1]);
            if wb < 1e-4 { vec![a - na * wa, b, a + na * wa] } else { vec![a - na * wa, b - nb * wb, b + nb * wb, a + na * wa] }
        })
        .collect()
}

/// Flames licking back from the nose along the sides and over the bonnet:
/// the second colour, with a core between the two colours.
fn flames(k: &mut Kit) {
    let front = k.body.front - 0.02;
    let axle = k.spec.base.cg_front;
    let n = 8;
    // along the sides: (height on the side, how far past the front wheel, width)
    for (i, &(f, reach, wide)) in [(0.14f32, 0.75f32, 0.13f32), (0.34, 1.4, 0.15), (0.52, 0.95, 0.14), (0.7, 1.6, 0.13), (0.88, 0.85, 0.1)].iter().enumerate() {
        let tip = axle - reach;
        let path: Vec<Vec2> = (0..n)
            .map(|j| {
                let t = j as f32 / (n - 1) as f32;
                let z = front + (tip - front) * t;
                let s = k.body_at(z);
                let y = s.y[0] + 0.03 + (s.y[1] - s.y[0] - 0.06) * f + (t * 4.5 + i as f32 * 1.7).sin() * 0.035 * t;
                vec2(z, y)
            })
            .collect();
        for (layer, role, share, end) in [(0u8, Role::Second, 1.0f32, 1.0f32), (1, Role::Fade(150), 0.42, 0.8)] {
            let widths: Vec<f32> = (0..n).map(|j| wide * share * (1.0 - j as f32 / (n - 1) as f32 / end).max(0.0).powf(0.7)).collect();
            for q in ribbon(&path, &widths) {
                k.sides(&q, role, layer);
            }
        }
    }
    // over the bonnet, each side of the middle
    let len = front - k.cabin.front;
    for (i, &(xf, reach)) in [(0.14f32, 0.62f32), (0.4, 0.88), (0.68, 0.55)].iter().enumerate() {
        let path: Vec<Vec2> = (0..n)
            .map(|j| {
                let t = j as f32 / (n - 1) as f32;
                let z = front - len * reach * t;
                let w = k.body_at(z).w[2];
                vec2(w * xf + (t * 4.0 + i as f32 * 2.1).sin() * 0.04 * t, z)
            })
            .collect();
        for (layer, role, share, end) in [(0u8, Role::Second, 1.0f32, 1.0f32), (1, Role::Fade(150), 0.42, 0.8)] {
            let widths: Vec<f32> = (0..n).map(|j| 0.15 * share * (1.0 - j as f32 / (n - 1) as f32 / end).max(0.0).powf(0.7)).collect();
            for q in ribbon(&path, &widths) {
                k.laid(Proj::Top, &q, role, layer, true);
            }
        }
    }
}

/// Two rows of squares low along each side, three across the bonnet.
fn checker(k: &mut Kit) {
    let size = 0.1;
    let (front, back) = (k.body.front - 0.08, k.body.back + 0.08);
    let cols = ((front - back) / size) as usize;
    for c in 0..cols {
        let z = front - (c as f32 + 0.5) * size;
        let s = k.body_at(z);
        let low = s.y[0] + 0.03 + (s.y[1] - s.y[0]) * 0.14;
        for row in 0..2 {
            if (c + row) % 2 == 0 {
                k.sides(&rect(z, low + (row as f32 + 0.5) * size, size * 0.5, size * 0.5), Role::Second, 0);
            }
        }
    }
    let screen = k.cabin.front;
    if k.body.front - screen > 0.5 {
        let w = k.body_at(screen + 0.2).w[2] - 0.02;
        let cols = (w * 2.0 / size) as usize;
        let x0 = -(cols as f32) * size * 0.5;
        for c in 0..cols {
            for row in 0..3 {
                if (c + row) % 2 == 0 {
                    k.decal(Proj::Top, &rect(x0 + (c as f32 + 0.5) * size, screen + 0.1 + (row as f32 + 0.5) * size, size * 0.5, size * 0.5), Role::Second, 0);
                }
            }
        }
    }
}

/// A lightning bolt along each side, from high at the front to low at the
/// back: strokes standing on their ends, each joined to the next.
fn lightning(k: &mut Kit) {
    let (front, back) = (k.body.front - 0.3, k.body.back + 0.35);
    // (share of the length, share of the side's height) at each turn, and the width there
    let turns = [(0.0f32, 0.9f32, 0.17f32), (0.42, 0.5, 0.15), (0.3, 0.5, 0.15), (0.74, 0.14, 0.12), (0.6, 0.14, 0.12), (1.0, -0.1, 0.0)];
    let at = |k: &Kit, t: f32, f: f32| {
        let z = front + (back - front) * t;
        let s = k.body_at(z);
        vec2(z, s.y[0] + 0.02 + (s.y[1] - s.y[0] - 0.04) * f)
    };
    for w in turns.windows(2) {
        let ((ta, fa, wa), (tb, fb, wb)) = (w[0], w[1]);
        let (a, b) = (at(k, ta, fa), at(k, tb, fb));
        let shape = vec![a - vec2(0.0, wa * 0.5), b - vec2(0.0, wb * 0.5), b + vec2(0.0, wb * 0.5), a + vec2(0.0, wa * 0.5)];
        k.sides(&shape, Role::Second, 0);
    }
}

/// Racing colours: a broad band along the sides under a thin line, three
/// chevrons on the bonnet, the number on the roof.
fn race_colours(k: &mut Kit) {
    let (front, back) = (k.body.front - 0.05, k.body.back + 0.05);
    k.side_strip(front, back, 0.3, 0.6, Role::Second, 0);
    k.side_strip(front, back, 0.67, 0.73, Role::Fade(150), 0);
    let screen = k.cabin.front;
    let len = front - screen;
    if len > 0.5 {
        for i in 0..3 {
            let apex = screen + len * (0.45 + 0.17 * i as f32);
            let w = k.body_at(apex).w[2] * 0.5;
            // one arm, mirrored
            let arm = vec![vec2(0.0, apex), vec2(0.0, apex - 0.1), vec2(w, apex - 0.1 - w * 0.5), vec2(w, apex - w * 0.5)];
            k.laid(Proj::Top, &arm, Role::Second, 0, true);
        }
    }
    roof_number(k);
}

/// The gradient design: the body colour at the front fading into the
/// second colour toward the back, the lower parts first.
fn fade_paint(mb: &mut MeshBuilder, body: &Loft) {
    let len = (body.front - body.back).max(1.0);
    for v in mb.v.iter_mut().filter(|v| v.mat[2] == PAINT_BODY) {
        let [_, y, z] = v.pos;
        let s = body.at(z);
        let up = ((y - s.y[0]) / (s.y[2] - s.y[0]).max(0.1)).clamp(0.0, 1.6);
        let t = (body.front - z) / len + (0.5 - up) * 0.3;
        let k = smooth((t - 0.2) / 0.6);
        v.color = [(k * 255.0).round() as u8, 0, 0, 255];
        v.mat[2] = PAINT_FADE;
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The bonnet's shape from the livery: an air scoop or a power bulge, laid
/// before the stickers so they follow it. `whole` sees the body alone.
fn bonnet_shell(mb: &mut MeshBuilder, whole: &Raycaster, body: &Loft, cabin: &Loft, livery: &Livery, pal: &Palette) {
    let (front, screen) = (body.front - 0.04, cabin.front);
    let len = front - screen;
    if len < 0.5 {
        return;
    }
    let top = |z: f32| whole.cast(Proj::Top, vec2(0.0, z));
    let paint = pal.mat(Role::Paint);
    match livery.bonnet {
        1 => {
            // an air scoop open to the front, its back sloping into the bonnet
            let z = screen + len * 0.42;
            let Some((p, n)) = top(z) else { return };
            let m = Mat4::from_translation(p) * Mat4::from_rotation_x(n.z.atan2(n.y));
            let (w, h, l) = ((body.at(z).w[2] * 0.62).min(0.52), 0.1, (len * 0.4).min(0.55));
            rbox(mb, &m, vec3(0.0, h * 0.5 - 0.025, 0.0), vec3(w, h, l), 0.03, paint);
            let ramp = m * Mat4::from_translation(vec3(0.0, h - 0.03, -l * 0.5)) * Mat4::from_rotation_x(-0.42);
            rbox(mb, &ramp, vec3(0.0, -0.04, -0.09), vec3(w - 0.02, 0.08, 0.2), 0.03, paint);
            rbox(mb, &m, vec3(0.0, h * 0.5 - 0.008, l * 0.5 + 0.002), vec3(w - 0.07, h - 0.045, 0.012), 0.004, pal.mat(Role::Black));
        }
        3 => {
            // a bulge down the middle, rising from the front and running back
            // to the windscreen
            let (z0, z1) = (screen + 0.05, screen + len * 0.78);
            let steps = 8;
            let stations: Vec<Station> = (0..=steps)
                .filter_map(|i| {
                    let t = i as f32 / steps as f32;
                    let z = z1 + (z0 - z1) * t;
                    let (p, _) = top(z)?;
                    let rise = smooth(t / 0.4) * 0.09;
                    Some(Station { z, y: [p.y - 0.03, p.y + rise * 0.72, p.y + rise], w: [0.34, 0.33, 0.25] })
                })
                .collect();
            if stations.len() == steps + 1 {
                let loft = Loft::new(&stations);
                loft_mesh(mb, &loft, [0.01, 0.06, 0.08], 0.012, &LoftLook { side: paint, top: paint, under: paint, open: None, caps: true, holes: Vec::new(), cut_x: 0.0, cell: 0.01 });
            }
        }
        _ => {}
    }
}

/// A tailpipe: where its tip is and which way it points (car space), its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tip {
    pub at: [f32; 3],
    pub dir: [f32; 3],
    pub r: f32,
}

/// The tailpipes of a car in its livery: its own, or those of the exhaust option.
pub fn tailpipes(spec: &CarSpec, livery: &Livery) -> Vec<Tip> {
    let model = spec.model;
    let back = [0.0, 0.0, -1.0];
    let own = || model.exhaust.iter().map(|&at| Tip { at, dir: back, r: 0.045 }).collect();
    let Some(first) = model.exhaust.first() else { return own() };
    let (y, z) = (first[1], first[2]);
    let body = Loft::new(model.body);
    let w = body.at(z + 0.2).w[0];
    let pipe = |x: f32, r: f32| Tip { at: [x, y, z], dir: back, r };
    match livery.exhaust.min(EXHAUSTS.len() - 1) {
        1 => vec![pipe(w * 0.55, 0.048), pipe(-w * 0.55, 0.048)],
        2 => [0.47f32, 0.63, -0.47, -0.63].iter().map(|&f| pipe(w * f, 0.04)).collect(),
        3 => vec![pipe(if first[0] == 0.0 { 0.0 } else { first[0].signum() * w * 0.42 }, 0.07)],
        4 => {
            // out of the sills, in front of the rear wheels
            let zr = -spec.base.cg_rear + spec.wheel_radius + 0.25;
            let s = body.at(zr);
            [1.0f32, -1.0].iter().map(|&side| Tip { at: [side * (s.w[0].max(s.w[1]) + 0.03), s.y[0] + 0.07, zr], dir: [side, 0.0, 0.0], r: 0.042 }).collect()
        }
        _ => own(),
    }
}

/// The parts of the bonnet option laid over the stickers: louvres or bare carbon.
fn bonnet_parts(k: &mut Kit) {
    let (front, screen) = (k.body.front - 0.04, k.cabin.front);
    let len = front - screen;
    if len < 0.5 {
        return;
    }
    match k.livery.bonnet {
        2 => {
            // rows of slats each side of the middle, over a dark recess
            let (z0, z1) = (screen + len * 0.22, screen + len * 0.55);
            let x = k.body_at((z0 + z1) * 0.5).w[2] * 0.42;
            for side in [1.0f32, -1.0] {
                k.decal(Proj::Top, &rrect(side * x, (z0 + z1) * 0.5, 0.15, (z1 - z0) * 0.5 + 0.03, 0.02), Role::Black, 1);
                let slats = 6;
                for i in 0..slats {
                    let z = z0 + (z1 - z0) * (i as f32 + 0.5) / slats as f32;
                    let Some((p, n)) = k.top_at(side * x, z) else { continue };
                    let m = Mat4::from_translation(p + n * 0.012) * Mat4::from_rotation_x(n.z.atan2(n.y) - 0.55);
                    k.part_at(&m, [0.0, 0.0, 0.0], [0.26, 0.01, 0.045], 0.004, Role::Dark, false);
                }
            }
        }
        4 => {
            let w = k.body_at(screen + len * 0.5).w[2] + 0.12;
            k.decal(Proj::Top, &rect(0.0, screen + len * 0.5 + 0.01, w, len * 0.5 - 0.02), Role::Carbon, 1);
        }
        _ => {}
    }
}

/// The roof option: a scoop, bars, a bar of lamps or bare carbon.
fn roof_parts(k: &mut Kit) {
    let Some((front, back)) = k.roof_span() else { return };
    let half = k.cabin_at((front + back) * 0.5).w[2];
    let peak = k.cabin_at((front + back) * 0.5).y[2] + k.model.roof_crown;
    let at = |k: &Kit, x: f32, z: f32| k.top_at(x, z).map_or(peak, |(p, _)| p.y);
    match k.livery.roof {
        1 => {
            // a scoop at the front of the roof, open to the front
            let z = front - 0.2;
            let y = at(k, 0.0, z);
            k.part([0.0, y + 0.03, z], [0.34, 0.08, 0.32], 0.03, Role::Paint, false);
            k.part([0.0, y + 0.035, z + 0.161], [0.27, 0.045, 0.01], 0.004, Role::Black, false);
        }
        2 => {
            // two bars along the roof on four feet, two bars across
            let x = half - 0.09;
            let (z0, z1) = (front - 0.05, back + 0.05);
            let y = at(k, x, (z0 + z1) * 0.5) + 0.06;
            k.part([x, y, (z0 + z1) * 0.5], [0.035, 0.03, z0 - z1], 0.01, Role::Black, true);
            for z in [z0 - 0.06, z1 + 0.06] {
                let foot = at(k, x, z);
                k.part([x, (foot + y) * 0.5, z], [0.04, y - foot + 0.01, 0.06], 0.01, Role::Dark, true);
            }
            for z in [z0 - (z0 - z1) * 0.3, z1 + (z0 - z1) * 0.3] {
                k.part([0.0, y + 0.012, z], [x * 2.0, 0.025, 0.04], 0.008, Role::Metal, false);
            }
        }
        3 => {
            // a bar of four lamps at the front of the roof
            let z = front - 0.08;
            let y = at(k, 0.0, z) + 0.07;
            k.part([0.0, y, z], [half * 1.7, 0.035, 0.06], 0.012, Role::Dark, false);
            for x in [half * 0.62, -half * 0.62] {
                let foot = at(k, x, z);
                k.part([x, (foot + y) * 0.5, z], [0.04, y - foot, 0.05], 0.01, Role::Dark, false);
            }
            for x in [half * 0.22, half * 0.62] {
                k.spot([x, y + 0.075, z + 0.04], 0.062, 0.09, true);
            }
        }
        4 => {
            k.decal(Proj::Top, &rect(0.0, (front + back) * 0.5, half + 0.1, (front - back) * 0.5 + 0.02), Role::Carbon, 1);
        }
        _ => {}
    }
}

/// The tailpipes of the exhaust option: a flared chrome tip, its dark bore.
fn exhaust_parts(k: &mut Kit) {
    for t in tailpipes(k.spec, &k.livery) {
        let (tip, dir) = (Vec3::from(t.at), Vec3::from(t.dir));
        k.rod((tip - dir * 0.16).to_array(), t.at, t.r * 0.92, t.r, 16, Role::Chrome, false, false);
        k.rod((tip - dir * 0.006).to_array(), (tip - dir * 0.002).to_array(), t.r * 0.8, t.r * 0.8, 16, Role::Under, true, false);
    }
}

impl Kit<'_> {
    /// Two stripes along the whole top, `s0` to `s1` from the middle.
    pub fn top_stripes(&mut self, s0: f32, s1: f32, role: Role) {
        let (f, b) = (self.body.front - 0.03, self.body.back + 0.03);
        let shape = vec![vec2(s0, f), vec2(s1, f), vec2(s1, b), vec2(s0, b)];
        self.laid(Proj::Top, &shape, role, 0, true);
    }

    /// A band along both sides from z0 to z1 (front to back), between two
    /// fractions of the side's height (0 the sill, 1 the shoulder).
    #[allow(clippy::too_many_arguments)]
    pub fn side_strip(&mut self, z0: f32, z1: f32, f0: f32, f1: f32, role: Role, layer: u8) {
        let pieces = ((z0 - z1) / 0.2).ceil().max(1.0) as usize;
        let at = |s: &Station, f: f32| s.y[0] + 0.012 + (s.y[1] - s.y[0] - 0.024) * f;
        for k in 0..pieces {
            let (za, zb) = (z0 - (z0 - z1) * k as f32 / pieces as f32, z0 - (z0 - z1) * (k + 1) as f32 / pieces as f32);
            let (a, b) = (self.body.at(za), self.body.at(zb));
            let shape = vec![vec2(za + 0.002, at(&a, f0)), vec2(za + 0.002, at(&a, f1)), vec2(zb - 0.002, at(&b, f1)), vec2(zb - 0.002, at(&b, f0))];
            self.sides(&shape, role, layer);
        }
    }
}

/// The parts of the livery: bonnet, roof, exhaust, wing and body kit.
fn fit_parts(k: &mut Kit) {
    if !k.own_bonnet() {
        bonnet_parts(k);
    }
    if !k.own_roof() && !k.interior {
        roof_parts(k);
    }
    if !k.own_exhaust() {
        exhaust_parts(k);
    }
    let wing = k.livery.wing;
    if wing >= 2 {
        // on the boot lid, or off the back of the roof when the cabin runs to the tail
        let roof = k.cabin.back < k.body.back + 0.45;
        let (z, y, hw) = if roof {
            let z = k.cabin.back + 0.1;
            let s = k.cabin_at(z);
            (z, s.y[2] + k.model.roof_crown * 0.6, s.w[2] + 0.04)
        } else {
            let z = k.body.back + 0.2;
            let s = k.body_at(z);
            (z, s.y[2] + k.model.crown * 0.4, s.w[2] - 0.02)
        };
        match wing {
            2 => {
                let m = Mat4::from_translation(vec3(0.0, y + 0.02, z)) * Mat4::from_rotation_x(-0.22);
                let depth = if roof { 0.3 } else { 0.18 };
                k.part_at(&m, [0.0, 0.0, -depth * 0.3], [hw * 2.0, 0.028, depth], 0.012, Role::Paint, false);
            }
            _ => {
                let (rise, depth, plane) = match (wing, roof) {
                    (3, false) => (0.3, 0.3, Role::Black),
                    (3, true) => (0.12, 0.3, Role::Black),
                    (_, false) => (0.18, 0.36, Role::Paint),
                    (_, true) => (0.08, 0.4, Role::Paint),
                };
                let span = hw * 2.0 + 0.08;
                // two uprights, the plane tilted up at the front, end plates
                for x in [hw * 0.55, -hw * 0.55] {
                    k.part([x, y + rise * 0.5, z - 0.04], [0.025, rise, 0.12], 0.006, Role::Dark, false);
                }
                let m = Mat4::from_translation(vec3(0.0, y + rise + 0.02, z - 0.06)) * Mat4::from_rotation_x(0.12);
                k.part_at(&m, [0.0, 0.0, 0.0], [span, 0.035, depth], 0.014, plane, false);
                k.part_at(&m, [span * 0.5, 0.03, -0.01], [0.02, 0.15, depth + 0.06], 0.006, Role::Dark, true);
                if wing == 3 {
                    // a gurney flap along the trailing edge
                    k.part_at(&m, [0.0, 0.025, -depth * 0.5 + 0.01], [span - 0.02, 0.03, 0.012], 0.004, Role::Dark, false);
                }
            }
        }
    }
    if k.livery.kit >= 1 {
        let a = k.model.arch;
        let r = k.spec.wheel_radius + a.gap + a.lip;
        let (zf, zr) = (k.spec.base.cg_front - r - 0.02, -k.spec.base.cg_rear + r + 0.02);
        // side skirts between the arches
        let steps = 6;
        for i in 0..steps {
            let (z0, z1) = (zf + (zr - zf) * i as f32 / steps as f32, zf + (zr - zf) * (i + 1) as f32 / steps as f32);
            let s = k.body_at((z0 + z1) * 0.5);
            k.part([s.w[0] + 0.015, s.y[0] + 0.05, (z0 + z1) * 0.5], [0.05, 0.09, (z0 - z1) + 0.004], 0.015, Role::Dark, true);
        }
        // a splitter under the nose, a diffuser with fins under the tail
        let (front, back) = (k.body_at(k.body.front - 0.08), k.body_at(k.body.back + 0.1));
        k.part([0.0, front.y[0] - 0.005, k.body.front - 0.05], [front.w[0] * 1.9, 0.025, 0.22], 0.008, Role::Dark, false);
        k.part([0.0, back.y[0] + 0.02, k.body.back + 0.12], [back.w[0] * 1.5, 0.03, 0.3], 0.008, Role::Dark, false);
        for x in [-0.36f32, -0.12, 0.12, 0.36] {
            k.part([x * back.w[0] * 1.6, back.y[0] - 0.02, k.body.back + 0.1], [0.012, 0.09, 0.26], 0.004, Role::Dark, false);
        }
    }
}

/// Lamp points closer than 12 cm count once.
fn dedup(points: Vec<Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for p in points {
        if out.iter().all(|q| q.distance(p) > 0.12) {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::{specs, BONNETS, DESIGNS, RIM_STYLES, ROOFS, TAILS, TINTS};

    #[test]
    fn wheel_wells_stay_inside_the_body() {
        // where an opening rose above a low bonnet, the well's liner used to
        // reach out to the shoulder, floating in the air beside the bonnet
        for spec in specs().iter() {
            let model = spec.model;
            for kit in 0..3 {
                let livery = Livery { kit, ..Livery::default() };
                let pal = Palette::new(model, 0, &livery);
                let body = Loft::new(model.body);
                let arch = fitted_arch(model, &livery);
                let holes = wheel_holes(spec, &arch);
                let x_in = spec.half_track - spec.wheel_width * 0.5 - 0.04;
                let paint = pal.mat(Role::Paint);
                let mut whole = MeshBuilder::default();
                loft_mesh(&mut whole, &body, model.round, model.crown, &LoftLook { side: paint, top: paint, under: paint, open: None, caps: true, holes: Vec::new(), cut_x: 0.0, cell: 0.01 });
                let rc = Raycaster::new(&whole);
                let mut mb = MeshBuilder::default();
                wheel_arches(&mut mb, &rc, &body, model.round, model.crown, &holes, x_in, &arch, &pal);
                // the liner (the lips and flares sit on the body, a flare
                // overhanging its rounded sill a little)
                let under = pal.mat(Role::Under);
                let liner: Vec<Vec3> = mb.v.iter().filter(|v| v.color == under.color && v.mat == [under.gloss, under.metal, under.lamp, under.coat]).map(|v| Vec3::from(v.pos)).collect();
                assert!(liner.len() > 100, "{}: no wells", spec.name);
                for p in liner {
                    let out = reach(&section_ring(&body.at(p.z), model.round, model.crown), p.y, x_in);
                    assert!(p.x.abs() <= out + 0.012, "{} kit {kit}: the wheel well at {p} sticks out of the body (it reaches {out:.3})", spec.name);
                }
            }
        }
    }

    #[test]
    fn every_car_builds_in_every_livery() {
        for (k, spec) in specs().iter().enumerate() {
            for design in 0..DESIGNS.len() {
                for interior in [false, true] {
                    let livery = Livery {
                        design,
                        rims: design % RIM_STYLES.len(),
                        number: 7 + design as u8,
                        bonnet: design % BONNETS.len(),
                        roof: (design + 2) % ROOFS.len(),
                        exhaust: design % EXHAUSTS.len(),
                        rim_size: design % RIM_SIZES.len(),
                        tint: design % TINTS.len(),
                        tails: design % TAILS.len(),
                        wing: design % 5,
                        kit: design % 3,
                        tyres: design % 4,
                        ..Livery::default()
                    };
                    let m = build_car(spec, k, &livery, interior, design % 2 == 1);
                    assert!(m.body.i.len() > 3000, "{} has too few triangles", spec.name);
                    assert!(m.body.v.iter().all(|v| v.pos.iter().chain(&v.normal).all(|c| c.is_finite())), "{}: bad vertex", spec.name);
                    assert!(m.body.i.iter().all(|&i| (i as usize) < m.body.v.len()));
                    assert!(!m.wheel.i.is_empty());
                    if !interior {
                        assert!(m.heads.len() >= 2 && m.tails.len() >= 2, "{}: lamps {} / {}", spec.name, m.heads.len(), m.tails.len());
                    }
                }
            }
        }
    }

    #[test]
    fn every_rim_style_builds_at_every_size() {
        let spec = &specs()[0];
        let pal = Palette::new(spec.model, 0, &Livery::default());
        let mut counts = Vec::new();
        for rims in 0..RIM_STYLES.len() {
            for size in 0..RIM_SIZES.len() {
                let style = RimStyle::new(spec.model, rims);
                let mut mb = MeshBuilder::default();
                build_wheel(&mut mb, &pal, spec.wheel_radius, spec.wheel_width, style, false, false, 1, rim_share(false, size));
                assert!(mb.v.iter().all(|v| v.pos.iter().chain(&v.normal).all(|c| c.is_finite())), "rims {rims} size {size}");
                // nothing sticks out past the tyre
                let r = mb.v.iter().map(|v| v.pos[1].hypot(v.pos[2])).fold(0.0, f32::max);
                assert!(r < spec.wheel_radius + 0.02, "rims {rims} size {size}: {r}");
                counts.push(mb.i.len());
            }
        }
        // the styles differ (the car's own is one of the others)
        counts.sort();
        counts.dedup();
        assert!(counts.len() >= RIM_STYLES.len() - 1, "{counts:?}");
    }

    #[test]
    fn tailpipes_follow_the_exhaust_option() {
        for spec in specs().iter() {
            let own = tailpipes(spec, &Livery::default());
            assert_eq!(own.len(), spec.model.exhaust.len());
            let counts: Vec<usize> = (0..EXHAUSTS.len()).map(|e| tailpipes(spec, &Livery { exhaust: e, ..Livery::default() }).len()).collect();
            assert_eq!(&counts[1..], &[2, 4, 1, 2], "{}", spec.name);
            for e in 1..EXHAUSTS.len() {
                for t in tailpipes(spec, &Livery { exhaust: e, ..Livery::default() }) {
                    // behind the car, or out of a sill pointing sideways
                    let half = spec.model.half_width();
                    assert!(t.at[2] < -1.5 || (t.dir[0].abs() > 0.9 && t.at[0].abs() > half * 0.8), "{} exhaust {e}: {:?}", spec.name, t);
                    assert!(t.at[1] > 0.1 && t.at[1] < 0.8);
                }
            }
        }
    }

    #[test]
    fn the_gradient_paints_from_body_to_second() {
        let spec = &specs()[3];
        let m = build_car(spec, 0, &Livery { design: 8, ..Livery::default() }, false, true);
        let fades: Vec<(f32, u8)> = m.body.v.iter().filter(|v| v.mat[2] == PAINT_FADE).map(|v| (v.pos[2], v.color[0])).collect();
        assert!(fades.len() > 500);
        assert!(!m.body.v.iter().any(|v| v.mat[2] == PAINT_BODY), "the whole body fades");
        let mean = |front: bool| {
            let pick: Vec<f32> = fades.iter().filter(|(z, _)| if front { *z > 1.2 } else { *z < -1.2 }).map(|(_, k)| *k as f32).collect();
            pick.iter().sum::<f32>() / pick.len().max(1) as f32
        };
        assert!(mean(true) < 60.0 && mean(false) > 190.0, "front {} back {}", mean(true), mean(false));
    }

    #[test]
    fn colours_are_not_in_the_mesh() {
        // two paints and two finishes build the same triangles: the shader colours them
        let spec = &specs()[1];
        let a = build_car(spec, 0, &Livery { body_rgb: crate::cars::pack_rgb((10, 200, 30)), finish: 2, ..Livery::default() }.shape(), false, true);
        let b = build_car(spec, 0, &Livery { finish: 5, ..Livery::default() }.shape(), false, true);
        assert_eq!(a.body.i.len(), b.body.i.len());
        assert!(a.body.v.iter().zip(&b.body.v).all(|(p, q)| p.color == q.color && p.mat == q.mat));
    }

    /// Time to build each car (the garage rebuilds one at each change of look).
    #[test]
    #[ignore]
    fn build_time() {
        for (k, spec) in specs().iter().enumerate() {
            for (interior, far) in [(false, false), (true, false), (false, true)] {
                let t = std::time::Instant::now();
                let m = build_car(spec, k, &Livery { design: 2, number: 7, ..Livery::default() }, interior, far);
                println!("{:14} interior {interior:5} far {far:5}: {:6.1} ms, {} triangles", spec.name, t.elapsed().as_secs_f32() * 1000.0, m.body.i.len() / 3);
            }
        }
    }

    #[test]
    fn stickers_follow_the_surface() {
        let spec = &specs()[0];
        let loft = Loft::new(spec.model.body);
        let mut mb = MeshBuilder::default();
        let m = finish(rgb(1.0, 1.0, 1.0), 0.5, 0.0, 0, 0.0);
        loft_mesh(&mut mb, &loft, spec.model.round, spec.model.crown, &LoftLook { side: m, top: m, under: m, open: None, caps: true, holes: Vec::new(), cut_x: 0.0, cell: 0.01 });
        let rc = Raycaster::new(&mb);
        // from the left side, at the door, the surface is at the body's half width
        let s = loft.at(0.0);
        let (p, n) = rc.cast(Proj::Left, vec2(0.0, (s.y[0] + s.y[1]) * 0.5)).expect("the side is hit");
        assert!((p.x - s.w[0].max(s.w[1])).abs() < 0.06, "side at {}", p.x);
        assert!(n.x > 0.5);
        // from above, the bonnet
        let (p, n) = rc.cast(Proj::Top, vec2(0.0, 1.5)).expect("the bonnet is hit");
        assert!(p.y > 0.4 && n.y > 0.5);
        // nothing beside the car
        assert!(rc.cast(Proj::Left, vec2(0.0, 3.0)).is_none());
    }

    #[test]
    fn the_far_look_is_lighter() {
        for (k, spec) in specs().iter().enumerate() {
            let livery = Livery { number: 7, ..Livery::default() };
            let (fine, coarse) = (build_car(spec, k, &livery, false, false), build_car(spec, k, &livery, false, true));
            assert!(coarse.body.i.len() * 2 < fine.body.i.len(), "{}: {} / {}", spec.name, coarse.body.i.len(), fine.body.i.len());
            assert!(coarse.wheel.i.len() < fine.wheel.i.len());
        }
    }

    #[test]
    fn clipping_keeps_the_inside() {
        let square = rect(0.0, 0.0, 1.0, 1.0);
        let tri = poly(&[(0.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]);
        let piece = clip_convex(&square, &tri);
        assert!(piece.len() >= 4);
        assert!((area(&piece) - 3.5).abs() < 1e-3, "area {}", area(&piece));
        assert_eq!(number_segments(18, 0.0, 0.0, 1.0).len(), 2 + 7);
    }
}
