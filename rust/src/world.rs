//! The 3D world of a map: ground, road, kerbs, guard rails, scenery (baked
//! once into static meshes), the start gantry, and the car models.

use crate::cars::{paint, wheel_layout, CarModel, CarSpec, Livery, Role, Station, LIGHTS, PAINTS, RIM_COLORS};
use crate::gfx::{fog_off, fog_on, rgb, rgba, to3, with_alpha, Batch, Billboards, Fog, Light};
use crate::gpu::{draw_scenery, SceneData, Scenery as GpuScenery};
use crate::maps::{MapSpec, Scenery};
use crate::track::{generate_props, Layout, Prop, PropKind, Rng, Track, TrackPos, CHECKPOINTS};
use macroquad::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Guard rails stand this far outside the road edge.
pub const RAIL_GAP: f32 = 0.8;

/// Scenery is baked in square cells of this size (metres), each skipped out of view.
const CELL: f32 = 150.0;
/// The ground is baked in chunks of this many grid cells a side, the road in
/// chunks of this many segments: each is drawn only when the camera may see it.
pub const GROUND_CHUNK: i32 = 16;
pub const ROAD_CHUNK: usize = 40;
/// Extra half angle (radians) around the view, so nothing pops in at the edges.
pub const VIEW_MARGIN: f32 = 0.12;

/// Something baked and culled as a whole: a sphere around it, its group of
/// the scenery.
struct Chunk {
    center: Vec3,
    radius: f32,
    group: usize,
}

/// Whether a sphere (centre, radius) may be on screen: closer than `reach`
/// and inside the camera's horizontal view (half angle `half_fov` around `look`).
pub fn in_view(cam: Vec3, look: Vec3, half_fov: f32, center: Vec3, radius: f32, reach: f32) -> bool {
    let d = center - cam;
    if d.length() - radius > reach {
        return false;
    }
    let to = vec2(d.x, d.z);
    let flat = to.length();
    if flat <= radius {
        return true;
    }
    let fwd = vec2(look.x, look.z).normalize_or_zero();
    if fwd == Vec2::ZERO {
        return true;
    }
    let angle = (fwd.dot(to) / flat).clamp(-1.0, 1.0).acos();
    angle - (radius / flat).asin() <= half_fov
}

/// Fog end (metres) for each "Distance d'affichage" setting.
pub const VIEW_DISTANCES: [f32; 3] = [320.0, 560.0, 950.0];

pub struct World {
    pub map: &'static MapSpec,
    pub track: Track,
    pub light: Light,
    pub props: Vec<Prop>,
    /// everything baked, until it goes to the graphics card (first draw)
    scene: std::cell::RefCell<Option<SceneData>>,
    gpu: std::cell::OnceCell<GpuScenery>,
    /// groups always drawn: the start line, the grid, the lamp pools, and the
    /// mountains, mesas, skyline and dunes (in the fog)
    always: usize,
    /// ground and road (with its edges and rails) in chunks
    chunks: Vec<Chunk>,
    /// the rest of the scenery by cell
    cells: Vec<Chunk>,
    /// chunks and cells drawn in the last frame, and how many there are (for the i/s line)
    pub drawn: std::cell::Cell<(usize, usize)>,
    /// how far the world shows (fog end, metres)
    pub view: f32,
    /// 0..1, clouds and rain: a greyer sky and thicker fog
    pub overcast: f32,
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
    /// height of the ground under the car, and how the ground tilts it
    /// (pitch > 0 nose down, roll > 0 left side up)
    pub y: f32,
    pub ground_pitch: f32,
    pub ground_roll: f32,
    pub heading: f32,
    pub steer: f32,
    pub roll: f32,
    pub pitch: f32,
    pub wheel_spin: f32,
    pub braking: bool,
    /// seen from the driver's seat: no cabin, an interior with the wheel and the arms
    pub interior: bool,
}

impl World {
    /// `quality` 0..2 scales the amount of small scenery.
    pub fn new(map: &'static MapSpec, layout: Layout, quality: usize) -> World {
        let track = Track::for_map(map, layout);
        let light = Light::from_map(&map.light).hemisphere(map.sky, map.ground.0);
        let density = [0.45, 0.75, 1.0][quality.min(2)];
        let props = generate_props(map, &track, density);
        let mut min = Vec2::splat(f32::MAX);
        let mut max = Vec2::splat(f32::MIN);
        for p in &track.center {
            min = min.min(*p);
            max = max.max(*p);
        }
        let mut world = World {
            map,
            track,
            light,
            props,
            scene: std::cell::RefCell::new(None),
            gpu: std::cell::OnceCell::new(),
            always: 0,
            chunks: Vec::new(),
            cells: Vec::new(),
            drawn: std::cell::Cell::new((0, 0)),
            view: VIEW_DISTANCES[2],
            overcast: 0.0,
            min,
            max,
            lamps: Vec::new(),
            stars: Vec::new(),
        };
        world.build_static();
        world
    }

