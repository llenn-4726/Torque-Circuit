//! The 3D world of a map: ground, road, kerbs, guard rails, scenery (baked
//! once into static meshes), the start gantry, and the car models.
//! Port twin: ../csharp/World.cs.

use crate::cars::{paint, wheel_layout, CarSpec, Role};
use crate::gfx::{rgb, rgba, to3, with_alpha, Batch, Billboards, Light};
use crate::maps::{MapSpec, Scenery};
use crate::track::{generate_props, Prop, PropKind, Rng, Track, CHECKPOINTS};
use macroquad::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Guard rails stand this far outside the road edge.
pub const RAIL_GAP: f32 = 0.8;

pub struct World {
    pub map: &'static MapSpec,
    pub track: Track,
    pub light: Light,
    pub props: Vec<Prop>,
    static_meshes: Vec<Mesh>,
    /// world bounds of the track, for the minimap
    pub min: Vec2,
    pub max: Vec2,
    /// lamp heads (glow sprites at night)
    lamps: Vec<Vec3>,
    stars: Vec<(Vec3, f32)>,
}

/// Where and how to draw one car.
#[derive(Clone, Copy, Default)]
pub struct CarPose {
    pub pos: Vec2,
    pub heading: f32,
    pub steer: f32,
    pub roll: f32,
    pub pitch: f32,
    pub wheel_spin: f32,
    pub braking: bool,
}

impl World {
    /// `quality` 0..2 scales the amount of small scenery.
    pub fn new(map: &'static MapSpec, quality: usize) -> World {
        let track = Track::new(&map.shape, map.width);
        let light = Light::from_map(&map.light);
        let density = [0.45, 0.75, 1.0][quality.min(2)];
        let props = generate_props(map, &track, density);
        let mut min = Vec2::splat(f32::MAX);
        let mut max = Vec2::splat(f32::MIN);
        for p in &track.center {
            min = min.min(*p);
            max = max.max(*p);
        }
        let mut world = World { map, track, light, props, static_meshes: Vec::new(), min, max, lamps: Vec::new(), stars: Vec::new() };
        world.build_static();
        world
    }

