//! The 3D world of a map: ground, road, kerbs, guard rails, scenery (baked
//! once into static meshes), the start gantry, and the car models.

use crate::carmesh::{build_car, paints};
use crate::cars::{body_rgb, wheel_layout, CarSpec, Livery, CAMBERS, HEIGHTS, LIGHTS, NEONS};
use crate::gfx::{fog_off, fog_on, rgb, rgba, to3, with_alpha, Batch, Billboards, Fog, Light};
use crate::gpu::{draw_scenery, CarDraw, Env, GpuMesh, Lamps, SceneData, Scenery as GpuScenery};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use crate::maps::{MapSpec, Scenery};
use crate::track::{generate_props, smoothstep, Layout, Prop, PropKind, Rng, Track, TrackPos, CHECKPOINTS};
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
    /// groups always drawn: the start line, the grid, and the mountains,
    /// mesas, skyline and dunes (in the fog)
    always: usize,
    /// see-through ground marks (the lamp pools), drawn last, over the road
    overlay: Option<usize>,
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
    /// the needles of the dials seen from the seat: revs (1 at the red line)
    /// and speed (1 at the end of the dial)
    pub dials: (f32, f32),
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
            overlay: None,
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

        // ground: a grid with two tones mixed by smooth noise over the hills
        // (no grain finer than the grid: it would only speckle); baked in
        // square chunks of GROUND_CHUNK cells
        let cell: f32 = if relief { 12.5 } else { 20.0 };
        // the ground reaches 350 m past the road, 1200 x 1020 m at least
        let reach = track.center.iter().fold(vec2(1200.0, 1020.0), |r, c| r.max(c.abs() + 350.0));
        let (gx, gz) = ((reach.x / cell) as i32, (reach.y / cell).ceil() as i32);
        let (g0, g1) = (rgb(map.ground.0), rgb(map.ground.1));
        let tone = |x: f32, z: f32| {
            let k = value_noise(x / 90.0, z / 90.0) * 0.7 + value_noise(x / 40.0 + 50.0, z / 40.0) * 0.3;
            mix(g0, g1, k)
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
        // line (toward the inside of the corners), a tint changing slowly
        // along it (no stripes); with its edges and rails, baked in chunks of
        // ROAD_CHUNK segments
        let line = track.racing_line();
        let base = rgb(map.road_color);
        // smooth noise along the road, every `period` metres: round a circuit
        // it is read on a circle, so it closes without a seam
        let along = |i: usize, period: f32, seed: f32| {
            if track.open {
                value_noise(i as f32 * track.length / n as f32 / period, seed)
            } else {
                let (sa, ca) = (i as f32 / n as f32 * TAU).sin_cos();
                let r = track.length / TAU / period;
                value_noise(ca * r + seed, sa * r + seed)
            }
        };
        let tints: Vec<f32> = (0..n).map(|i| (along(i, 40.0, 7.3) - 0.5) * 0.12).collect();
        let gravel: Vec<f32> = (0..n).map(|i| along(i, 14.0, 31.0)).collect();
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
        let segs = track.segments();
        let docks = map.scenery == Scenery::Docks;
        let mut start = 0;
        while start < segs {
            let end = (start + ROAD_CHUNK).min(segs);
            let mut b = Batch::capture(self.light);
            for i in start..end {
                let j = track.next(i);
                let cuts = |idx: usize| [-half, -half + 0.8, line[idx] - 1.4, line[idx], line[idx] + 1.4, half - 0.8, half];
                let (ci, cj) = (cuts(i), cuts(j));
                for k in 0..6 {
                    b.quad_colors(
                        [at(i, ci[k], 0.0), at(j, cj[k], 0.0), at(j, cj[k + 1], 0.0), at(i, ci[k + 1], 0.0)],
                        [shade_at(i, ci[k]), shade_at(j, cj[k]), shade_at(j, cj[k + 1]), shade_at(i, ci[k + 1])],
                    );
                }
                // a repair patch now and then, on tarmac only: on snow or dirt
                // it showed as a hard-edged square (the dice are thrown anyway,
                // so the rest of the road stays as it was)
                if rng.next() < 0.05 {
                    let d = rng.range(-half + 1.0, half - 3.5);
                    let k = if rng.next() < 0.5 { 0.86 } else { 1.07 };
                    if map.road.loose < 0.1 {
                        let c = self.light.shade(Color::new(base.r * k, base.g * k, base.b * k, 1.0), Vec3::Y);
                        b.quad([at(i, d, 0.004), at(j, d, 0.004), at(j, d + 2.5, 0.004), at(i, d + 2.5, 0.004)], c);
                    }
                }
                // on hills: verges from the road edge down into the ditch, lit
                // like the ground they run into
                if relief {
                    for sd in [1.0f32, -1.0] {
                        let ground = |idx: usize, d: f32| {
                            let p = track.lateral(idx, sd * d);
                            let tp = TrackPos { index: idx, t: 0.0, offset: sd * d, dist: d };
                            let at = |q: Vec2| track.ground_height(q, &track.locate_near(q, idx));
                            let normal = vec3(at(p - vec2(cell, 0.0)) - at(p + vec2(cell, 0.0)), 2.0 * cell, at(p - vec2(0.0, cell)) - at(p + vec2(0.0, cell))).normalize_or(Vec3::Y);
                            (vec3(p.x, track.ground_height(p, &tp) - 0.02, p.y), self.light.shade(tone(p.x, p.y), normal))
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
                } else if loose {
                    // gravel pushed to the sides, its colour drifting along the road
                    let c = |idx: usize| self.light.shade(mix(rgb(map.kerb.0), rgb(map.kerb.1), gravel[idx]), Vec3::Y);
                    for left in [true, false] {
                        let e = |idx: usize, d: f32| up(if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) }, idx, 0.012);
                        b.quad_colors([e(i, 0.0), e(j, 0.0), e(j, 2.2), e(i, 2.2)], [c(i), c(j), c(j), c(i)]);
                    }
                } else if track.bend_at(i, 3).abs() > 0.07 {
                    let c = if i % 2 == 0 { map.kerb.0 } else { map.kerb.1 };
                    for left in [true, false] {
                        let e = |idx: usize, d: f32| up(if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) }, idx, 0.012);
                        b.lit_quad([e(i, 0.0), e(j, 0.0), e(j, 1.3), e(i, 1.3)], rgb(c));
                    }
                } else {
                    let white = rgb((228, 228, 228));
                    for left in [true, false] {
                        let e = |idx: usize, d: f32| up(if left { track.left_edge(idx, d) } else { track.right_edge(idx, d) }, idx, 0.01);
                        b.lit_quad([e(i, -0.35), e(j, -0.35), e(j, -0.15), e(i, -0.15)], white);
                    }
                }

                // the docks: concrete walls, hazard stripes along their top
                if map.barriers && docks {
                    let concrete = rgb((150, 148, 142));
                    let band = if i % 4 < 2 { rgb((225, 180, 40)) } else { rgb((34, 34, 36)) };
                    for sd in [1.0f32, -1.0] {
                        let (o0, o1) = (sd * (half + RAIL_GAP), sd * (half + RAIL_GAP + 0.45));
                        for (y0, y1, c) in [(0.0, 0.7, concrete), (0.7, 0.95, band)] {
                            let (a0, c0, a1, c1) = (at(i, o0, y0), at(j, o0, y0), at(i, o0, y1), at(j, o0, y1));
                            b.lit_quad([a0, c0, c1, a1], c);
                            b.lit_quad([c0, a0, a1, c1], c);
                        }
                        let top = [at(i, o0, 0.95), at(j, o0, 0.95), at(j, o1, 0.95), at(i, o1, 0.95)];
                        b.lit_quad(top, concrete);
                        b.lit_quad([top[1], top[0], top[3], top[2]], concrete);
                    }
                }
                // guard rails: posts every 2 segments, a double rail between
                if map.barriers && !docks {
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
        // chequered start line, and the finish line of an open road
        let lines = if track.open { vec![track.start, track.finish] } else { vec![0] };
        for k in lines {
            let (c0, n0, d0) = (track.center[k], track.normal[k], track.dir[k]);
            let cols = (track.width / 1.0).round() as usize;
            let cw = track.width / cols as f32;
            for row in 0..2 {
                for col in 0..cols {
                    let p = c0 + n0 * (-track.width * 0.5 + col as f32 * cw) + d0 * (row as f32 * 0.9 - 0.9);
                    let c = if (row + col) % 2 == 0 { WHITE } else { Color::new(0.08, 0.08, 0.08, 1.0) };
                    b.lit_quad([up(p, k, 0.02), up(p + n0 * cw, k, 0.02), up(p + n0 * cw + d0 * 0.9, k, 0.02), up(p + d0 * 0.9, k, 0.02)], c);
                }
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

        // light pools under the lamps (night): see-through, so drawn after the road
        let mut pools = Batch::capture(self.light);
        for p in &self.props {
            if p.kind == PropKind::Lamp {
                let dir = vec2(p.yaw.sin(), p.yaw.cos());
                let head = p.pos + dir * 2.2;
                self.lamps.push(to3(head, p.y + 8.1));
                if map.night {
                    let (warm, clear) = (Color::new(1.0, 0.85, 0.55, 0.3), Color::new(1.0, 0.85, 0.55, 0.0));
                    let centre = to3(head, p.y + 0.03);
                    // brightest under the lamp, fading out smoothly
                    for (r0, r1, a0, a1) in [(0.0f32, 5.0f32, 1.0f32, 0.62f32), (5.0, 9.0, 0.62, 0.2), (9.0, 13.0, 0.2, 0.0)] {
                        for k in 0..28 {
                            let (s0, c0) = (k as f32 / 28.0 * TAU).sin_cos();
                            let (s1, c1) = ((k + 1) as f32 / 28.0 * TAU).sin_cos();
                            let ring = |r: f32, sn: f32, cs: f32| centre + vec3(sn * r, 0.0, cs * r);
                            pools.quad_colors([ring(r0, s0, c0), ring(r1, s0, c0), ring(r1, s1, c1), ring(r0, s1, c1)], [mix(clear, warm, a0), mix(clear, warm, a1), mix(clear, warm, a1), mix(clear, warm, a0)]);
                        }
                    }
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
        let pools = pools.into_meshes();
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
        if !pools.is_empty() {
            self.overlay = Some(data.add_group(pools));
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

    /// The light the cars are drawn with on this map.
    pub fn car_view(&self, camera: &Camera3D) -> CarView {
        let l = &self.light;
        let ground = rgb(self.map.ground.0);
        let k = if self.map.night { 0.25 } else { 0.55 + 0.4 * l.sun };
        let env = Env {
            sun_dir: l.dir,
            sun: l.sun,
            sun_color: l.color,
            ambient: l.ambient,
            sky_up: l.sky,
            sky_down: l.ground,
            env_top: self.sky_top(),
            env_horizon: self.horizon(),
            env_ground: Color::new(ground.r * k, ground.g * k, ground.b * k, 1.0),
            fog: self.fog(),
        };
        CarView::new(camera, env)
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
        let mut visible = vec![false; self.always + self.chunks.len() + self.cells.len() + 1];
        visible[..self.always].fill(true);
        // the last group: over everything else
        if let Some(o) = self.overlay {
            visible[o] = true;
        }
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
            // only the stars in front of the camera
            let ahead = look.normalize_or_zero();
            let min_dot = (half_fov + 0.35).min(PI).cos();
            for (p, s) in &self.stars {
                if p.normalize_or_zero().dot(ahead) > min_dot {
                    glows.push(*p + vec3(cam.x, 0.0, cam.z), *s, Color::new(1.0, 1.0, 1.0, 0.8));
                }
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
        let m = Mat4::from_translation(to3(t.center[t.start], t.height[t.start])) * Mat4::from_rotation_y(t.heading_at(t.start));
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
        // an open road: the finish arch, a chequered banner
        if t.open {
            let f = t.finish;
            let m = Mat4::from_translation(to3(t.center[f], t.height[f])) * Mat4::from_rotation_y(t.heading_at(f));
            for side in [-1.0f32, 1.0] {
                b.cube(&m, vec3(side * half, 3.6, 0.0), vec3(0.6, 7.2, 0.6), frame, false);
            }
            let cols = 16;
            let w = half * 2.0 / cols as f32;
            for k in 0..cols {
                for row in 0..2 {
                    let c = if (k + row) % 2 == 0 { WHITE } else { Color::new(0.06, 0.06, 0.07, 1.0) };
                    b.cube(&m, vec3(-half + (k as f32 + 0.5) * w, 6.5 + row as f32 * 0.6, 0.0), vec3(w, 0.6, 0.3), c, false);
                }
            }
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

/// A seed for a prop's random shape, from where it stands.
fn seed_of(p: &Prop) -> u32 {
    ((p.pos.x * 7.3) as i32 as u32).wrapping_mul(0x9E37_79B1) ^ ((p.pos.y * 3.1) as i32 as u32)
}

/// `a` going to `b` as `w` goes from 0 to 1.
fn mix(a: Color, b: Color, w: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * w, a.g + (b.g - a.g) * w, a.b + (b.b - a.b) * w, a.a + (b.a - a.a) * w)
}

/// `c` lighter or darker by `k`.
fn shade_by(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

/// Grid slot `slot` (0 = pole): track index and lateral offset.
pub fn grid_slot(track: &Track, slot: usize) -> (usize, f32) {
    let n = track.len();
    let seg = track.length / n as f32;
    let row = slot / 2;
    let back = ((8.0 + row as f32 * 8.0 + (slot % 2) as f32 * 4.0) / seg).round() as isize;
    let lane = if slot % 2 == 0 { track.width * 0.22 } else { -track.width * 0.22 };
    (track.step(track.start, -back), lane)
}

fn draw_prop(b: &mut Batch, p: &Prop, map: &MapSpec) {
    let m = Mat4::from_translation(to3(p.pos, p.y)) * Mat4::from_rotation_y(p.yaw);
    let s = p.scale;
    let t = p.tint;
    let wood = Color::new(0.38 * t, 0.26 * t, 0.16 * t, 1.0);
    match p.kind {
        PropKind::Pine => {
            let h = 9.0 * s;
            b.cone(&m, Vec3::ZERO, 0.3, 0.22, h * 0.35, 6, wood, false);
            let snowy = map.scenery == Scenery::Mountain;
            for k in 0..3 {
                let kf = k as f32;
                let green = if snowy {
                    Color::new(0.10 * t, (0.30 + kf * 0.04) * t, 0.20 * t, 1.0)
                } else {
                    Color::new(0.08 * t, (0.26 + kf * 0.04) * t, 0.14 * t, 1.0)
                };
                b.cone(&m, vec3(0.0, h * (0.2 + kf * 0.22), 0.0), 2.4 * s * (1.0 - kf * 0.25), 0.0, h * 0.42, 9, green, true);
            }
        }
        PropKind::Tree => {
            let h = 8.0 * s;
            b.cone(&m, Vec3::ZERO, 0.32, 0.22, h * 0.5, 6, wood, false);
            // a round crown, a smaller lighter one on top
            let green = Color::new(0.16 * t, 0.36 * t, 0.16 * t, 1.0);
            let light = Color::new(0.2 * t, 0.42 * t, 0.18 * t, 1.0);
            b.blob(&m, vec3(0.0, h * 0.62, 0.0), vec3(2.5 * s, h * 0.24, 2.5 * s), 0.3, seed_of(p), green);
            b.blob(&m, vec3(0.5 * s, h * 0.83, -0.3 * s), vec3(1.7 * s, h * 0.17, 1.7 * s), 0.3, seed_of(p) ^ 0x51ED, light);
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
            // a rounded boulder, half sunk
            b.blob(&m, vec3(0.0, 0.35 * s, 0.0), vec3(1.35 * s, 0.95 * s, 1.1 * s), 0.45, seed_of(p), c);
        }
        PropKind::Cactus => {
            let green = Color::new(0.25 * t, 0.50 * t, 0.25 * t, 1.0);
            let h = 3.6 * s;
            b.cone(&m, Vec3::ZERO, 0.32, 0.28, h, 8, green, false);
            b.cone(&m, vec3(0.0, h, 0.0), 0.28, 0.08, 0.2, 8, green, false);
            // two arms: out, then up, round at their tips
            for (side, y0, len, up) in [(1.0f32, 0.45, 0.95, 0.35), (-1.0, 0.6, 0.8, 0.28)] {
                let y = h * y0;
                let arm = m * Mat4::from_translation(vec3(0.0, y, 0.0)) * Mat4::from_rotation_z(-side * FRAC_PI_2);
                b.cone(&arm, Vec3::ZERO, 0.2, 0.2, len, 7, green, false);
                let rise = m * Mat4::from_translation(vec3(side * len, y - 0.18, 0.0));
                b.cone(&rise, Vec3::ZERO, 0.2, 0.18, h * up, 7, green, false);
                b.cone(&rise, vec3(0.0, h * up, 0.0), 0.18, 0.05, 0.14, 7, green, false);
            }
        }
        PropKind::Peak => {
            // a peak with spurs and gullies down its flanks, snow above a ragged line
            let rock = Color::new(0.42 * t, 0.44 * t, 0.5 * t, 1.0);
            let snow = rgb((240, 244, 250));
            let (r, h) = (210.0 * s, 260.0 * s);
            let seed = p.yaw * 3.7;
            const SECTORS: usize = 30;
            b.relief(
                &m,
                SECTORS,
                10,
                |sec, k| {
                    let (sa, ca) = (sec as f32 / SECTORS as f32 * TAU).sin_cos();
                    let u = (k as f32 / 9.0).min(1.0);
                    let reach = r * (0.8 + 0.4 * value_noise(ca * 1.5 + seed, sa * 1.5 + seed));
                    let gully = value_noise(ca * 5.0 + seed * 2.0, sa * 5.0 + u * 2.0) - 0.5;
                    // the last ring goes on under the ground, so no edge shows on a slope
                    let (rho, y) = if k > 9 { (reach * 1.06, -14.0) } else { (reach * u, h * (1.0 - u).powf(1.5) * (1.0 + 0.6 * gully * u) - 1.0) };
                    vec3(sa * rho, y, ca * rho)
                },
                |q, n| {
                    let streak = value_noise(q.x / 40.0 + seed, q.z / 40.0);
                    let line = 0.55 + 0.16 * (streak - 0.5);
                    let w = smoothstep(line - 0.05, line + 0.05, (q.y + 1.0) / h) * smoothstep(0.3, 0.55, n.y);
                    mix(shade_by(rock, 0.88 + 0.24 * streak), snow, w)
                },
            );
        }
        PropKind::Mesa => {
            // a table mountain: cliffs in red and pale layers, a flat top
            let red = Color::new(0.70 * t, 0.36 * t, 0.22 * t, 1.0);
            let band = Color::new(0.82 * t, 0.5 * t, 0.32 * t, 1.0);
            let top = Color::new(0.76 * t, 0.5 * t, 0.34 * t, 1.0);
            let (r, h) = (110.0 * s, 85.0 * s);
            let seed = p.yaw * 2.3;
            const SECTORS: usize = 26;
            // from the top down: (share of the height, share of the radius)
            const LEVELS: [(f32, f32); 9] = [(1.0, 0.0), (1.0, 0.7), (0.97, 0.73), (0.8, 0.76), (0.74, 0.79), (0.5, 0.84), (0.44, 0.87), (0.3, 0.92), (0.0, 1.0)];
            b.relief(
                &m,
                SECTORS,
                LEVELS.len(),
                |sec, k| {
                    let (sa, ca) = (sec as f32 / SECTORS as f32 * TAU).sin_cos();
                    let wobble = 1.0 + 0.12 * (value_noise(ca * 1.7 + seed, sa * 1.7) - 0.5) + 0.05 * (value_noise(ca * 7.0 + seed, sa * 7.0) - 0.5);
                    let (hs, rs) = if k < LEVELS.len() { LEVELS[k] } else { (-0.12, 1.04) };
                    vec3(sa * r * rs * wobble, h * hs - 1.0, ca * r * rs * wobble)
                },
                |q, _| {
                    let rel = (q.y + 1.0) / h;
                    if rel > 0.995 {
                        top
                    } else if (0.28..0.46).contains(&rel) || (0.78..0.98).contains(&rel) {
                        band
                    } else {
                        red
                    }
                },
            );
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
            b.blob(&m, vec3(0.0, 0.3 * s, 0.0), vec3(1.15 * s, 0.75 * s, 1.0 * s), 0.35, seed_of(p), green);
            b.blob(&m, vec3(0.75 * s, 0.2 * s, 0.35 * s), vec3(0.75 * s, 0.55 * s, 0.7 * s), 0.35, seed_of(p) ^ 0x5BD1, shade_by(green, 0.9));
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
            // a smooth dune, long on the windward side, squashed across
            let sand = Color::new(0.86 * t, 0.66 * t, 0.44 * t, 1.0);
            let (r, h) = (45.0 * s, 9.0 * s);
            const SECTORS: usize = 22;
            b.relief(
                &m,
                SECTORS,
                7,
                |sec, k| {
                    let (sa, ca) = (sec as f32 / SECTORS as f32 * TAU).sin_cos();
                    let u = (k as f32 / 6.0).min(1.0);
                    let reach = r * (1.0 + 0.3 * ca);
                    let (rho, y) = if k > 6 { (reach * 1.05, -3.0) } else { (reach * u, h * (1.0 - u * u).powi(2) - 0.5) };
                    vec3(sa * rho * 0.55, y, ca * rho)
                },
                |_, n| shade_by(sand, 0.94 + 0.06 * n.y),
            );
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
        PropKind::Container => {
            // 12 m boxes in two columns, `scale` high (one less in the second), ribbed
            let hues = [(178, 52, 40), (40, 92, 150), (222, 150, 40), (46, 120, 80), (120, 120, 126), (150, 60, 110), (200, 200, 196)];
            let high = s.max(1.0) as usize;
            let first = (t * hues.len() as f32) as usize;
            for col in 0..2usize {
                for k in 0..if col == 0 { high } else { high.max(2) - 1 } {
                    let (cr, cg, cb) = hues[(first + col * 3 + k * 2) % hues.len()];
                    let c = Color::from_rgba(cr, cg, cb, 255);
                    let dark = Color::new(c.r * 0.72, c.g * 0.72, c.b * 0.72, 1.0);
                    let (x, y) = (col as f32 * 2.5 - 1.25, k as f32 * 2.6);
                    b.cube(&m, vec3(x, y + 1.3, 0.0), vec3(2.44, 2.59, 12.2), c, false);
                    for z in [-5.95f32, -3.0, 0.0, 3.0, 5.95] {
                        b.cube(&m, vec3(x, y + 1.3, z), vec3(2.52, 2.45, 0.14), dark, false);
                    }
                }
            }
        }
        PropKind::Crane => {
            // legs straddling the quay rails (along local z), the boom out over
            // the water (local +x), the machinery house, red or blue
            let (paint_c, white) = (if t < 0.5 { rgb((196, 52, 40)) } else { rgb((44, 92, 170)) }, rgb((226, 226, 222)));
            let k = s;
            let (h, lx, lz) = (30.0 * k, 6.5 * k, 7.0 * k);
            for (x, z) in [(-lx, -lz), (lx, -lz), (-lx, lz), (lx, lz)] {
                b.cube(&m, vec3(x, h * 0.5, z), vec3(1.1, h, 1.1), paint_c, false);
            }
            for x in [-lx, lx] {
                b.cube(&m, vec3(x, 1.2, 0.0), vec3(1.4, 1.2, lz * 2.0 + 2.0), paint_c, false);
                b.cube(&m, vec3(x, h * 0.55, 0.0), vec3(0.6, 0.6, lz * 2.0), paint_c, false);
            }
            // the girder: back over the land, far out over the water
            let gy = h + 1.2;
            b.cube(&m, vec3(13.0 * k, gy, -1.2), vec3(56.0 * k, 2.2, 1.2), white, false);
            b.cube(&m, vec3(13.0 * k, gy, 1.2), vec3(56.0 * k, 2.2, 1.2), white, false);
            b.cube(&m, vec3(-6.0 * k, gy + 3.0, 0.0), vec3(9.0, 4.0, 6.0), paint_c, false);
            // the A-frame and its stays to both ends of the girder
            let apex = vec3(-1.0 * k, h + 13.0 * k, 0.0);
            for z in [-1.2f32, 1.2] {
                limb(b, &m, vec3(-lx, gy, z), apex + vec3(0.0, 0.0, z * 0.5), 0.7, paint_c);
                limb(b, &m, vec3(lx, gy, z), apex + vec3(0.0, 0.0, z * 0.5), 0.7, paint_c);
                limb(b, &m, apex, vec3(40.0 * k, gy + 1.0, z), 0.2, rgb((60, 60, 64)));
                limb(b, &m, apex, vec3(-14.0 * k, gy + 1.0, z), 0.2, rgb((60, 60, 64)));
            }
            if map.night {
                b.cube(&m, apex + Vec3::Y * 0.6, vec3(0.7, 0.7, 0.7), Color::new(1.0, 0.15, 0.1, 1.0), true);
                b.cube(&m, vec3(40.5 * k, gy + 1.5, 0.0), vec3(0.6, 0.6, 0.6), Color::new(1.0, 0.15, 0.1, 1.0), true);
            }
        }
        PropKind::Warehouse => {
            // a long shed along the road (local z), big doors on both long sides
            let (w, d, h) = (22.0 * s, 46.0 * s, 9.0 * s);
            let wall = Color::new(0.42 * t, 0.46 * t, 0.5 * t, 1.0);
            b.cube(&m, vec3(0.0, h * 0.5, 0.0), vec3(w, h, d), wall, false);
            let roof = Color::new(0.3 * t, 0.32 * t, 0.34 * t, 1.0);
            let tp = |v: Vec3| m.transform_point3(v);
            for side in [-1.0f32, 1.0] {
                b.lit_quad([tp(vec3(side * (w * 0.5 + 0.4), h, -d * 0.5 - 0.4)), tp(vec3(0.0, h + 2.4 * s, -d * 0.5 - 0.4)), tp(vec3(0.0, h + 2.4 * s, d * 0.5 + 0.4)), tp(vec3(side * (w * 0.5 + 0.4), h, d * 0.5 + 0.4))], roof);
                let gable = b.light.shade(wall, m.transform_vector3(vec3(0.0, 0.0, side)).normalize());
                b.tri([tp(vec3(-w * 0.5, h, side * d * 0.5)), tp(vec3(w * 0.5, h, side * d * 0.5)), tp(vec3(0.0, h + 2.4 * s, side * d * 0.5))], gable);
                for k in [-1.0f32, 0.0, 1.0] {
                    let z = k * d * 0.3;
                    b.cube(&m, vec3(side * (w * 0.5 + 0.02), 3.0, z), vec3(0.1, 6.0, 6.5), Color::new(0.16, 0.17, 0.19, 1.0), false);
                    b.cube(&m, vec3(side * (w * 0.5 + 0.3), 6.8, z), vec3(0.5, 0.25, 1.2), if map.night { Color::new(1.0, 0.8, 0.5, 1.0) } else { rgb((180, 180, 170)) }, map.night);
                }
            }
        }
        PropKind::WaterTower => {
            let steel = rgb((150, 140, 125));
            for (x, z) in [(-2.0f32, -2.0f32), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
                b.cube(&m, vec3(x, 5.0, z), vec3(0.25, 10.0, 0.25), steel, false);
            }
            b.cone(&m, vec3(0.0, 10.0, 0.0), 3.2, 3.2, 4.5, 16, rgb((175, 165, 150)), true);
            b.cone(&m, vec3(0.0, 14.5, 0.0), 3.4, 0.3, 1.6, 16, rgb((120, 70, 50)), false);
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
fn draw_interior(b: &mut Batch, body: &Mat4, spec: &CarSpec, paint_c: Color, steer: f32, dials: (f32, f32), livery: &Livery) {
    let k = Cockpit::of(spec);
    let [(z0, y0, w0), (z1, y1, w1)] = k.screen;
    let (ys, ws) = k.sill;
    let rgbf = |r: f32, g: f32, b: f32| Color::new(r, g, b, 1.0);
    // the interior: (trim, dashboard, a strip across the dashboard, the cage if any)
    let (trim, dash_c, strip, cage) = match livery.interior {
        1 => (rgbf(0.16, 0.16, 0.17), rgbf(0.24, 0.24, 0.26), rgbf(0.55, 0.56, 0.6), None),
        2 => (rgbf(0.5, 0.34, 0.2), rgbf(0.42, 0.28, 0.16), rgbf(0.75, 0.62, 0.42), None),
        3 => (rgbf(0.07, 0.07, 0.08), rgbf(0.1, 0.1, 0.11), rgbf(0.75, 0.1, 0.08), Some(rgbf(0.7, 0.1, 0.08))),
        _ => (rgbf(0.13, 0.13, 0.15), rgbf(0.2, 0.2, 0.22), rgbf(0.2, 0.2, 0.22), Some(rgbf(0.62, 0.64, 0.68))),
    };
    // dashboard under the windscreen, a binnacle and two dials before the driver
    let dz = z0 - 0.04;
    b.cube(body, vec3(0.0, y0 - 0.12, dz - 0.25), vec3(2.0 * w0, 0.3, 0.5), dash_c, false);
    b.cube(body, vec3(0.0, y0 + 0.031, dz - 0.36), vec3(2.0 * w0 - 0.1, 0.012, 0.05), strip, false);
    b.cube(body, vec3(k.wheel.x, y0 + 0.07, dz - 0.42), vec3(0.42, 0.1, 0.18), Color::new(0.05, 0.05, 0.06, 1.0), false);
    // the rev counter on the left, the speedometer on the right
    for (dx, value, red) in [(-0.09f32, dials.0, 0.86f32), (0.09, dials.1, 2.0)] {
        dial(b, &(*body * Mat4::from_translation(vec3(k.wheel.x + dx, y0 + 0.07, dz - 0.512))), value, red);
    }
    // pillars, header, roof lining, window sills, inner mirror
    for side in [1.0f32, -1.0] {
        limb(b, body, vec3(side * w0, y0, z0), vec3(side * w1, y1, z1), 0.08, trim);
        limb(b, body, vec3(side * (ws - 0.02), ys, z0), vec3(side * (ws - 0.02), ys, k.eye.z - 0.9), 0.07, trim);
        // the cage: a bar along each pillar and a door bar
        if let Some(cage) = cage {
            limb(b, body, vec3(side * (w0 - 0.07), y0 - 0.05, z0 - 0.1), vec3(side * (w1 - 0.06), y1 - 0.06, z1 - 0.06), 0.045, cage);
            limb(b, body, vec3(side * (ws - 0.1), ys - 0.25, z0 - 0.2), vec3(side * (ws - 0.1), ys - 0.02, k.eye.z - 0.6), 0.045, cage);
        }
    }
    limb(b, body, vec3(w1, y1, z1), vec3(-w1, y1, z1), 0.06, trim);
    if let Some(cage) = cage {
        limb(b, body, vec3(w1 - 0.06, y1 - 0.04, z1 - 0.1), vec3(-(w1 - 0.06), y1 - 0.04, z1 - 0.1), 0.04, cage);
    }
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
    // the wheel: (radius, rim thickness, grip, spokes, mark, dish depth); a yoke has no top or bottom
    let (r, thick, grip, spoke_c, mark, dish) = match livery.wheel {
        1 => (0.165, 0.04, rgbf(0.05, 0.05, 0.06), rgbf(0.7, 0.72, 0.76), rgbf(0.85, 0.1, 0.08), 0.0),
        2 => (0.18, 0.034, rgbf(0.14, 0.14, 0.15), rgbf(0.12, 0.12, 0.13), rgbf(1.0, 0.8, 0.1), 0.06),
        3 => (0.17, 0.042, rgbf(0.05, 0.05, 0.06), rgbf(0.2, 0.2, 0.22), rgbf(0.85, 0.1, 0.08), 0.0),
        _ => (0.17, 0.032, rgbf(0.06, 0.06, 0.07), rgbf(0.3, 0.3, 0.33), rgbf(1.0, 0.8, 0.1), 0.0),
    };
    let yoke = livery.wheel == 3;
    // the rim, a smooth tube; a yoke keeps the sides only (within 55° of the horizontal)
    let arcs: &[(f32, f32)] = if yoke { &[(-0.96, 0.96), (PI - 0.96, PI + 0.96)] } else { &[(0.0, TAU)] };
    for &(from, to) in arcs {
        let rows = if yoke { 9 } else { 33 };
        let light = b.light;
        b.ring_grid(8, rows, |c, row| {
            let a = from + (to - from) * row as f32 / (rows - 1) as f32;
            let t = c as f32 / 8.0 * TAU;
            let radial = vec3(a.cos(), a.sin(), 0.0);
            // the tube is a little deeper than wide, like a real grip
            let n = radial * t.cos() + Vec3::Z * t.sin();
            let p = radial * (r + thick * 0.5 * t.cos()) + Vec3::Z * (0.018 * t.sin());
            (wm.transform_point3(p), light.shade(grip, wm.transform_vector3(n).normalize()))
        });
    }
    if yoke {
        // flat bars across the top and the bottom
        let y = r * 0.82;
        b.cube(&wm, vec3(0.0, y, 0.0), vec3(r * 1.15, 0.03, 0.03), grip, false);
        b.cube(&wm, vec3(0.0, -y, 0.0), vec3(r * 1.15, 0.03, 0.03), grip, false);
    }
    for a in [0.0f32, PI, -FRAC_PI_2] {
        // a dished wheel: the spokes run back to the hub
        let spoke = wm * Mat4::from_rotation_z(a) * Mat4::from_translation(vec3(r * 0.5, 0.0, dish * 0.5)) * Mat4::from_rotation_y(-(dish / (r * 0.5)).atan());
        b.cube(&spoke, Vec3::ZERO, vec3(r, 0.04, 0.02), spoke_c, false);
    }
    b.cube(&wm, vec3(0.0, 0.0, 0.01 + dish), vec3(0.09, 0.09, 0.04), Color::new(0.1, 0.1, 0.11, 1.0), false);
    // the mark at the top shows where straight ahead is
    if !yoke {
        b.cube(&wm, vec3(0.0, r, -0.005), vec3(0.03, 0.04, 0.04), mark, false);
    } else {
        b.cube(&wm, vec3(0.0, r * 0.82, -0.005), vec3(0.03, 0.035, 0.04), mark, false);
    }
    // steering column into the dashboard
    let col_end = vec3(k.wheel.x, y0 - 0.1, dz - 0.35);
    limb(b, body, k.wheel + vec3(0.0, -0.02, 0.03), col_end, 0.06, dash_c);
    // arms: hands at ten to two, following the wheel up to a quarter turn
    let hands = wheel_frame(turn.clamp(-1.5, 1.5));
    let suit = Color::new(0.15 + paint_c.r * 0.45, 0.15 + paint_c.g * 0.45, 0.15 + paint_c.b * 0.45, 1.0);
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

/// A round dial facing the driver (local -z) at the origin of `m`: a dark
/// face, a ring of ticks (red from `red` of the sweep), a needle at `value`
/// (0..1 of the sweep, from 225° round to -45°).
fn dial(b: &mut Batch, m: &Mat4, value: f32, red: f32) {
    let radius = 0.043;
    let at = |x: f32, y: f32| m.transform_point3(vec3(x, y, 0.0));
    let face = Color::new(0.05, 0.05, 0.06, 1.0);
    let n = 20;
    for i in 0..n {
        let (a0, a1) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
        b.tri([at(0.0, 0.0), at(a1.cos() * radius, a1.sin() * radius), at(a0.cos() * radius, a0.sin() * radius)], face);
    }
    // a bright bezel round it
    for i in 0..n {
        let (a0, a1) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
        let (o, k) = (radius + 0.004, radius);
        b.quad([at(a0.cos() * k, a0.sin() * k), at(a1.cos() * k, a1.sin() * k), at(a1.cos() * o, a1.sin() * o), at(a0.cos() * o, a0.sin() * o)], Color::new(0.45, 0.46, 0.5, 1.0));
    }
    let sweep = |v: f32| PI * 1.25 - v.clamp(0.0, 1.08) * PI * 1.5;
    for i in 0..=10 {
        let v = i as f32 / 10.0;
        let a = sweep(v);
        let long = i % 2 == 0;
        let tick = *m * Mat4::from_translation(vec3(a.cos() * radius * 0.82, a.sin() * radius * 0.82, -0.001)) * Mat4::from_rotation_z(a);
        let c = if v >= red { Color::new(0.95, 0.15, 0.1, 1.0) } else { Color::new(0.85, 0.86, 0.9, 1.0) };
        b.cube(&tick, Vec3::ZERO, vec3(if long { 0.01 } else { 0.006 }, 0.0018, 0.001), c, true);
    }
    let a = sweep(value);
    let needle = *m * Mat4::from_translation(vec3(0.0, 0.0, -0.002)) * Mat4::from_rotation_z(a);
    b.cube(&needle, vec3(radius * 0.36, 0.0, 0.0), vec3(radius * 0.92, 0.0028, 0.001), Color::new(1.0, 0.42, 0.08, 1.0), true);
    b.cube(m, vec3(0.0, 0.0, -0.003), vec3(0.008, 0.008, 0.002), Color::new(0.2, 0.2, 0.22, 1.0), true);
}

/// What the cars are drawn with: the camera, and the light around them.
pub struct CarView {
    /// projection and view of the camera, and where it is
    pub mvp: Mat4,
    pub eye: Vec3,
    pub env: Env,
}

impl CarView {
    pub fn new(camera: &Camera3D, env: Env) -> CarView {
        CarView { mvp: camera.matrix(), eye: camera.position, env }
    }
}

/// A car's look on the graphics card.
struct Look {
    body: GpuMesh,
    wheel: GpuMesh,
    caliper: GpuMesh,
    heads: Vec<Vec3>,
    tails: Vec<Vec3>,
}

/// What a car's mesh depends on: not its colours, given when it is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct LookKey {
    car: &'static str,
    livery: Livery,
    coarse: bool,
    interior: bool,
}

thread_local! {
    /// the looks built so far (a few dozen at most: cleared when full)
    static LOOKS: RefCell<HashMap<LookKey, Rc<Look>>> = RefCell::new(HashMap::new());
}

fn look(spec: &CarSpec, livery: &Livery, interior: bool, coarse: bool) -> Rc<Look> {
    let key = LookKey { car: spec.name, livery: livery.shape(), coarse: coarse && !interior, interior };
    LOOKS.with(|cell| {
        let mut map = cell.borrow_mut();
        if let Some(l) = map.get(&key) {
            return l.clone();
        }
        if map.len() >= 40 {
            map.clear();
        }
        let d = build_car(spec, 0, &key.livery, interior, key.coarse);
        let l = Rc::new(Look {
            body: GpuMesh::new(&d.body.v, &d.body.i),
            wheel: GpuMesh::new(&d.wheel.v, &d.wheel.i),
            caliper: GpuMesh::new(&d.caliper.v, &d.caliper.i),
            heads: d.heads,
            tails: d.tails,
        });
        map.insert(key, l.clone());
        l
    })
}

/// Beyond this distance (m) a car is drawn with its lighter look.
const FAR_LOOK: f32 = 14.0;

/// Whether a sphere is at least partly inside the camera's view.
fn sphere_in_view(mvp: &Mat4, c: Vec3, r: f32) -> bool {
    let w = mvp.row(3);
    (0..3).all(|i| {
        let row = mvp.row(i);
        [w + row, w - row].iter().all(|p| {
            let len = p.truncate().length().max(1e-6);
            (p.truncate().dot(c) + p.w) / len > -r
        })
    })
}

/// The glow of the underbody neon on the road: bright under the car, fading
/// out a metre round it.
fn neon_glow(b: &mut Batch, base: &Mat4, half_w: f32, half_len: f32, c: Color, strength: f32) {
    let at = |x: f32, z: f32| base.transform_point3(vec3(x, 0.04, z));
    let lit = Color::new(c.r, c.g, c.b, strength);
    let clear = Color::new(c.r, c.g, c.b, 0.0);
    let inner = [(half_w * 0.85, half_len * 0.8), (-half_w * 0.85, half_len * 0.8), (-half_w * 0.85, -half_len * 0.8), (half_w * 0.85, -half_len * 0.8)];
    let outer = [(half_w + 1.1, half_len + 0.9), (-half_w - 1.1, half_len + 0.9), (-half_w - 1.1, -half_len - 0.9), (half_w + 1.1, -half_len - 0.9)];
    let p = |c: (f32, f32)| at(c.0, c.1);
    b.quad_colors([p(inner[0]), p(inner[1]), p(inner[2]), p(inner[3])], [lit; 4]);
    for k in 0..4 {
        let n = (k + 1) % 4;
        b.quad_colors([p(inner[k]), p(outer[k]), p(outer[n]), p(inner[n])], [lit, clear, clear, lit]);
    }
}

/// A soft shadow under the car: dark in the middle, fading out past its edges.
fn soft_shadow(b: &mut Batch, base: &Mat4, half_w: f32, half_len: f32) {
    let at = |x: f32, z: f32| base.transform_point3(vec3(x, 0.035, z));
    let dark = Color::new(0.0, 0.0, 0.0, 0.5);
    let clear = Color::new(0.0, 0.0, 0.0, 0.0);
    let inner = [(half_w * 0.78, half_len * 0.86), (-half_w * 0.78, half_len * 0.86), (-half_w * 0.78, -half_len * 0.86), (half_w * 0.78, -half_len * 0.86)];
    let outer = [(half_w + 0.28, half_len + 0.32), (-half_w - 0.28, half_len + 0.32), (-half_w - 0.28, -half_len - 0.32), (half_w + 0.28, -half_len - 0.32)];
    let p = |c: (f32, f32)| at(c.0, c.1);
    b.quad_colors([p(inner[0]), p(inner[1]), p(inner[2]), p(inner[3])], [dark; 4]);
    for k in 0..4 {
        let n = (k + 1) % 4;
        b.quad_colors([p(inner[k]), p(outer[k]), p(outer[n]), p(inner[n])], [dark, clear, clear, dark]);
    }
}

pub fn draw_car(b: &mut Batch, glows: Option<&mut Billboards>, view: &CarView, spec: &CarSpec, paint_index: usize, livery: &Livery, pose: &CarPose, night: bool) {
    let model = spec.model;
    // the car stands on the ground and leans with it; local x is left, z forward
    let base = base_matrix(pose);
    let f = vec2(pose.heading.sin(), pose.heading.cos());
    let half_len = model.half_length();
    let half_w = model.half_width();
    soft_shadow(b, &base, half_w, half_len);
    let (pr, pg, pb) = body_rgb(paint_index, livery);
    let paint_c = Color::from_rgba(pr, pg, pb, 255);
    let livery = &livery.sanitized();
    // the underbody neon lights the road round the car, faintly by day
    if let (_, Some((nr, ng, nb))) = NEONS[livery.neon] {
        neon_glow(b, &base, half_w, half_len, Color::from_rgba(nr, ng, nb, 255), if night { 0.5 } else { 0.22 });
    }
    let (hr, hg, hb) = LIGHTS[livery.lights % LIGHTS.len()].1;
    let head = Color::from_rgba(hr, hg, hb, 255);
    // headlight beams on the road: brightest near the car, fading out ahead
    // and to their sides (no hard edges)
    if night {
        // rows from the lamp out (metres ahead, half width, strength), and across (share of the half width, strength)
        const ROWS: [(f32, f32, f32); 4] = [(0.0, 0.35, 0.3), (6.0, 1.6, 0.25), (15.0, 3.4, 0.13), (26.0, 5.5, 0.0)];
        const ACROSS: [(f32, f32); 5] = [(-1.0, 0.0), (-0.5, 0.75), (0.0, 1.0), (0.5, 0.75), (1.0, 0.0)];
        for side in [-1.0f32, 1.0] {
            let at = |r: usize, c: usize| {
                let (ahead, w, a) = ROWS[r];
                let (x, k) = ACROSS[c];
                (base.transform_point3(vec3(side * (0.6 + 3.0 * ahead / 26.0) + x * w, 0.035, half_len + ahead)), Color::new(head.r, head.g, head.b, a * k))
            };
            for r in 0..ROWS.len() - 1 {
                for c in 0..ACROSS.len() - 1 {
                    let q = [at(r, c), at(r + 1, c), at(r + 1, c + 1), at(r, c + 1)];
                    b.quad_colors(q.map(|v| v.0), q.map(|v| v.1));
                }
            }
        }
    }
    b.flush();
    // nothing more to draw when the car is out of sight
    let centre = base.transform_point3(vec3(0.0, 0.7, 0.0));
    if !pose.interior && !sphere_in_view(&view.mvp, centre, half_len + 0.6) {
        return;
    }
    let far = centre.distance(view.eye) > FAR_LOOK;
    let look = look(spec, livery, pose.interior, far);
    // the body sits higher or lower on its wheels with the ride height
    let body = body_matrix(spec, pose) * Mat4::from_translation(vec3(0.0, HEIGHTS[livery.height].1, 0.0));
    let lamps = Lamps { head: if night { 1.0 } else { 0.0 }, tail: if night { 0.55 } else { 0.0 }, brake: if pose.braking { 1.0 } else { 0.0 }, head_color: head };
    let colours = paints(model, paint_index, livery);
    if let Some(mut d) = CarDraw::begin(&view.mvp, view.eye, &view.env, &lamps, &colours, b.fade) {
        d.part(&look.body, &body);
        // wheels: they do not roll with the body; the right ones are mirrored;
        // with camber the tops lean in
        let camber = CAMBERS[livery.camber].1;
        for (i, w) in wheel_layout(spec).iter().enumerate() {
            let steer = if i < 2 { pose.steer } else { 0.0 };
            let side = if w.x > 0.0 { Mat4::IDENTITY } else { Mat4::from_scale(vec3(-1.0, 1.0, 1.0)) };
            let lean = Mat4::from_rotation_z(if w.x > 0.0 { camber } else { -camber });
            let hub = base * Mat4::from_translation(*w) * Mat4::from_rotation_y(steer) * lean;
            d.part(&look.wheel, &(hub * Mat4::from_rotation_x(pose.wheel_spin) * side));
            d.part(&look.caliper, &(hub * side));
        }
        if let Some((c, sr)) = model.spare {
            let m = body * Mat4::from_translation(Vec3::from(c)) * Mat4::from_rotation_y(FRAC_PI_2) * Mat4::from_scale(Vec3::splat(sr / spec.wheel_radius));
            d.part(&look.wheel, &m);
        }
    }
    if pose.interior {
        draw_interior(b, &body, spec, paint_c, pose.steer, pose.dials, livery);
    }

    if let Some(g) = glows {
        if night {
            for h in &look.heads {
                g.push(body.transform_point3(*h) + to3(f, 0.0) * 0.15, 2.0, Color::new(head.r, head.g, head.b, 0.8));
            }
        }
        if night || pose.braking {
            for t in &look.tails {
                g.push(body.transform_point3(*t) - to3(f, 0.0) * 0.12, if pose.braking { 1.5 } else { 0.85 }, Color::new(1.0, 0.1, 0.08, 0.75));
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
        Scenery::Docks => Color::new(0.3, 0.9, 0.85, 1.0),
    }
}

pub fn dust_color(map: &MapSpec, off_road: bool) -> Color {
    let (c, a) = if off_road { map.off_dust } else { map.smoke };
    with_alpha(rgba(c, 1.0), a)
}