    fn build_static(&mut self) {
        let map = self.map;
        let track = &self.track;
        let n = track.len();
        let mut rng = Rng(0x5EED_1234);
        let relief = track.relief != 0.0;
        let half = track.width * 0.5;

        // ground: a grid with two tones mixed by smooth noise, and a finer grain,
        // over the hills; baked in square chunks of GROUND_CHUNK cells
        let cell: f32 = if relief { 12.5 } else { 20.0 };
        let (gx, gz) = ((1200.0 / cell) as i32, (1020.0 / cell).ceil() as i32);
        let (g0, g1) = (rgb(map.ground.0), rgb(map.ground.1));
        let tone = |x: f32, z: f32| {
            let k = value_noise(x / 90.0, z / 90.0) * 0.7 + value_noise(x / 23.0 + 50.0, z / 23.0) * 0.3;
            let grain = 0.92 + value_noise(x / 6.0 + 9.0, z / 6.0) * 0.16;
            Color::new((g0.r + (g1.r - g0.r) * k) * grain, (g0.g + (g1.g - g0.g) * k) * grain, (g0.b + (g1.b - g0.b) * k) * grain, 1.0)
        };
        let side = (2 * gx + 1) as usize;
        let heights: Vec<f32> = if relief {
            (0..=2 * gz)
                .flat_map(|iz| (0..=2 * gx).map(move |ix| vec2((ix - gx) as f32 * cell, (iz - gz) as f32 * cell)))
                .map(|p| track.ground_height(p, &track.locate(p)))
                .collect()
        } else {
            vec![0.0; side * (2 * gz + 1) as usize]
        };
        let h = |ix: i32, iz: i32| heights[(iz.clamp(-gz, gz) + gz) as usize * side + (ix.clamp(-gx, gx) + gx) as usize];
        let vertex = |ix: i32, iz: i32| {
            let (x, z) = (ix as f32 * cell, iz as f32 * cell);
            let normal = vec3(h(ix - 1, iz) - h(ix + 1, iz), 2.0 * cell, h(ix, iz - 1) - h(ix, iz + 1)).normalize();
            (vec3(x, h(ix, iz) - 0.05, z), self.light.shade(tone(x, z), normal))
        };
        // the groups always drawn come first (start line, lamp pools, then far
        // scenery), so the chunks after them can be drawn in runs
        let mut data = SceneData::default();
        let mut ground: Vec<(Vec3, f32, Vec<Mesh>)> = Vec::new();
        let mut cz = -gz;
        while cz < gz {
            let mut cx = -gx;
            while cx < gx {
                let mut b = Batch::capture(self.light);
                let (ex, ez) = ((cx + GROUND_CHUNK).min(gx), (cz + GROUND_CHUNK).min(gz));
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for ix in cx..ex {
                    for iz in cz..ez {
                        let v = [vertex(ix, iz), vertex(ix + 1, iz), vertex(ix + 1, iz + 1), vertex(ix, iz + 1)];
                        for (p, _) in &v {
                            lo = lo.min(p.y);
                            hi = hi.max(p.y);
                        }
                        b.quad_colors(v.map(|(p, _)| p), v.map(|(_, c)| c));
                    }
                }
                let (x0, z0, x1, z1) = (cx as f32 * cell, cz as f32 * cell, ex as f32 * cell, ez as f32 * cell);
                let center = vec3((x0 + x1) * 0.5, (lo + hi) * 0.5, (z0 + z1) * 0.5);
                let radius = vec3(x1 - x0, hi - lo, z1 - z0).length() * 0.5;
                ground.push((center, radius, b.into_meshes()));
                cx = ex;
            }
            cz += GROUND_CHUNK;
        }

        // road: lighter dusty edges, a darker band of rubber on the racing
        // line (toward the inside of the corners), a random tint per segment;
        // with its edges and rails, baked in chunks of ROAD_CHUNK segments
        let line = track.racing_line();
        let base = rgb(map.road_color);
        let tints: Vec<f32> = (0..n).map(|_| rng.range(-0.06, 0.06)).collect();
        let shade_at = |i: usize, d: f32| {
            let edge = ((d.abs() - (half - 0.8)) / 0.8).clamp(0.0, 1.0) * 0.08;
            let rubber = (1.0 - (d - line[i]).abs() / 1.4).max(0.0) * 0.14;
            let k = 1.0 + tints[i] + edge - rubber;
            self.light.shade(Color::new(base.r * k, base.g * k, base.b * k, 1.0), Vec3::Y)
        };
        // a point d metres left of the centre at index i, y above the road
        let at = |i: usize, d: f32, y: f32| {
            let p = track.lateral(i, d);
            vec3(p.x, track.height[i % n] + y, p.y)
        };
        let up = |p: Vec2, i: usize, y: f32| vec3(p.x, track.height[i % n] + y, p.y);
        let loose = map.road.loose > 0.5;
        let mut road: Vec<(Vec3, f32, Vec<Mesh>)> = Vec::new();
        let mut start = 0;
        while start < n {
            let end = (start + ROAD_CHUNK).min(n);
            let mut b = Batch::capture(self.light);
            for i in start..end {
                let j = (i + 1) % n;
                let cuts = |idx: usize| [-half, -half + 0.8, line[idx] - 1.4, line[idx], line[idx] + 1.4, half - 0.8, half];
                let (ci, cj) = (cuts(i), cuts(j));
                for k in 0..6 {
                    b.quad_colors(
                        [at(i, ci[k], 0.0), at(j, cj[k], 0.0), at(j, cj[k + 1], 0.0), at(i, ci[k + 1], 0.0)],
                        [shade_at(i, ci[k]), shade_at(j, cj[k]), shade_at(j, cj[k + 1]), shade_at(i, ci[k + 1])],
                    );
                }
                // a repair patch now and then
                if rng.next() < 0.05 {
                    let d = rng.range(-half + 1.0, half - 3.5);
                    let k = if rng.next() < 0.5 { 0.86 } else { 1.07 };
                    let c = self.light.shade(Color::new(base.r * k, base.g * k, base.b * k, 1.0), Vec3::Y);
                    b.quad([at(i, d, 0.004), at(j, d, 0.004), at(j, d + 2.5, 0.004), at(i, d + 2.5, 0.004)], c);
                }
                // on hills: verges from the road edge down into the ditch
                if relief {
                    for sd in [1.0f32, -1.0] {
                        let ground = |idx: usize, d: f32| {
                            let p = track.lateral(idx, sd * d);
                            let tp = TrackPos { index: idx, t: 0.0, offset: sd * d, dist: d };
                            (vec3(p.x, track.ground_height(p, &tp) - 0.02, p.y), self.light.shade(tone(p.x, p.y), Vec3::Y))
                        };
                        let v = [ground(i, half), ground(j, half), ground(j, half + 7.0), ground(i, half + 7.0)];
                        b.quad_colors(v.map(|(p, _)| p), v.map(|(_, c)| c));
                    }
                }

                // edges: kerbs (circuit: in the corners, a white line elsewhere;
                // dirt: berms all along) or painted lines (mountain road)
                if map.barriers {
                    let white = rgb((235, 235, 235));
                    for sd in [1.0f32, -1.0] {
                        let e = |idx: usize, d: f32| at(idx, sd * (half - d), 0.01);
                        b.lit_quad([e(i, 0.3), e(j, 0.3), e(j, 0.5), e(i, 0.5)], white);
                    }
                    // dashed centre line
                    if i % 4 < 2 {
                        b.lit_quad([at(i, -0.1, 0.01), at(j, -0.1, 0.01), at(j, 0.1, 0.01), at(i, 0.1, 0.01)], rgb((240, 210, 60)));
                    }
                } else if loose || track.bend_at(i, 3).abs() > 0.07 {
                    let c = if i % 2 == 0 { map.kerb.0 } else { map.kerb.1 };
                    let w = if loose { 2.2 } else { 1.3 };
                    for left in [true, false] {
                        let e = |idx: usize, d: f32| up(if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) }, idx, 0.012);
                        b.lit_quad([e(i, 0.0), e(j, 0.0), e(j, w), e(i, w)], rgb(c));
                    }
                } else {
                    let white = rgb((228, 228, 228));
                    for left in [true, false] {
                        let e = |idx: usize, d: f32| up(if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) }, idx, 0.01);
                        b.lit_quad([e(i, -0.35), e(j, -0.35), e(j, -0.15), e(i, -0.15)], white);
                    }
                }

                // guard rails: posts every 2 segments, a double rail between
                if map.barriers {
                    let steel = rgb((175, 180, 188));
                    for sd in [1.0f32, -1.0] {
                        let off = sd * (half + RAIL_GAP);
                        for (y0, y1) in [(0.45, 0.62), (0.68, 0.8)] {
                            let (a0, c0, a1, c1) = (at(i, off, y0), at(j, off, y0), at(i, off, y1), at(j, off, y1));
                            b.lit_quad([a0, c0, c1, a1], steel);
                            b.lit_quad([c0, a0, a1, c1], steel);
                        }
                        if i % 2 == 0 {
                            let m = Mat4::from_translation(at(i, off + sd * 0.12, 0.0));
                            b.cube(&m, vec3(0.0, 0.42, 0.0), vec3(0.14, 0.84, 0.14), rgb((90, 92, 98)), false);
                        }
                    }
                }
            }
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for i in start..=end {
                for d in [-half - 8.0, half + 8.0] {
                    let p = at(i, d, 0.0);
                    lo = lo.min(p);
                    hi = hi.max(p + Vec3::Y);
                }
            }
            road.push(((lo + hi) * 0.5, (hi - lo).length() * 0.5, b.into_meshes()));
            start = end;
        }

        let mut b = Batch::capture(self.light);
        // chequered start line
        let (c0, n0, d0) = (track.center[0], track.normal[0], track.dir[0]);
        let cols = (track.width / 1.0).round() as usize;
        let cw = track.width / cols as f32;
        for row in 0..2 {
            for col in 0..cols {
                let p = c0 + n0 * (-track.width * 0.5 + col as f32 * cw) + d0 * (row as f32 * 0.9 - 0.9);
                let c = if (row + col) % 2 == 0 { WHITE } else { Color::new(0.08, 0.08, 0.08, 1.0) };
                b.lit_quad([up(p, 0, 0.02), up(p + n0 * cw, 0, 0.02), up(p + n0 * cw + d0 * 0.9, 0, 0.02), up(p + d0 * 0.9, 0, 0.02)], c);
            }
        }
        // grid boxes behind the line
        for slot in 0..6 {
            let (idx, lane) = grid_slot(track, slot);
            let p = track.lateral(idx, lane);
            let d = track.dir[idx];
            let nm = track.normal[idx];
            let line = Color::new(0.9, 0.9, 0.9, 1.0);
            b.lit_quad([up(p + d * 2.6 - nm * 1.3, idx, 0.015), up(p + d * 2.6 + nm * 1.3, idx, 0.015), up(p + d * 2.3 + nm * 1.3, idx, 0.015), up(p + d * 2.3 - nm * 1.3, idx, 0.015)], line);
        }

        // light pools under the lamps (night)
        for p in &self.props {
            if p.kind == PropKind::Lamp {
                let dir = vec2(p.yaw.sin(), p.yaw.cos());
                let head = p.pos + dir * 2.2;
                self.lamps.push(to3(head, p.y + 8.1));
                if map.night {
                    b.disc(to3(head, p.y + 0.03), 11.0, 18, Color::new(1.0, 0.85, 0.55, 0.32), Color::new(1.0, 0.85, 0.55, 0.0));
                }
            }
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

        data.add_group(b.into_meshes());

        // scenery: the horizon pieces apart, the rest by cell
        let mut far = Batch::capture(self.light);
        let mut by_cell: std::collections::BTreeMap<(i32, i32), Vec<usize>> = std::collections::BTreeMap::new();
        for (k, p) in self.props.iter().enumerate() {
            if p.kind.far() {
                draw_prop(&mut far, p, map);
            } else {
                by_cell.entry(((p.pos.x / CELL).floor() as i32, (p.pos.y / CELL).floor() as i32)).or_default().push(k);
            }
        }
        data.add_group(far.into_meshes());
        self.always = data.groups.len();
        for (center, radius, meshes) in ground.into_iter().chain(road) {
            let group = data.add_group(meshes);
            self.chunks.push(Chunk { center, radius, group });
        }
        for ((cx, cz), list) in by_cell {
            let mut cb = Batch::capture(self.light);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for k in list {
                let p = &self.props[k];
                lo = lo.min(p.y);
                hi = hi.max(p.y + 30.0);
                draw_prop(&mut cb, p, map);
            }
            let center = vec3((cx as f32 + 0.5) * CELL, (lo + hi) * 0.5, (cz as f32 + 0.5) * CELL);
            let group = data.add_group(cb.into_meshes());
            self.cells.push(Chunk { center, radius: vec3(CELL, hi - lo, CELL).length() * 0.5 + 10.0, group });
        }
        self.scene = std::cell::RefCell::new(Some(data));
    }

    /// Size of the baked scenery: vertices and triangles (before it is sent).
    pub fn scene_size(&self) -> (usize, usize) {
        self.scene.borrow().as_ref().map_or((0, 0), |d| (d.vertices.len(), d.indices.len() / 3))
    }

    /// The colour of the sky at the horizon (the fog fades into it).
    pub fn horizon(&self) -> Color {
        let top = self.sky_top();
        let k = if self.map.night { 0.15 } else { 0.45 };
        Color::new(top.r + (1.0 - top.r) * k, top.g + (1.0 - top.g) * k, top.b + (1.0 - top.b) * k, 1.0)
    }

    /// The top of the sky, greyer under clouds.
    fn sky_top(&self) -> Color {
        let top = rgb(self.map.sky);
        let grey = if self.map.night { Color::new(0.08, 0.09, 0.11, 1.0) } else { Color::new(0.45, 0.47, 0.5, 1.0) };
        let k = self.overcast * 0.75;
        Color::new(top.r + (grey.r - top.r) * k, top.g + (grey.g - top.g) * k, top.b + (grey.b - top.b) * k, 1.0)
    }

    pub fn fog(&self) -> Fog {
        let view = self.view * (1.0 - 0.45 * self.overcast);
        let max = if self.map.night { 0.92 } else { 0.8 };
        Fog { color: self.horizon(), start: view * 0.3, end: view, max: max + (0.97 - max) * self.overcast }
    }

    /// Sky: a gradient dome around the camera, drawn first in the 3D pass
    /// (a 2D gradient would fill the depth buffer and hide the world).
    pub fn draw_sky(&self, b: &mut Batch, cam: Vec3) {
        let top = self.sky_top();
        let horizon = self.horizon();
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

    /// Everything that does not move, in the fog (left on for the cars): the
    /// chunks out of view or past the fog are skipped.
    /// Call with the 3D camera set and the batch flushed.
    pub fn draw_static(&self, glows: &mut Billboards, camera: &Camera3D) {
        let cam = camera.position;
        let fog = self.fog();
        let scenery = self.gpu.get_or_init(|| {
            // sent once; the copy in memory is not needed any more
            let data = self.scene.borrow_mut().take().unwrap_or_default();
            GpuScenery::upload(&data)
        });
        let aspect = screen_width() / screen_height().max(1.0);
        let half_fov = ((camera.fovy * 0.5).tan() * aspect).atan() + VIEW_MARGIN;
        let look = camera.target - cam;
        let reach = self.view * 1.25;
        let mut visible = vec![false; self.always + self.chunks.len() + self.cells.len()];
        visible[..self.always].fill(true);
        let mut shown = 0;
        for c in self.chunks.iter().chain(&self.cells) {
            if in_view(cam, look, half_fov, c.center, c.radius, reach) {
                shown += 1;
                visible[c.group] = true;
            }
        }
        draw_scenery(scenery, camera, &fog, |g| visible.get(g).copied().unwrap_or(false));
        // the cars and the rest go on in the fog
        fog_on(&fog, cam);
        self.drawn.set((shown, self.chunks.len() + self.cells.len()));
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

    /// Back to unfogged drawing (glows, particles, HUD). Flush the batch first.
    pub fn end_fog(&self) {
        fog_off();
    }

    /// Start gantry with five red lights; `lights_on` 0..=5, `green` after the start.
    pub fn draw_gantry(&self, b: &mut Batch, lights_on: usize, green: bool) {
        let t = &self.track;
        let m = Mat4::from_translation(to3(t.center[0], t.height[0])) * Mat4::from_rotation_y(t.heading_at(0));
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
            let m = Mat4::from_translation(to3(t.center[i], t.height[i])) * Mat4::from_rotation_y(t.heading_at(i));
            let c = if self.map.night { Color::new(0.3, 0.6, 1.0, 1.0) } else { rgb((230, 230, 235)) };
            for side in [-1.0f32, 1.0] {
                b.cube(&m, vec3(side * half, 2.5, 0.0), vec3(0.3, 5.0, 0.3), c, self.map.night);
            }
        }
    }
}