    fn build_static(&mut self) {
        let map = self.map;
        let track = &self.track;
        let n = track.len();
        let mut b = Batch::capture(self.light);
        let mut rng = Rng(0x5EED_1234);

        // ground: big tiles in two tones
        let tile = 60.0;
        for ix in -20..20 {
            for iz in -17..17 {
                let (x0, z0) = (ix as f32 * tile, iz as f32 * tile);
                let c = if (ix + iz) % 2 == 0 { map.ground.0 } else { map.ground.1 };
                let y = -0.05;
                b.lit_quad([vec3(x0, y, z0), vec3(x0 + tile, y, z0), vec3(x0 + tile, y, z0 + tile), vec3(x0, y, z0 + tile)], rgb(c));
            }
        }

        // road, with a slight random tint per segment
        for i in 0..n {
            let j = (i + 1) % n;
            let k = rng.range(-0.06, 0.06);
            let base = rgb(map.road_color);
            let c = Color::new(base.r * (1.0 + k), base.g * (1.0 + k), base.b * (1.0 + k), 1.0);
            b.lit_quad(
                [to3(track.right_edge(i, 0.0), 0.0), to3(track.right_edge(j, 0.0), 0.0), to3(track.left_edge(j, 0.0), 0.0), to3(track.left_edge(i, 0.0), 0.0)],
                c,
            );
        }

        // edges: kerbs (circuit, canyon berms) or painted lines (mountain road)
        for i in 0..n {
            let j = (i + 1) % n;
            if map.barriers {
                let white = rgb((235, 235, 235));
                for side in [1.0f32, -1.0] {
                    let e = |idx: usize, d: f32| track.lateral(idx, side * (track.width * 0.5 - d));
                    b.lit_quad([to3(e(i, 0.3), 0.01), to3(e(j, 0.3), 0.01), to3(e(j, 0.5), 0.01), to3(e(i, 0.5), 0.01)], white);
                }
                // dashed centre line
                if i % 4 < 2 {
                    let c = |idx: usize, d: f32| track.lateral(idx, d);
                    b.lit_quad([to3(c(i, -0.1), 0.01), to3(c(j, -0.1), 0.01), to3(c(j, 0.1), 0.01), to3(c(i, 0.1), 0.01)], rgb((240, 210, 60)));
                }
            } else {
                let c = if i % 2 == 0 { map.kerb.0 } else { map.kerb.1 };
                let w = if map.scenery == Scenery::Desert { 2.2 } else { 1.3 };
                for left in [true, false] {
                    let e = |idx: usize, d: f32| if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) };
                    b.lit_quad([to3(e(i, 0.0), 0.012), to3(e(j, 0.0), 0.012), to3(e(j, w), 0.012), to3(e(i, w), 0.012)], rgb(c));
                }
            }
        }

        // chequered start line
        let (c0, n0, d0) = (track.center[0], track.normal[0], track.dir[0]);
        let cols = (track.width / 1.0).round() as usize;
        let cw = track.width / cols as f32;
        for row in 0..2 {
            for col in 0..cols {
                let p = c0 + n0 * (-track.width * 0.5 + col as f32 * cw) + d0 * (row as f32 * 0.9 - 0.9);
                let c = if (row + col) % 2 == 0 { WHITE } else { Color::new(0.08, 0.08, 0.08, 1.0) };
                b.lit_quad([to3(p, 0.02), to3(p + n0 * cw, 0.02), to3(p + n0 * cw + d0 * 0.9, 0.02), to3(p + d0 * 0.9, 0.02)], c);
            }
        }
        // grid boxes behind the line
        for slot in 0..6 {
            let (idx, lane) = grid_slot(track, slot);
            let p = track.lateral(idx, lane);
            let d = track.dir[idx];
            let nm = track.normal[idx];
            let line = Color::new(0.9, 0.9, 0.9, 1.0);
            b.lit_quad([to3(p + d * 2.6 - nm * 1.3, 0.015), to3(p + d * 2.6 + nm * 1.3, 0.015), to3(p + d * 2.3 + nm * 1.3, 0.015), to3(p + d * 2.3 - nm * 1.3, 0.015)], line);
        }

        // guard rails: posts every 2 segments, a double rail between
        if map.barriers {
            let steel = rgb((175, 180, 188));
            for side in [1.0f32, -1.0] {
                let off = side * (track.width * 0.5 + RAIL_GAP);
                for i in 0..n {
                    let j = (i + 1) % n;
                    let (a, c) = (track.lateral(i, off), track.lateral(j, off));
                    for (y0, y1) in [(0.45, 0.62), (0.68, 0.8)] {
                        b.lit_quad([to3(a, y0), to3(c, y0), to3(c, y1), to3(a, y1)], steel);
                        b.lit_quad([to3(c, y0), to3(a, y0), to3(a, y1), to3(c, y1)], steel);
                    }
                    if i % 2 == 0 {
                        let m = Mat4::from_translation(to3(track.lateral(i, off + side * 0.12), 0.0));
                        b.cube(&m, vec3(0.0, 0.42, 0.0), vec3(0.14, 0.84, 0.14), rgb((90, 92, 98)), false);
                    }
                }
            }
        }

        // light pools under the lamps (night)
        for p in &self.props {
            if p.kind == PropKind::Lamp {
                let dir = vec2(p.yaw.sin(), p.yaw.cos());
                let head = p.pos + dir * 2.2;
                self.lamps.push(to3(head, 8.1));
                if map.night {
                    b.disc(to3(head, 0.03), 11.0, 18, Color::new(1.0, 0.85, 0.55, 0.32), Color::new(1.0, 0.85, 0.55, 0.0));
                }
            }
        }

        // scenery
        for p in &self.props {
            draw_prop(&mut b, p, map);
        }

        // stars
        if map.night {
            for _ in 0..500 {
                let a = rng.range(0.0, TAU);
                let el = rng.range(0.08, 1.3);
                let r = 1800.0;
                self.stars.push((vec3(a.sin() * el.cos() * r, el.sin() * r, a.cos() * el.cos() * r), rng.range(2.0, 6.0)));
            }
        }

        self.static_meshes = b.into_meshes();
    }

    /// Sky: a gradient dome around the camera, drawn first in the 3D pass
    /// (a 2D gradient would fill the depth buffer and hide the world).
    pub fn draw_sky(&self, b: &mut Batch, cam: Vec3) {
        let top = rgb(self.map.sky);
        let k = if self.map.night { 0.15 } else { 0.45 };
        let horizon = Color::new(top.r + (1.0 - top.r) * k, top.g + (1.0 - top.g) * k, top.b + (1.0 - top.b) * k, 1.0);
        clear_background(horizon);
        // rings: (radius, height, colour)
        let rings = [(2400.0, -300.0, horizon), (2400.0, 250.0, horizon), (1900.0, 1100.0, top), (0.0, 1700.0, top)];
        let sides = 24;
        for r in 0..rings.len() - 1 {
            let (r0, y0, c0) = rings[r];
            let (r1, y1, c1) = rings[r + 1];
            for i in 0..sides {
                let a0 = i as f32 / sides as f32 * TAU;
                let a1 = (i + 1) as f32 / sides as f32 * TAU;
                let p = |rad: f32, y: f32, a: f32| vec3(cam.x + a.sin() * rad, cam.y + y, cam.z + a.cos() * rad);
                b.tri_colors([p(r0, y0, a0), p(r0, y0, a1), p(r1, y1, a1)], [c0, c0, c1]);
                if r1 > 0.0 {
                    b.tri_colors([p(r0, y0, a0), p(r1, y1, a1), p(r1, y1, a0)], [c0, c1, c1]);
                }
            }
        }
        b.flush();
    }

    /// Everything that does not move. Call with the 3D camera set.
    pub fn draw_static(&self, glows: &mut Billboards, cam: Vec3) {
        for m in &self.static_meshes {
            draw_mesh(m);
        }
        if self.map.night {
            for (p, s) in &self.stars {
                glows.push(*p + vec3(cam.x, 0.0, cam.z), *s, Color::new(1.0, 1.0, 1.0, 0.8));
            }
            for l in &self.lamps {
                if l.distance_squared(cam) < 500.0 * 500.0 {
                    glows.push(*l, 3.2, Color::new(1.0, 0.9, 0.65, 0.9));
                }
            }
        }
    }

    /// Start gantry with five red lights; `lights_on` 0..=5, `green` after the start.
    pub fn draw_gantry(&self, b: &mut Batch, lights_on: usize, green: bool) {
        let t = &self.track;
        let m = Mat4::from_translation(to3(t.center[0], 0.0)) * Mat4::from_rotation_y(t.heading_at(0));
        let half = t.width * 0.5 + 2.0;
        let frame = rgb((55, 56, 62));
        for side in [-1.0f32, 1.0] {
            b.cube(&m, vec3(side * half, 3.6, 0.0), vec3(0.6, 7.2, 0.6), frame, false);
        }
        b.cube(&m, vec3(0.0, 6.8, 0.0), vec3(half * 2.0 + 0.6, 1.2, 0.6), Color::new(0.12, 0.12, 0.14, 1.0), false);
        for k in 0..5 {
            let x = (k as f32 - 2.0) * 1.1;
            let c = if green {
                Color::new(0.2, 1.0, 0.3, 1.0)
            } else if k < lights_on {
                Color::new(1.0, 0.12, 0.08, 1.0)
            } else {
                Color::new(0.2, 0.05, 0.05, 1.0)
            };
            b.cube(&m, vec3(x, 6.8, -0.32), vec3(0.7, 0.7, 0.05), c, true);
        }
        // checkpoint banners: thin arches at every sector, faint
        for cp in 1..CHECKPOINTS {
            let i = t.checkpoint_index(cp);
            let m = Mat4::from_translation(to3(t.center[i], 0.0)) * Mat4::from_rotation_y(t.heading_at(i));
            let c = if self.map.night { Color::new(0.3, 0.6, 1.0, 1.0) } else { rgb((230, 230, 235)) };
            for side in [-1.0f32, 1.0] {
                b.cube(&m, vec3(side * half, 2.5, 0.0), vec3(0.3, 5.0, 0.3), c, self.map.night);
            }
        }
    }
}