/// Hash of a lattice point, 0..1.
fn hash01(ix: i32, iz: i32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x8DA6_B343) ^ (iz as u32).wrapping_mul(0xD816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x8EBC_6AF1);
    h ^= h >> 16;
    (h >> 8) as f32 / 16_777_216.0
}

/// Smooth value noise, 0..1, one bump per unit.
pub fn value_noise(x: f32, z: f32) -> f32 {
    let (fx, fz) = (x.floor(), z.floor());
    let (ix, iz) = (fx as i32, fz as i32);
    let (tx, tz) = (x - fx, z - fz);
    let (sx, sz) = (tx * tx * (3.0 - 2.0 * tx), tz * tz * (3.0 - 2.0 * tz));
    let top = hash01(ix, iz) + (hash01(ix + 1, iz) - hash01(ix, iz)) * sx;
    let bottom = hash01(ix, iz + 1) + (hash01(ix + 1, iz + 1) - hash01(ix, iz + 1)) * sx;
    top + (bottom - top) * sz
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
    let m = Mat4::from_translation(to3(p.pos, p.y)) * Mat4::from_rotation_y(p.yaw);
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
        PropKind::Building => {
            // footprint from the yaw, windows from the position
            let h = 40.0 * s;
            let w = 16.0 + (p.yaw * 37.0) % 18.0;
            let d = 16.0 + (p.yaw * 53.0) % 16.0;
            let wall = Color::new(0.13 * t, 0.14 * t, 0.18 * t, 1.0);
            b.cube(&m, vec3(0.0, h * 0.5, 0.0), vec3(w, h, d), wall, false);
            b.cube(&m, vec3(0.0, h + 0.6, 0.0), vec3(w * 0.6, 1.2, d * 0.6), Color::new(0.09, 0.09, 0.11, 1.0), false);
            let mut rng = Rng(((p.pos.x * 13.0) as i32 ^ (p.pos.y * 7.0) as i32) as u32 | 1);
            let warm = Color::new(1.0, 0.82, 0.5, 1.0);
            let cool = Color::new(0.6, 0.8, 1.0, 1.0);
            let floors = ((h - 4.0) / 3.6) as usize;
            // the four faces: (normal, along, half width, half depth)
            for (nx, nz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let (span, out) = if nx != 0.0 { (d, w * 0.5 + 0.05) } else { (w, d * 0.5 + 0.05) };
                let cols = (span / 3.2) as usize;
                for f in 0..floors {
                    for c in 0..cols {
                        if rng.next() > 0.36 {
                            continue;
                        }
                        let col = if rng.next() < 0.75 { warm } else { cool };
                        let u = -span * 0.5 + (c as f32 + 0.5) * span / cols as f32;
                        let y = 3.0 + f as f32 * 3.6;
                        let at = |du: f32, dy: f32| {
                            let local = if nx != 0.0 { vec3(nx * out, y + dy, u + du) } else { vec3(u + du, y + dy, nz * out) };
                            m.transform_point3(local)
                        };
                        b.quad([at(-0.8, 0.0), at(0.8, 0.0), at(0.8, 1.5), at(-0.8, 1.5)], col);
                    }
                }
            }
            if h > 80.0 {
                b.cube(&m, vec3(0.0, h + 1.6, 0.0), vec3(0.8, 0.8, 0.8), Color::new(1.0, 0.15, 0.1, 1.0), true);
            }
        }
        PropKind::TyreStack => {
            for k in 0..4 {
                let c = if k == 3 { Color::new(0.85, 0.85, 0.85, 1.0) } else { Color::new(0.08, 0.08, 0.09, 1.0) };
                b.cylinder(&m, vec3(0.0, k as f32 * 0.24, 0.0), 0.42, 0.42, 0.24, 9, c, true);
            }
        }
        PropKind::Billboard => {
            let pole = rgb((60, 62, 68));
            for x in [-2.6f32, 2.6] {
                b.cube(&m, vec3(x, 1.6, 0.0), vec3(0.18, 3.2, 0.18), pole, false);
            }
            // colour of the board from the tint (0..1)
            let hue = [(230, 60, 50), (40, 120, 230), (250, 190, 40), (60, 190, 110), (200, 70, 200)];
            let (r, g, bl) = hue[((t * 5.0) as usize).min(4)];
            let face = Color::from_rgba(r, g, bl, 255);
            b.cube(&m, vec3(0.0, 3.6, 0.0), vec3(6.4, 2.4, 0.2), Color::new(0.12, 0.12, 0.14, 1.0), false);
            for z in [-0.11f32, 0.11] {
                b.cube(&m, vec3(0.0, 3.6, z), vec3(6.0, 2.0, 0.02), face, map.night);
                b.cube(&m, vec3(-1.2, 3.6, z * 1.1), vec3(2.6, 0.5, 0.02), WHITE, map.night);
            }
        }
        PropKind::BrakeBoard => {
            let post = rgb((90, 92, 98));
            b.cube(&m, vec3(0.0, 0.9, 0.0), vec3(0.12, 1.8, 0.12), post, false);
            b.cube(&m, vec3(0.0, 2.1, 0.0), vec3(1.1, 0.9, 0.08), rgb((240, 240, 240)), false);
            let bars = s as usize;
            for k in 0..bars {
                let x = (k as f32 - (bars as f32 - 1.0) * 0.5) * 0.3;
                b.cube(&m, vec3(x, 2.1, 0.0), vec3(0.14, 0.7, 0.1), Color::new(0.08, 0.08, 0.1, 1.0), false);
            }
        }
        PropKind::Fence => {
            // along local +z, `scale` metres
            let wood_l = Color::new(0.45 * t, 0.32 * t, 0.2 * t, 1.0);
            let posts = (s / 2.5).ceil().max(1.0) as usize;
            for k in 0..=posts {
                b.cube(&m, vec3(0.0, 0.6, k as f32 * s / posts as f32), vec3(0.12, 1.2, 0.12), wood, false);
            }
            for y in [0.5f32, 0.95] {
                b.cube(&m, vec3(0.0, y, s * 0.5), vec3(0.06, 0.1, s), wood_l, false);
            }
        }
        PropKind::Bush => {
            let green = if map.scenery == Scenery::Desert {
                Color::new(0.45 * t, 0.40 * t, 0.24 * t, 1.0)
            } else {
                Color::new(0.12 * t, 0.30 * t, 0.12 * t, 1.0)
            };
            b.cylinder(&m, Vec3::ZERO, 1.1 * s, 0.3 * s, 0.9 * s, 6, green, true);
            b.cylinder(&m, vec3(0.7 * s, 0.0, 0.3 * s), 0.7 * s, 0.2 * s, 0.6 * s, 6, green, true);
        }
        PropKind::Chalet => {
            let (w, d, h) = (6.0 * s, 8.0 * s, 3.2 * s);
            let log = Color::new(0.42 * t, 0.28 * t, 0.17 * t, 1.0);
            b.cube(&m, vec3(0.0, h * 0.5, 0.0), vec3(w, h, d), log, false);
            // the roof: two slopes and the gables
            let roof = Color::new(0.35 * t, 0.12 * t, 0.1 * t, 1.0);
            let ridge = h + w * 0.45;
            let o = 0.5;
            let tp = |v: Vec3| m.transform_point3(v);
            for side in [-1.0f32, 1.0] {
                b.lit_quad([tp(vec3(side * (w * 0.5 + o), h - 0.2, -d * 0.5 - o)), tp(vec3(0.0, ridge, -d * 0.5 - o)), tp(vec3(0.0, ridge, d * 0.5 + o)), tp(vec3(side * (w * 0.5 + o), h - 0.2, d * 0.5 + o))], roof);
                let gable = b.light.shade(log, m.transform_vector3(vec3(0.0, 0.0, side)).normalize());
                b.tri([tp(vec3(-w * 0.5, h, side * d * 0.5)), tp(vec3(w * 0.5, h, side * d * 0.5)), tp(vec3(0.0, ridge - 0.3, side * d * 0.5))], gable);
            }
            b.cube(&m, vec3(w * 0.25, ridge, d * 0.2), vec3(0.6, 1.6, 0.6), rgb((110, 105, 100)), false);
            b.cube(&m, vec3(0.0, 1.1, d * 0.5 + 0.02), vec3(1.0, 2.0, 0.05), Color::new(0.2, 0.13, 0.08, 1.0), false);
        }
        PropKind::Dune => {
            let sand = Color::new(0.86 * t, 0.66 * t, 0.44 * t, 1.0);
            b.cylinder(&(m * Mat4::from_scale(vec3(1.0, 1.0, 0.55))), vec3(0.0, -0.5, 0.0), 45.0 * s, 10.0 * s, 9.0 * s, 10, sand, true);
        }
        PropKind::Pole => {
            let wood_p = Color::new(0.33 * t, 0.24 * t, 0.16 * t, 1.0);
            b.cylinder(&Mat4::from_translation(to3(p.pos, p.y)), Vec3::ZERO, 0.14, 0.11, 8.0, 6, wood_p, false);
            b.cube(&m, vec3(0.0, 7.6, 0.0), vec3(1.6, 0.12, 0.12), wood_p, false);
            if s > 0.0 {
                // two sagging wires to the next pole
                let wire = Color::new(0.08, 0.08, 0.08, 1.0);
                for x in [-0.7f32, 0.7] {
                    let pts: Vec<Vec3> = (0..=6).map(|k| {
                        let u = k as f32 / 6.0;
                        m.transform_point3(vec3(x, 7.7 - 4.0 * u * (1.0 - u) * 0.9, u * s))
                    }).collect();
                    for k in 0..6 {
                        b.quad([pts[k], pts[k + 1], pts[k + 1] + Vec3::Y * 0.05, pts[k] + Vec3::Y * 0.05], wire);
                    }
                }
            }
        }
        PropKind::WaterTower => {
            let steel = rgb((150, 140, 125));
            for (x, z) in [(-2.0f32, -2.0f32), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
                b.cube(&m, vec3(x, 5.0, z), vec3(0.25, 10.0, 0.25), steel, false);
            }
            b.cylinder(&m, vec3(0.0, 10.0, 0.0), 3.2, 3.2, 4.5, 12, rgb((175, 165, 150)), true);
            b.cylinder(&m, vec3(0.0, 14.5, 0.0), 3.4, 0.3, 1.6, 12, rgb((120, 70, 50)), false);
        }
    }
}

/// The colours a livery gives: body, secondary, headlights.
struct Palette {
    body: Color,
    second: Color,
    head: Color,
}

impl Palette {
    fn new(paint_index: usize, livery: &Livery) -> Palette {
        let (pr, pg, pb) = paint(paint_index);
        let body = Color::from_rgba(pr, pg, pb, 255);
        let second = if livery.paint2 == 0 {
            // a lighter or darker shade of the paint, so it always shows
            let lum = body.r * 0.3 + body.g * 0.55 + body.b * 0.15;
            if lum > 0.55 { Color::new(0.1, 0.1, 0.12, 1.0) } else { Color::new(0.95, 0.95, 0.95, 1.0) }
        } else {
            let (r, g, b) = PAINTS[(livery.paint2 - 1) % PAINTS.len()];
            Color::from_rgba(r, g, b, 255)
        };
        let (r, g, b) = LIGHTS[livery.lights % LIGHTS.len()].1;
        Palette { body, second, head: Color::from_rgba(r, g, b, 255) }
    }
}

fn role_color(role: Role, pal: &Palette, braking: bool, night: bool) -> (Color, bool) {
    match role {
        Role::Paint => (pal.body, false),
        Role::Dark => (Color::new(0.09, 0.09, 0.11, 1.0), false),
        Role::Glass => (Color::new(0.12, 0.17, 0.24, 1.0), false),
        Role::Chrome => (Color::new(0.80, 0.82, 0.86, 1.0), false),
        Role::Stripe => (pal.second, false),
        // the lamp's colour, a little paler by day
        Role::Head => {
            let h = pal.head;
            if night { (h, true) } else { (Color::new(0.35 + 0.6 * h.r, 0.35 + 0.6 * h.g, 0.35 + 0.6 * h.b, 1.0), false) }
        }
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
/// Colours of a lofted shape: sides below and above the shoulder, the top
/// where it is flat or steep (a windscreen), the end caps and the underside.
struct LoftStyle {
    lower: Color,
    upper: Color,
    flat: Color,
    steep: Color,
    cap: Option<Color>,
    under: Option<Color>,
    /// stripes on the flat parts of the top: offsets from the middle, colour
    stripes: Option<((f32, f32), Color)>,
    /// a band along the lower sides, from one fraction of their height to another
    band: Option<((f32, f32), Color)>,
    /// no top between these two z (front, back): the cabin seen from inside
    open: Option<(f32, f32)>,
}

/// Normal of a quad from its diagonals, turned to the side of `hint`.
fn face_normal(p: [Vec3; 4], hint: Vec3) -> Vec3 {
    let n = (p[2] - p[0]).cross(p[3] - p[1]).normalize_or_zero();
    if n == Vec3::ZERO {
        hint
    } else if n.dot(hint) < 0.0 {
        -n
    } else {
        n
    }
}

/// Smooth along the length unless the surface folds there.
fn blend(a: Vec3, b: Vec3) -> Vec3 {
    if a.dot(b) > 0.85 {
        (a + b).normalize_or_zero()
    } else {
        b
    }
}

/// A surface lofted through cross-sections (front to back), mirrored left and
/// right: smooth along the car, creased at the sill, the shoulder and the top edge.
fn loft(b: &mut Batch, m: &Mat4, st: &[Station], style: &LoftStyle) {
    let n = st.len();
    if n < 2 {
        return;
    }
    let light = b.light;
    let p = |k: usize, j: usize, side: f32| vec3(side * st[k].w[j], st[k].y[j], st[k].z);
    let lit = |c: Color, nrm: Vec3| light.shade(c, m.transform_vector3(nrm).normalize_or_zero());
    let tp = |v: Vec3| m.transform_point3(v);
    // face normals on the left side (x > 0), per segment: lower, upper, top, under
    let hints = [vec3(1.0, 0.0, 0.0), vec3(1.0, 1.0, 0.0), Vec3::Y, Vec3::NEG_Y];
    let mut normals = vec![[Vec3::ZERO; 4]; n - 1];
    for k in 0..n - 1 {
        let quads = [
            [p(k, 0, 1.0), p(k + 1, 0, 1.0), p(k + 1, 1, 1.0), p(k, 1, 1.0)],
            [p(k, 1, 1.0), p(k + 1, 1, 1.0), p(k + 1, 2, 1.0), p(k, 2, 1.0)],
            [p(k, 2, 1.0), p(k, 2, -1.0), p(k + 1, 2, -1.0), p(k + 1, 2, 1.0)],
            [p(k, 0, 1.0), p(k, 0, -1.0), p(k + 1, 0, -1.0), p(k + 1, 0, 1.0)],
        ];
        for t in 0..4 {
            normals[k][t] = face_normal(quads[t], hints[t]);
        }
    }
    let mirror = |v: Vec3| vec3(-v.x, v.y, v.z);
    for k in 0..n - 1 {
        // corner normals: blended with the segment before (front corners) and after (back corners)
        let front = |t: usize| if k > 0 { blend(normals[k - 1][t], normals[k][t]) } else { normals[k][t] };
        let back = |t: usize| if k + 2 < n { blend(normals[k + 1][t], normals[k][t]) } else { normals[k][t] };
        for side in [1.0f32, -1.0] {
            let fix = |v: Vec3| if side > 0.0 { v } else { mirror(v) };
            for (t, c, j0) in [(0usize, style.lower, 0usize), (1, style.upper, 1)] {
                let (nf, nb) = (fix(front(t)), fix(back(t)));
                // the lower side in up to three pieces when it carries a band
                let pieces: Vec<(f32, f32, Color)> = match style.band {
                    Some(((f0, f1), bc)) if t == 0 => vec![(0.0, f0, c), (f0, f1, bc), (f1, 1.0, c)],
                    _ => vec![(0.0, 1.0, c)],
                };
                for (u0, u1, pc) in pieces {
                    let at = |kk: usize, u: f32| p(kk, j0, side).lerp(p(kk, j0 + 1, side), u);
                    b.quad_colors([tp(at(k, u0)), tp(at(k + 1, u0)), tp(at(k + 1, u1)), tp(at(k, u1))], [lit(pc, nf), lit(pc, nb), lit(pc, nb), lit(pc, nf)]);
                }
            }
        }
        if let Some(u) = style.under {
            let cu = lit(u, Vec3::NEG_Y);
            b.quad([tp(p(k, 0, 1.0)), tp(p(k, 0, -1.0)), tp(p(k + 1, 0, -1.0)), tp(p(k + 1, 0, 1.0))], cu);
        }
        // the top, in strips across when it carries stripes
        let mid_z = (st[k].z + st[k + 1].z) * 0.5;
        if style.open.is_some_and(|(front, back)| mid_z < front && mid_z > back) {
            continue;
        }
        let steep = (st[k + 1].y[2] - st[k].y[2]).abs() > (st[k].z - st[k + 1].z) * 0.35;
        let c = if steep { style.steep } else { style.flat };
        let (nf, nb) = (front(2), back(2));
        let mut cuts: Vec<(f32, Color)> = Vec::new();
        match style.stripes {
            Some(((s0, s1), sc)) if !steep => {
                for x in [s1, s0, -s0, -s1] {
                    cuts.push((x, Color::new(0.0, 0.0, 0.0, 0.0)));
                }
                // colours of the strips from the left edge: paint, stripe, paint, stripe, paint
                let colours = [c, sc, c, sc, c];
                let mut edges = vec![None];
                edges.extend(cuts.iter().map(|(x, _)| Some(*x)));
                edges.push(None);
                for i in 0..5 {
                    let xa = |s: &Station| edges[i].unwrap_or(s.w[2]);
                    let xb = |s: &Station| edges[i + 1].unwrap_or(-s.w[2]);
                    let (a, z) = (&st[k], &st[k + 1]);
                    let cc = colours[i];
                    b.quad_colors(
                        [
                            tp(vec3(xa(a), a.y[2], a.z)),
                            tp(vec3(xb(a), a.y[2], a.z)),
                            tp(vec3(xb(z), z.y[2], z.z)),
                            tp(vec3(xa(z), z.y[2], z.z)),
                        ],
                        [lit(cc, nf), lit(cc, nf), lit(cc, nb), lit(cc, nb)],
                    );
                }
            }
            _ => b.quad_colors(
                [tp(p(k, 2, 1.0)), tp(p(k, 2, -1.0)), tp(p(k + 1, 2, -1.0)), tp(p(k + 1, 2, 1.0))],
                [lit(c, nf), lit(c, nf), lit(c, nb), lit(c, nb)],
            ),
        }
    }
    // the ends
    if let Some(c) = style.cap {
        for (k, dir) in [(0usize, 1.0f32), (n - 1, -1.0)] {
            if st[k].y[2] - st[k].y[0] < 0.02 {
                continue;
            }
            let ring = [p(k, 2, 1.0), p(k, 1, 1.0), p(k, 0, 1.0), p(k, 0, -1.0), p(k, 1, -1.0), p(k, 2, -1.0)];
            let mid = ring.iter().copied().sum::<Vec3>() / 6.0;
            let col = lit(c, vec3(0.0, 0.0, dir));
            for i in 0..6 {
                b.tri([tp(mid), tp(ring[i]), tp(ring[(i + 1) % 6])], col);
            }
        }
    }
}

/// A thin band on a lofted side at `z` (a door cut, a pillar), between two of its points.
fn side_band(b: &mut Batch, m: &Mat4, s: &Station, j0: usize, j1: usize, half: f32, out: f32, c: Color) {
    for side in [1.0f32, -1.0] {
        let at = |j: usize, dz: f32| m.transform_point3(vec3(side * (s.w[j] + out), s.y[j], s.z + dz));
        b.quad([at(j0, -half), at(j0, half), at(j1, half), at(j1, -half)], c);
    }
}

/// The dark wheel well on the body side, and the lip around it.
fn draw_arch(b: &mut Batch, m: &Mat4, model: &CarModel, wheel: Vec3, r: f32, lip: Color) {
    let s = model.body_at(wheel.z);
    let side = wheel.x.signum();
    let x = side * (s.w[0].max(s.w[1]) + 0.01);
    let big = r + 0.07;
    let start = ((s.y[0] - wheel.y) / big).clamp(-1.0, 1.0).asin();
    let steps = 12;
    let at = |rad: f32, a: f32| m.transform_point3(vec3(x, wheel.y + rad * a.sin(), wheel.z + rad * a.cos()));
    let center = m.transform_point3(vec3(x, wheel.y, wheel.z));
    let well = Color::new(0.025, 0.025, 0.03, 1.0);
    let (lw, lip_x) = (model.lip.1, x + side * 0.004);
    let lip_at = |rad: f32, a: f32| m.transform_point3(vec3(lip_x, wheel.y + rad * a.sin(), wheel.z + rad * a.cos()));
    let lip_lit = b.light.shade(lip, m.transform_vector3(vec3(side, 0.25, 0.0)).normalize());
    for i in 0..steps {
        let a0 = start + (PI - 2.0 * start) * i as f32 / steps as f32;
        let a1 = start + (PI - 2.0 * start) * (i + 1) as f32 / steps as f32;
        b.tri([center, at(big, a0), at(big, a1)], well);
        b.quad([lip_at(big, a0), lip_at(big, a1), lip_at(big + lw, a1), lip_at(big + lw, a0)], lip_lit);
    }
    b.tri([center, at(big, PI - start), at(big, start)], well);
}

/// One wheel: tyre, a dark rim well, spokes, hub, and the brake calliper (it
/// does not turn: `hub` has the steering but not the spin). Local y is the
/// axle; `outer` is the sign of y on the outer face.
#[allow(clippy::too_many_arguments)]
fn draw_wheel(b: &mut Batch, m: &Mat4, hub: &Mat4, r: f32, ww: f32, outer: f32, rim_style: RimStyle, rim: Color, caliper: bool) {
    let tyre = Color::new(0.07, 0.07, 0.08, 1.0);
    b.cylinder(m, vec3(0.0, -ww * 0.5, 0.0), r, r, ww, 14, tyre, true);
    // a slab from d0 to d1 outside the tyre face
    let face = outer * ww * 0.5;
    let slab = |d0: f32, d1: f32| (face + outer * d0).min(face + outer * d1);
    let rr = r * 0.68;
    b.cylinder(m, vec3(0.0, slab(0.0, 0.006), 0.0), rr, rr, 0.006, 12, Color::new(0.05, 0.05, 0.06, 1.0), true);
    b.cylinder(m, vec3(0.0, slab(-0.01, 0.012), 0.0), rr + 0.015, rr + 0.015, 0.022, 14, rim, false);
    if caliper && !rim_style.dish {
        let c = Color::new(0.75, 0.1, 0.08, 1.0);
        b.cube(hub, vec3(rr * 0.55, face + outer * 0.003, -rr * 0.42), vec3(0.11, 0.012, 0.15), c, false);
    }
    if rim_style.dish {
        // a solid gravel wheel: a flat face with a ring of small dark holes
        b.cylinder(m, vec3(0.0, slab(0.004, 0.012), 0.0), rr, rr, 0.008, 14, rim, true);
        for k in 0..6 {
            let ms = *m * Mat4::from_rotation_y(k as f32 / 6.0 * TAU);
            b.cube(&ms, vec3(0.0, face + outer * 0.014, rr * 0.62), vec3(0.05, 0.004, 0.07), Color::new(0.04, 0.04, 0.05, 1.0), false);
        }
    } else {
        let width = if rim_style.spokes > 7 { 0.035 } else { 0.06 };
        for k in 0..rim_style.spokes {
            let a = k as f32 / rim_style.spokes as f32 * TAU;
            let ms = *m * Mat4::from_rotation_y(a);
            b.cube(&ms, vec3(0.0, face + outer * 0.012, rr * 0.5), vec3(width, 0.014, rr * 0.92), rim, false);
        }
    }
    b.cylinder(m, vec3(0.0, slab(0.0, 0.03), 0.0), 0.06, 0.05, 0.03, 8, rim, true);
}

/// How the rims are drawn: spokes, or a solid face.
#[derive(Clone, Copy)]
struct RimStyle {
    spokes: usize,
    dish: bool,
}

impl RimStyle {
    fn new(model: &CarModel, rims: usize) -> RimStyle {
        match rims {
            1 => RimStyle { spokes: 5, dish: false },
            2 => RimStyle { spokes: 10, dish: false },
            3 => RimStyle { spokes: 0, dish: true },
            _ => RimStyle { spokes: model.spokes, dish: model.dish },
        }
    }
}

/// The car on the ground, leaning with it.
fn base_matrix(pose: &CarPose) -> Mat4 {
    Mat4::from_translation(to3(pose.pos, pose.y)) * Mat4::from_rotation_y(pose.heading) * Mat4::from_rotation_x(pose.ground_pitch) * Mat4::from_rotation_z(pose.ground_roll)
}

/// The body's frame: the base, rolled and pitched around a pivot at axle height.
pub fn body_matrix(spec: &CarSpec, pose: &CarPose) -> Mat4 {
    let pivot = spec.wheel_radius + 0.15;
    base_matrix(pose) * Mat4::from_translation(vec3(0.0, pivot, 0.0)) * Mat4::from_rotation_z(pose.roll) * Mat4::from_rotation_x(pose.pitch) * Mat4::from_translation(vec3(0.0, -pivot, 0.0))
}

/// The driver's cockpit, in car space: eyes, steering wheel centre, seat side.
pub struct Cockpit {
    pub eye: Vec3,
    pub wheel: Vec3,
    /// windscreen: bottom and top corners (z, y, half width)
    screen: [(f32, f32, f32); 2],
    /// height of the window sills, half width of the cabin there
    sill: (f32, f32),
}

impl Cockpit {
    pub fn of(spec: &CarSpec) -> Cockpit {
        let m = spec.model;
        let (c0, c1) = (m.cabin[0], m.cabin[1]);
        let roof = m.cabin.iter().map(|s| s.y[2]).fold(0.0, f32::max);
        // left-hand drive: the seat on the left (+x)
        let seat = (c1.w[1] * 0.46).max(0.3);
        let eye = vec3(seat, roof - 0.2, c1.z - 0.55);
        let wheel = vec3(seat, eye.y - 0.4, eye.z + 0.62);
        Cockpit { eye, wheel, screen: [(c0.z, c0.y[2], c0.w[2]), (c1.z, c1.y[2], c1.w[2])], sill: (c1.y[0], c1.w[0]) }
    }
}

/// A rod from `a` to `c` (a tube of the cage, a pillar, an arm), square in section.
fn limb(b: &mut Batch, m: &Mat4, a: Vec3, c: Vec3, thick: f32, col: Color) {
    let d = c - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let z = d / len;
    let up = if z.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    let frame = *m * Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), ((a + c) * 0.5).extend(1.0));
    b.cube(&frame, Vec3::ZERO, vec3(thick, thick, len), col, false);
}