/// Grid slot `slot` (0 = pole): track index and lateral offset.
pub fn grid_slot(track: &Track, slot: usize) -> (usize, f32) {
    let n = track.len();
    let seg = track.length / n as f32;
    let row = slot / 2;
    let back = ((8.0 + row as f32 * 8.0 + (slot % 2) as f32 * 4.0) / seg).round() as usize;
    let lane = if slot % 2 == 0 { track.width * 0.22 } else { -track.width * 0.22 };
    ((n - back) % n, lane)
}

fn draw_prop(b: &mut Batch, p: &Prop, map: &MapSpec) {
    let m = Mat4::from_translation(to3(p.pos, 0.0)) * Mat4::from_rotation_y(p.yaw);
    let s = p.scale;
    let t = p.tint;
    let wood = Color::new(0.38 * t, 0.26 * t, 0.16 * t, 1.0);
    match p.kind {
        PropKind::Pine => {
            let h = 9.0 * s;
            b.cylinder(&m, Vec3::ZERO, 0.3, 0.22, h * 0.35, 5, wood, false);
            let snowy = map.scenery == Scenery::Mountain;
            for k in 0..3 {
                let kf = k as f32;
                let green = if snowy {
                    Color::new(0.10 * t, (0.30 + kf * 0.04) * t, 0.20 * t, 1.0)
                } else {
                    Color::new(0.08 * t, (0.26 + kf * 0.04) * t, 0.14 * t, 1.0)
                };
                b.cylinder(&m, vec3(0.0, h * (0.2 + kf * 0.22), 0.0), 2.4 * s * (1.0 - kf * 0.25), 0.0, h * 0.42, 7, green, true);
            }
        }
        PropKind::Tree => {
            let h = 8.0 * s;
            b.cylinder(&m, Vec3::ZERO, 0.32, 0.25, h * 0.45, 5, wood, false);
            let green = Color::new(0.16 * t, 0.36 * t, 0.16 * t, 1.0);
            b.cube(&m, vec3(0.0, h * 0.62, 0.0), vec3(4.4 * s, h * 0.42, 4.4 * s), green, false);
            b.cube(&m, vec3(0.0, h * 0.88, 0.0), vec3(2.8 * s, h * 0.2, 2.8 * s), green, false);
        }
        PropKind::Lamp => {
            let pole = rgb((70, 72, 80));
            b.cylinder(&m, Vec3::ZERO, 0.14, 0.1, 8.2, 6, pole, false);
            b.cube(&m, vec3(0.0, 8.2, 1.1), vec3(0.14, 0.14, 2.3), pole, false);
            let head = if map.night { Color::new(1.0, 0.92, 0.7, 1.0) } else { rgb((200, 200, 190)) };
            b.cube(&m, vec3(0.0, 8.05, 2.2), vec3(0.5, 0.18, 0.8), head, map.night);
        }
        PropKind::Cone => {
            let orange = Color::new(1.0, 0.45, 0.05, 1.0);
            b.cube(&m, vec3(0.0, 0.03, 0.0), vec3(0.5, 0.06, 0.5), orange, false);
            b.cylinder(&m, vec3(0.0, 0.06, 0.0), 0.2, 0.04, 0.65, 7, orange, false);
            b.cylinder(&m, vec3(0.0, 0.3, 0.0), 0.14, 0.11, 0.12, 7, WHITE, false);
        }
        PropKind::Rock => {
            let c = if map.scenery == Scenery::Desert {
                Color::new(0.62 * t, 0.38 * t, 0.26 * t, 1.0)
            } else {
                Color::new(0.48 * t, 0.47 * t, 0.46 * t, 1.0)
            };
            b.cylinder(&m, Vec3::ZERO, 1.3 * s, 0.6 * s, 1.3 * s, 5, c, true);
        }
        PropKind::Cactus => {
            let green = Color::new(0.25 * t, 0.50 * t, 0.25 * t, 1.0);
            let h = 3.6 * s;
            b.cylinder(&m, Vec3::ZERO, 0.32, 0.28, h, 7, green, true);
            b.cube(&m, vec3(0.6, h * 0.45, 0.0), vec3(0.9, 0.36, 0.36), green, false);
            b.cube(&m, vec3(0.95, h * 0.6, 0.0), vec3(0.32, h * 0.35, 0.32), green, false);
            b.cube(&m, vec3(-0.5, h * 0.6, 0.0), vec3(0.7, 0.32, 0.32), green, false);
            b.cube(&m, vec3(-0.8, h * 0.72, 0.0), vec3(0.3, h * 0.28, 0.3), green, false);
        }
        PropKind::Peak => {
            let rock = Color::new(0.42 * t, 0.44 * t, 0.5 * t, 1.0);
            let (r, h) = (210.0 * s, 260.0 * s);
            b.cylinder(&m, vec3(0.0, -1.0, 0.0), r, 0.0, h, 9, rock, false);
            b.cylinder(&m, vec3(0.0, h * 0.68 - 1.0, 0.0), r * 0.33, 0.0, h * 0.33, 9, rgb((240, 244, 250)), false);
        }
        PropKind::Mesa => {
            let red = Color::new(0.70 * t, 0.36 * t, 0.22 * t, 1.0);
            let (r, h) = (110.0 * s, 85.0 * s);
            b.cylinder(&m, vec3(0.0, -1.0, 0.0), r, r * 0.82, h * 0.6, 8, red, false);
            let band = Color::new(0.82 * t, 0.5 * t, 0.32 * t, 1.0);
            b.cylinder(&m, vec3(0.0, h * 0.6 - 1.0, 0.0), r * 0.82, r * 0.72, h * 0.4, 8, band, true);
        }
        PropKind::Grandstand => {
            // local +z runs along the track, the road is on local +x
            let concrete = rgb((150, 150, 158));
            let mut crowd = Rng(0xFA25);
            for row in 0..6 {
                let x = -1.0 - row as f32 * 1.6;
                let y = 0.6 + row as f32 * 1.0;
                b.cube(&m, vec3(x, y * 0.5, 0.0), vec3(1.6, y, 40.0), concrete, false);
                for k in 0..26 {
                    let z = -19.0 + k as f32 * 1.5 + crowd.range(-0.3, 0.3);
                    let c = Color::new(crowd.range(0.2, 1.0), crowd.range(0.2, 1.0), crowd.range(0.2, 1.0), 1.0);
                    b.cube(&m, vec3(x, y + 0.35, z), vec3(0.5, 0.7, 0.5), c, false);
                }
            }
            b.cube(&m, vec3(-5.0, 9.5, 0.0), vec3(11.0, 0.4, 42.0), rgb((200, 40, 40)), false);
            for z in [-20.0f32, 0.0, 20.0] {
                b.cube(&m, vec3(-10.0, 5.0, z), vec3(0.4, 10.0, 0.4), concrete, false);
            }
        }
    }
}

fn role_color(role: Role, body: Color, braking: bool, night: bool) -> (Color, bool) {
    match role {
        Role::Paint => (body, false),
        Role::Dark => (Color::new(0.09, 0.09, 0.11, 1.0), false),
        Role::Glass => (Color::new(0.12, 0.17, 0.24, 1.0), false),
        Role::Chrome => (Color::new(0.80, 0.82, 0.86, 1.0), false),
        // a lighter or darker shade of the paint, so it always shows
        Role::Stripe => {
            let lum = body.r * 0.3 + body.g * 0.55 + body.b * 0.15;
            if lum > 0.55 { (Color::new(0.1, 0.1, 0.12, 1.0), false) } else { (Color::new(0.95, 0.95, 0.95, 1.0), false) }
        }
        Role::Head => (if night { Color::new(1.0, 0.97, 0.85, 1.0) } else { Color::new(0.95, 0.93, 0.85, 1.0) }, night),
        Role::Tail => {
            if braking {
                (Color::new(1.0, 0.1, 0.1, 1.0), true)
            } else if night {
                (Color::new(0.75, 0.05, 0.05, 1.0), true)
            } else {
                (Color::new(0.5, 0.06, 0.06, 1.0), false)
            }
        }
    }
}

/// Draws a car model with its paint, wheels, shadow and (at night) headlights.
pub fn draw_car(b: &mut Batch, glows: Option<&mut Billboards>, spec: &CarSpec, paint_index: usize, pose: &CarPose, night: bool) {
    let base = Mat4::from_translation(to3(pose.pos, 0.0)) * Mat4::from_rotation_y(pose.heading);
    let f = vec2(pose.heading.sin(), pose.heading.cos());
    let l = vec2(pose.heading.cos(), -pose.heading.sin());
    let half_len = spec.model[0].size[2] * 0.5 + 0.1;
    let half_w = spec.model[0].size[0] * 0.5 + 0.12;

    // contact shadow
    let p = pose.pos;
    b.quad(
        [to3(p + f * half_len + l * half_w, 0.04), to3(p + f * half_len - l * half_w, 0.04), to3(p - f * half_len - l * half_w, 0.04), to3(p - f * half_len + l * half_w, 0.04)],
        Color::new(0.0, 0.0, 0.0, 0.38),
    );

    // headlight beams on the road
    if night {
        for side in [-1.0f32, 1.0] {
            let o = p + f * half_len + l * side * 0.6;
            let a = o + f * 26.0 + l * side * 3.0 + l * 5.5;
            let c = o + f * 26.0 + l * side * 3.0 - l * 5.5;
            b.tri_colors([to3(o, 0.035), to3(a, 0.035), to3(c, 0.035)], [Color::new(1.0, 0.95, 0.8, 0.30), Color::new(1.0, 0.95, 0.8, 0.0), Color::new(1.0, 0.95, 0.8, 0.0)]);
        }
    }

    // wheels (they do not roll with the body)
    let tyre = Color::new(0.07, 0.07, 0.08, 1.0);
    let rim = Color::new(0.78, 0.8, 0.84, 1.0);
    let r = spec.wheel_radius;
    for (i, w) in wheel_layout(spec).iter().enumerate() {
        let steer = if i < 2 { pose.steer } else { 0.0 };
        let m = base * Mat4::from_translation(*w) * Mat4::from_rotation_y(steer) * Mat4::from_rotation_x(pose.wheel_spin) * Mat4::from_rotation_z(FRAC_PI_2);
        let ww = spec.wheel_width;
        b.cylinder(&m, vec3(0.0, -ww * 0.5, 0.0), r, r, ww, 10, tyre, true);
        // Rz(90°) maps local +y to model -x: the outer face of a left wheel is at -y
        let outer = if w.x > 0.0 { -ww * 0.5 - 0.01 } else { ww * 0.5 + 0.01 };
        b.cube(&m, vec3(0.0, outer, 0.0), vec3(r * 1.25, 0.02, 0.09), rim, false);
        b.cube(&m, vec3(0.0, outer, 0.0), vec3(0.09, 0.02, r * 1.25), rim, false);
    }

    // body, rolled and pitched around a pivot at axle height
    let pivot = r + 0.15;
    let body = base * Mat4::from_translation(vec3(0.0, pivot, 0.0)) * Mat4::from_rotation_z(pose.roll) * Mat4::from_rotation_x(pose.pitch) * Mat4::from_translation(vec3(0.0, -pivot, 0.0));
    let (pr, pg, pb) = paint(paint_index);
    let body_color = Color::from_rgba(pr, pg, pb, 255);
    for mb in spec.model {
        let (c, glow) = role_color(mb.role, body_color, pose.braking, night);
        b.cube(&body, Vec3::from(mb.center), Vec3::from(mb.size), c, glow);
    }

    if let Some(g) = glows {
        for mb in spec.model {
            let center = body.transform_point3(Vec3::from(mb.center));
            match mb.role {
                Role::Head if night => g.push(center + to3(f, 0.0) * 0.2, 2.2, Color::new(1.0, 0.96, 0.85, 0.85)),
                Role::Tail if night || pose.braking => g.push(center - to3(f, 0.0) * 0.2, if pose.braking { 1.6 } else { 0.9 }, Color::new(1.0, 0.1, 0.08, 0.8)),
                _ => {}
            }
        }
    }
}

/// Colour helpers re-exported for the HUD and menus.
pub fn map_accent(map: &MapSpec) -> Color {
    match map.scenery {
        Scenery::NightCity => Color::new(0.35, 0.6, 1.0, 1.0),
        Scenery::Mountain => Color::new(0.4, 0.85, 0.5, 1.0),
        Scenery::Desert => Color::new(1.0, 0.6, 0.3, 1.0),
    }
}

pub fn dust_color(map: &MapSpec, off_road: bool) -> Color {
    let (c, a) = if off_road { map.off_dust } else { map.smoke };
    with_alpha(rgba(c, 1.0), a)
}