/// Steering wheel turns per radian of front wheel angle.
const WHEEL_RATIO: f32 = 5.0;

/// The inside of the cabin as the driver sees it: dashboard, pillars, roof,
/// a roll cage, the steering wheel turning with the front wheels, and the
/// driver's arms and gloves on it.
fn draw_interior(b: &mut Batch, body: &Mat4, spec: &CarSpec, pal: &Palette, steer: f32) {
    let k = Cockpit::of(spec);
    let [(z0, y0, w0), (z1, y1, w1)] = k.screen;
    let (ys, ws) = k.sill;
    let trim = Color::new(0.13, 0.13, 0.15, 1.0);
    let dash_c = Color::new(0.2, 0.2, 0.22, 1.0);
    let cage = Color::new(0.62, 0.64, 0.68, 1.0);
    // dashboard under the windscreen, a binnacle and two dials before the driver
    let dz = z0 - 0.04;
    b.cube(body, vec3(0.0, y0 - 0.12, dz - 0.25), vec3(2.0 * w0, 0.3, 0.5), dash_c, false);
    b.cube(body, vec3(k.wheel.x, y0 + 0.07, dz - 0.42), vec3(0.42, 0.1, 0.18), Color::new(0.05, 0.05, 0.06, 1.0), false);
    for dx in [-0.09f32, 0.09] {
        b.cube(body, vec3(k.wheel.x + dx, y0 + 0.07, dz - 0.512), vec3(0.1, 0.07, 0.004), Color::new(0.2, 0.21, 0.23, 1.0), true);
        b.cube(body, vec3(k.wheel.x + dx + 0.02, y0 + 0.08, dz - 0.515), vec3(0.04, 0.006, 0.004), Color::new(1.0, 0.45, 0.1, 1.0), true);
    }
    // pillars, header, roof lining, window sills, inner mirror
    for side in [1.0f32, -1.0] {
        limb(b, body, vec3(side * w0, y0, z0), vec3(side * w1, y1, z1), 0.08, trim);
        limb(b, body, vec3(side * (ws - 0.02), ys, z0), vec3(side * (ws - 0.02), ys, k.eye.z - 0.9), 0.07, trim);
        // the cage: a bar along each pillar and a door bar
        limb(b, body, vec3(side * (w0 - 0.07), y0 - 0.05, z0 - 0.1), vec3(side * (w1 - 0.06), y1 - 0.06, z1 - 0.06), 0.045, cage);
        limb(b, body, vec3(side * (ws - 0.1), ys - 0.25, z0 - 0.2), vec3(side * (ws - 0.1), ys - 0.02, k.eye.z - 0.6), 0.045, cage);
    }
    limb(b, body, vec3(w1, y1, z1), vec3(-w1, y1, z1), 0.06, trim);
    limb(b, body, vec3(w1 - 0.06, y1 - 0.04, z1 - 0.1), vec3(-(w1 - 0.06), y1 - 0.04, z1 - 0.1), 0.04, cage);
    let lining = Color::new(0.22, 0.22, 0.24, 1.0);
    let roof = |x: f32, z: f32| body.transform_point3(vec3(x, y1 - 0.01, z));
    b.quad([roof(w1, z1), roof(-w1, z1), roof(-w1, z1 - 1.6), roof(w1, z1 - 1.6)], b.light.shade(lining, body.transform_vector3(Vec3::NEG_Y).normalize()));
    b.cube(body, vec3(0.0, y1 - 0.08, z1 - 0.05), vec3(0.2, 0.055, 0.02), Color::new(0.05, 0.05, 0.06, 1.0), false);
    b.cube(body, vec3(0.0, y1 - 0.08, z1 - 0.062), vec3(0.18, 0.04, 0.004), Color::new(0.45, 0.5, 0.58, 1.0), true);
    // steering wheel, tilted back to the driver; it turns with the front wheels
    let tilt = 0.5;
    let wheel_frame = |angle: f32| *body * Mat4::from_translation(k.wheel) * Mat4::from_rotation_x(-tilt) * Mat4::from_rotation_z(angle);
    let turn = -steer * WHEEL_RATIO;
    let wm = wheel_frame(turn);
    let r = 0.17;
    let grip = Color::new(0.06, 0.06, 0.07, 1.0);
    let n = 22;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let seg = wm * Mat4::from_rotation_z(a) * Mat4::from_translation(vec3(r, 0.0, 0.0));
        b.cube(&seg, Vec3::ZERO, vec3(0.032, TAU * r / n as f32 * 1.15, 0.036), grip, false);
    }
    for a in [0.0f32, PI, -FRAC_PI_2] {
        let spoke = wm * Mat4::from_rotation_z(a) * Mat4::from_translation(vec3(r * 0.5, 0.0, 0.0));
        b.cube(&spoke, Vec3::ZERO, vec3(r, 0.04, 0.02), Color::new(0.3, 0.3, 0.33, 1.0), false);
    }
    b.cube(&wm, vec3(0.0, 0.0, 0.01), vec3(0.09, 0.09, 0.04), Color::new(0.1, 0.1, 0.11, 1.0), false);
    // the yellow mark at the top shows where straight ahead is
    b.cube(&wm, vec3(0.0, r, -0.005), vec3(0.03, 0.04, 0.04), Color::new(1.0, 0.8, 0.1, 1.0), false);
    // steering column into the dashboard
    let col_end = vec3(k.wheel.x, y0 - 0.1, dz - 0.35);
    limb(b, body, k.wheel + vec3(0.0, -0.02, 0.03), col_end, 0.06, dash_c);
    // arms: hands at ten to two, following the wheel up to a quarter turn
    let hands = wheel_frame(turn.clamp(-1.5, 1.5));
    let suit = Color::new(0.15 + pal.body.r * 0.45, 0.15 + pal.body.g * 0.45, 0.15 + pal.body.b * 0.45, 1.0);
    let glove = Color::new(0.08, 0.08, 0.09, 1.0);
    for side in [1.0f32, -1.0] {
        let a = FRAC_PI_2 + side * 1.0;
        let hand_l = vec3(r * a.cos(), r * a.sin(), -0.03);
        let hand = body.inverse().transform_point3(hands.transform_point3(hand_l));
        let shoulder = k.eye + vec3(side * 0.2, -0.3, -0.15);
        let elbow = (shoulder + hand) * 0.5 + vec3(side * 0.1, -0.12, 0.0);
        limb(b, body, shoulder, elbow, 0.09, suit);
        limb(b, body, elbow, hand, 0.07, suit);
        b.cube(&(hands * Mat4::from_translation(hand_l)), Vec3::ZERO, vec3(0.07, 0.09, 0.07), glove, false);
    }
}

pub fn draw_car(b: &mut Batch, glows: Option<&mut Billboards>, spec: &CarSpec, paint_index: usize, livery: &Livery, pose: &CarPose, night: bool) {
    let model = spec.model;
    // the car stands on the ground and leans with it; local x is left, z forward
    let base = base_matrix(pose);
    let f = vec2(pose.heading.sin(), pose.heading.cos());
    let half_len = model.half_length() + 0.1;
    let half_w = model.half_width() + 0.14;
    let local = |x: f32, y: f32, z: f32| base.transform_point3(vec3(x, y, z));

    // contact shadow
    b.quad([local(half_w, 0.04, half_len), local(-half_w, 0.04, half_len), local(-half_w, 0.04, -half_len), local(half_w, 0.04, -half_len)], Color::new(0.0, 0.0, 0.0, 0.38));

    let pal = Palette::new(paint_index, livery);
    // headlight beams on the road
    if night {
        let beam = |a: f32| Color::new(pal.head.r, pal.head.g, pal.head.b, a);
        for side in [-1.0f32, 1.0] {
            let x = side * 3.6;
            b.tri_colors([local(side * 0.6, 0.035, half_len), local(x + 5.5, 0.035, half_len + 26.0), local(x - 5.5, 0.035, half_len + 26.0)], [beam(0.30), beam(0.0), beam(0.0)]);
        }
    }

    let colour = |role: Role| role_color(role, &pal, pose.braking, night).0;
    let rim = match RIM_COLORS[livery.rim_color % RIM_COLORS.len()] {
        (_, Some((r, g, b))) => Color::from_rgba(r, g, b, 255),
        _ if livery.rim_color == RIM_COLORS.len() - 1 => pal.body,
        _ => colour(model.rim),
    };
    let rim_style = RimStyle::new(model, livery.rims);

    // wheels (they do not roll with the body)
    let r = spec.wheel_radius;
    for (i, w) in wheel_layout(spec).iter().enumerate() {
        let steer = if i < 2 { pose.steer } else { 0.0 };
        let hub = base * Mat4::from_translation(*w) * Mat4::from_rotation_y(steer) * Mat4::from_rotation_z(FRAC_PI_2);
        let m = base * Mat4::from_translation(*w) * Mat4::from_rotation_y(steer) * Mat4::from_rotation_x(pose.wheel_spin) * Mat4::from_rotation_z(FRAC_PI_2);
        // Rz(90°) maps local +y to model -x: the outer face of a left wheel is at -y
        let outer = if w.x > 0.0 { -1.0 } else { 1.0 };
        draw_wheel(b, &m, &hub, r, spec.wheel_width, outer, rim_style, rim, model.caliper);
    }

    // body, rolled and pitched around a pivot at axle height
    let body = body_matrix(spec, pose);
    let paint_c = colour(Role::Paint);
    let glass = colour(Role::Glass);
    let dark = colour(Role::Dark);
    for w in wheel_layout(spec) {
        draw_arch(b, &body, model, w, r, colour(model.lip.0));
    }
    // the design: where the secondary paint goes (stripes, roof, a band along the sides)
    let second = colour(Role::Stripe);
    let own = model.stripes.map(|s| (s, second));
    let wide = Some((model.stripes.map_or((0.1, 0.28), |s| s), second));
    let open = pose.interior.then(|| (model.cabin[0].z + 0.05, model.cabin[model.cabin.len() - 1].z));
    let (stripes, roof, band) = match livery.design {
        1 => (None, paint_c, None),
        2 => (wide, paint_c, None),
        3 => (None, second, Some(((0.0, 0.3), second))),
        4 => (wide, second, Some(((0.38, 0.68), second))),
        _ => (own, paint_c, None),
    };
    loft(b, &body, model.body, &LoftStyle { lower: paint_c, upper: paint_c, flat: paint_c, steep: paint_c, cap: Some(paint_c), under: Some(dark), stripes, band, open });
    let roof_stripes = if livery.design >= 3 { None } else { stripes };
    if pose.interior {
        draw_interior(b, &body, spec, &pal, pose.steer);
    } else {
        loft(b, &body, model.cabin, &LoftStyle { lower: glass, upper: roof, flat: roof, steep: glass, cap: Some(glass), under: None, stripes: roof_stripes, band: None, open: None });
    }
    let seam = Color::new(0.04, 0.04, 0.05, 1.0);
    for &z in model.seams {
        side_band(b, &body, &model.body_at(z), 0, 1, 0.006, 0.004, seam);
    }
    let pillar_c = if model.pillar == Role::Paint { roof } else { colour(model.pillar) };
    let pillar = b.light.shade(pillar_c, body.transform_vector3(Vec3::Y).normalize());
    // from the driver's seat, no cabin and nothing on the roof
    let roof_line = model.cabin[0].y[2] + 0.25;
    for &z in model.pillars.iter().filter(|_| !pose.interior) {
        side_band(b, &body, &model.cabin_at(z), 0, 1, 0.05, 0.006, pillar);
    }
    for mb in model.details.iter().filter(|d| !pose.interior || d.center[1] < roof_line) {
        let (c, glow) = role_color(mb.role, &pal, pose.braking, night);
        b.cube(&body, Vec3::from(mb.center), Vec3::from(mb.size), c, glow);
    }
    if let Some((c, sr)) = model.spare {
        let m = body * Mat4::from_translation(Vec3::from(c)) * Mat4::from_rotation_x(FRAC_PI_2);
        // Rx(90°) maps local +y to model +z: the outer face looks back, at -y
        draw_wheel(b, &m, &m, sr, 0.24, -1.0, rim_style, rim, false);
    }

    if let Some(g) = glows {
        for mb in model.details {
            let center = body.transform_point3(Vec3::from(mb.center));
            match mb.role {
                Role::Head if night => g.push(center + to3(f, 0.0) * 0.2, 2.2, Color::new(pal.head.r, pal.head.g, pal.head.b, 0.85)),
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
