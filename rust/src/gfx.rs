//! Drawing helpers: a triangle batch with flat directional lighting, boxes and
//! cylinders, static meshes, the UI font and text, and the alpha fix-up pass.

use crate::maps::{Lighting, Rgb};
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Comparison, Equation, PipelineParams, UniformType};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub fn rgb(c: Rgb) -> Color {
    Color::from_rgba(c.0, c.1, c.2, 255)
}

pub fn rgba(c: Rgb, a: f32) -> Color {
    Color::new(c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, a)
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub fn to3(p: Vec2, y: f32) -> Vec3 {
    vec3(p.x, y, p.y)
}

/// Flat lighting: one directional "sun" (or moon) plus an ambient light
/// that comes from the sky above and from the ground below (hemisphere).
#[derive(Clone, Copy)]
pub struct Light {
    pub ambient: f32,
    pub sun: f32,
    pub dir: Vec3,
    pub color: Vec3,
    /// ambient tint of faces looking up, and of faces looking down
    pub sky: Vec3,
    pub ground: Vec3,
}

/// A colour's hue at full strength, a third of the way from white.
fn tint(c: Rgb) -> Vec3 {
    let v = vec3(c.0 as f32, c.1 as f32, c.2 as f32);
    let v = v / v.max_element().max(1.0);
    Vec3::ONE + (v - Vec3::ONE) * 0.35
}

impl Light {
    pub fn from_map(l: &Lighting) -> Light {
        Light { ambient: l.ambient, sun: l.sun, dir: Vec3::from(l.sun_dir).normalize(), color: Vec3::from(l.sun_color), sky: Vec3::ONE, ground: Vec3::ONE }
    }

    /// Ambient light tinted by the sky above and the ground below.
    pub fn hemisphere(self, sky: Rgb, ground: Rgb) -> Light {
        Light { sky: tint(sky), ground: tint(ground) * 0.85, ..self }
    }

    /// Light used by the menus (garage turntable).
    pub fn studio() -> Light {
        Light { ambient: 0.55, sun: 0.5, dir: vec3(0.4, 0.8, 0.45).normalize(), color: Vec3::ONE, sky: Vec3::ONE, ground: Vec3::ONE }
    }

    pub fn shade(&self, c: Color, n: Vec3) -> Color {
        let d = self.sun * n.dot(self.dir).max(0.0);
        let amb = (self.ground + (self.sky - self.ground) * (n.y * 0.5 + 0.5)) * self.ambient;
        Color::new(
            (c.r * (amb.x + d * self.color.x)).min(1.0),
            (c.g * (amb.y + d * self.color.y)).min(1.0),
            (c.b * (amb.z + d * self.color.z)).min(1.0),
            c.a,
        )
    }
}

/// Distance fog: the world fades into the horizon colour from `start` to
/// `end` metres, up to `max` (far mountains stay as hazy outlines).
#[derive(Clone, Copy, Debug)]
pub struct Fog {
    pub color: Color,
    pub start: f32,
    pub end: f32,
    pub max: f32,
}

const FOG_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec4 color;
varying lowp vec2 uv;
varying highp float dist;
uniform mat4 Model;
uniform mat4 Projection;
uniform vec3 fog_cam;
void main() {
    vec4 world = Model * vec4(position, 1.0);
    gl_Position = Projection * world;
    color = color0 / 255.0;
    uv = texcoord;
    dist = length(world.xyz - fog_cam);
}
"#;

const FOG_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying lowp vec2 uv;
varying highp float dist;
uniform sampler2D Texture;
uniform vec4 fog_color;
uniform vec3 fog_range;
void main() {
    vec4 c = color * texture2D(Texture, uv);
    float f = clamp((dist - fog_range.x) / max(fog_range.y - fog_range.x, 1.0), 0.0, 1.0) * fog_range.z;
    gl_FragColor = vec4(mix(c.rgb, fog_color.rgb, f), c.a);
}
"#;

thread_local! {
    static FOG: RefCell<Option<Option<Material>>> = const { RefCell::new(None) };
}

/// Draws what follows with distance fog (until fog_off). Flush the batch first.
pub fn fog_on(fog: &Fog, cam: Vec3) {
    FOG.with(|cell| {
        let mut slot = cell.borrow_mut();
        let material = slot.get_or_insert_with(|| {
            load_material(
                ShaderSource::Glsl { vertex: FOG_VERTEX, fragment: FOG_FRAGMENT },
                MaterialParams {
                    uniforms: vec![
                        UniformDesc::new("fog_cam", UniformType::Float3),
                        UniformDesc::new("fog_color", UniformType::Float4),
                        UniformDesc::new("fog_range", UniformType::Float3),
                    ],
                    pipeline_params: PipelineParams {
                        depth_write: true,
                        depth_test: Comparison::LessOrEqual,
                        color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .ok()
        });
        if let Some(m) = material {
            m.set_uniform("fog_cam", [cam.x, cam.y, cam.z]);
            m.set_uniform("fog_color", [fog.color.r, fog.color.g, fog.color.b, 1.0]);
            m.set_uniform("fog_range", [fog.start, fog.end, fog.max]);
            gl_use_material(m);
        }
    });
}

pub fn fog_off() {
    gl_use_default_material();
}

const MAX_VERTS: usize = 8000;
// macroquad draws at most 10000 vertices and 5000 indices per call
const MAX_INDICES: usize = 4500;

/// Collects untextured triangles and draws them in as few calls as possible.
/// In capture mode it keeps the meshes instead, to draw static scenery every
/// frame without rebuilding it.
pub struct Batch {
    mesh: Mesh,
    pub light: Light,
    captured: Option<Vec<Mesh>>,
    /// alpha multiplier for what is drawn (ghost cars)
    pub fade: f32,
}

impl Batch {
    pub fn new(light: Light) -> Batch {
        Batch {
            mesh: Mesh { vertices: Vec::with_capacity(MAX_VERTS), indices: Vec::with_capacity(MAX_INDICES), texture: None },
            light,
            captured: None,
            fade: 1.0,
        }
    }

    pub fn capture(light: Light) -> Batch {
        Batch { captured: Some(Vec::new()), ..Batch::new(light) }
    }

    /// Ends a capture and returns the recorded meshes.
    pub fn into_meshes(mut self) -> Vec<Mesh> {
        self.flush();
        self.captured.take().unwrap_or_default()
    }

    pub fn flush(&mut self) {
        if self.mesh.indices.is_empty() {
            return;
        }
        if let Some(list) = &mut self.captured {
            let full = std::mem::replace(
                &mut self.mesh,
                Mesh { vertices: Vec::with_capacity(MAX_VERTS), indices: Vec::with_capacity(MAX_INDICES), texture: None },
            );
            list.push(full);
        } else {
            draw_mesh(&self.mesh);
            self.mesh.vertices.clear();
            self.mesh.indices.clear();
        }
    }

    /// Quad lit by its own normal (from the corners, pointing up for ground pieces).
    pub fn lit_quad(&mut self, p: [Vec3; 4], c: Color) {
        let mut n = (p[3] - p[0]).cross(p[1] - p[0]).normalize_or_zero();
        if n.y < -0.5 {
            n = -n;
        }
        let col = self.light.shade(c, n);
        self.quad(p, col);
    }

    /// Quad with a colour already lit (or meant to glow).
    pub fn quad(&mut self, p: [Vec3; 4], c: Color) {
        if self.mesh.vertices.len() + 4 > MAX_VERTS || self.mesh.indices.len() + 6 > MAX_INDICES {
            self.flush();
        }
        let base = self.mesh.vertices.len() as u16;
        let c = with_alpha(c, c.a * self.fade);
        for v in p {
            self.mesh.vertices.push(Vertex::new2(v, Vec2::ZERO, c));
        }
        self.mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Quad with one colour per corner (smooth shading).
    pub fn quad_colors(&mut self, p: [Vec3; 4], c: [Color; 4]) {
        if self.mesh.vertices.len() + 4 > MAX_VERTS || self.mesh.indices.len() + 6 > MAX_INDICES {
            self.flush();
        }
        let base = self.mesh.vertices.len() as u16;
        for k in 0..4 {
            self.mesh.vertices.push(Vertex::new2(p[k], Vec2::ZERO, with_alpha(c[k], c[k].a * self.fade)));
        }
        self.mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub fn tri(&mut self, p: [Vec3; 3], c: Color) {
        if self.mesh.vertices.len() + 3 > MAX_VERTS || self.mesh.indices.len() + 3 > MAX_INDICES {
            self.flush();
        }
        let base = self.mesh.vertices.len() as u16;
        let c = with_alpha(c, c.a * self.fade);
        for v in p {
            self.mesh.vertices.push(Vertex::new2(v, Vec2::ZERO, c));
        }
        self.mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// Box centred on `center` in the local space of `m`, lit per face.
    /// `glow` skips the lighting (lamps, head and tail lights).
    pub fn cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, c: Color, glow: bool) {
        let h = size * 0.5;
        const FACES: [(Vec3, Vec3, Vec3); 6] = [
            (Vec3::Y, Vec3::X, Vec3::Z),
            (Vec3::NEG_Y, Vec3::Z, Vec3::X),
            (Vec3::X, Vec3::Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Y, Vec3::Z),
            (Vec3::Z, Vec3::Y, Vec3::X),
            (Vec3::NEG_Z, Vec3::X, Vec3::Y),
        ];
        for (n, u, v) in FACES {
            let fc = center + n * h;
            let (u, v) = (u * h, v * h);
            let col = if glow { c } else { self.light.shade(c, m.transform_vector3(n).normalize()) };
            self.quad(
                [
                    m.transform_point3(fc - u - v),
                    m.transform_point3(fc + u - v),
                    m.transform_point3(fc + u + v),
                    m.transform_point3(fc - u + v),
                ],
                col,
            );
        }
    }

    /// Cylinder (a cone when `r_top` is 0) along the local Y axis, from `base` up.
    #[allow(clippy::too_many_arguments)]
    pub fn cylinder(&mut self, m: &Mat4, base: Vec3, r_bottom: f32, r_top: f32, height: f32, sides: usize, c: Color, caps: bool) {
        let top = base + Vec3::Y * height;
        let up = self.light.shade(c, m.transform_vector3(Vec3::Y).normalize());
        let down = self.light.shade(c, m.transform_vector3(Vec3::NEG_Y).normalize());
        for i in 0..sides {
            let a0 = i as f32 / sides as f32 * TAU;
            let a1 = (i + 1) as f32 / sides as f32 * TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p0 = base + vec3(s0 * r_bottom, 0.0, c0 * r_bottom);
            let p1 = base + vec3(s1 * r_bottom, 0.0, c1 * r_bottom);
            let p2 = top + vec3(s1 * r_top, 0.0, c1 * r_top);
            let p3 = top + vec3(s0 * r_top, 0.0, c0 * r_top);
            let am = (a0 + a1) * 0.5;
            let n = vec3(am.sin(), (r_bottom - r_top) / height.max(1e-3), am.cos()).normalize();
            let col = self.light.shade(c, m.transform_vector3(n).normalize());
            self.quad([m.transform_point3(p0), m.transform_point3(p1), m.transform_point3(p2), m.transform_point3(p3)], col);
            if caps {
                if r_top > 0.0 {
                    self.tri([m.transform_point3(top), m.transform_point3(p3), m.transform_point3(p2)], up);
                }
                if r_bottom > 0.0 {
                    self.tri([m.transform_point3(base), m.transform_point3(p1), m.transform_point3(p0)], down);
                }
            }
        }
    }

    /// A grid of points already lit, `cols` round (the last column joins the
    /// first) by `rows`, each point one vertex shared by the quads round it.
    pub fn ring_grid(&mut self, cols: usize, rows: usize, at: impl Fn(usize, usize) -> (Vec3, Color)) {
        if self.mesh.vertices.len() + cols * rows > MAX_VERTS || self.mesh.indices.len() + cols * (rows - 1) * 6 > MAX_INDICES {
            self.flush();
        }
        let base = self.mesh.vertices.len();
        for r in 0..rows {
            for c in 0..cols {
                let (p, col) = at(c, r);
                self.mesh.vertices.push(Vertex::new2(p, Vec2::ZERO, with_alpha(col, col.a * self.fade)));
            }
        }
        let i = |c: usize, r: usize| (base + r * cols + c % cols) as u16;
        for r in 0..rows - 1 {
            for c in 0..cols {
                self.mesh.indices.extend_from_slice(&[i(c, r), i(c + 1, r), i(c + 1, r + 1), i(c, r), i(c + 1, r + 1), i(c, r + 1)]);
            }
        }
    }

    /// Cylinder or cone like `cylinder`, shaded smoothly round its sides (no
    /// facets); `bottom` closes its base.
    #[allow(clippy::too_many_arguments)]
    pub fn cone(&mut self, m: &Mat4, base: Vec3, r_bottom: f32, r_top: f32, height: f32, sides: usize, c: Color, bottom: bool) {
        let light = self.light;
        let top = base + Vec3::Y * height;
        let slope = (r_bottom - r_top) / height.max(1e-3);
        let shade = |a: f32| light.shade(c, m.transform_vector3(vec3(a.sin(), slope, a.cos())).normalize_or_zero());
        let down = light.shade(c, m.transform_vector3(Vec3::NEG_Y).normalize_or_zero());
        self.ring_grid(sides, 2, |i, r| {
            let a = i as f32 / sides as f32 * TAU;
            let (sn, cs) = a.sin_cos();
            let p = if r == 0 { base + vec3(sn * r_bottom, 0.0, cs * r_bottom) } else { top + vec3(sn * r_top, 0.0, cs * r_top) };
            (m.transform_point3(p), shade(a))
        });
        if bottom && r_bottom > 0.0 {
            let centre = m.transform_point3(base);
            self.ring_grid(sides, 2, |i, r| {
                let (sn, cs) = (i as f32 / sides as f32 * TAU).sin_cos();
                (if r == 0 { centre } else { m.transform_point3(base + vec3(sn * r_bottom, 0.0, cs * r_bottom)) }, down)
            });
        }
    }

    /// A rounded lump (foliage, a bush, a boulder): an ellipsoid of radii
    /// `size` round `center`, its surface pushed in and out by up to `rough`
    /// (`seed` picks where), shaded smoothly.
    pub fn blob(&mut self, m: &Mat4, center: Vec3, size: Vec3, rough: f32, seed: u32, c: Color) {
        const SECTORS: usize = 9;
        const RINGS: usize = 5;
        let light = self.light;
        let bump = |s: usize, r: usize| -> f32 {
            if r == 0 || r == RINGS {
                return 1.0;
            }
            let mut h = ((s % SECTORS) as u32).wrapping_mul(0x9E37_79B1) ^ (r as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
            h ^= h >> 15;
            h = h.wrapping_mul(0x2C1B_3C6D);
            h ^= h >> 12;
            1.0 + rough * ((h & 0xFFFF) as f32 / 65535.0 - 0.5)
        };
        self.ring_grid(SECTORS, RINGS + 1, |s, r| {
            let lat = -FRAC_PI_2 + PI * r as f32 / RINGS as f32;
            let lon = TAU * s as f32 / SECTORS as f32;
            let d = vec3(lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos());
            let n = (d / size).normalize_or_zero();
            (m.transform_point3(center + d * size * bump(s, r)), light.shade(c, m.transform_vector3(n).normalize_or_zero()))
        });
    }

    /// A surface over a disc, shaded smoothly: `pos(s, k)` is its point at
    /// sector s (of `sectors`, round) on ring k, from 0 (the top, one point)
    /// to `rings` (the foot); `paint(point, normal)` its colour there.
    pub fn relief(&mut self, m: &Mat4, sectors: usize, rings: usize, pos: impl Fn(usize, usize) -> Vec3, paint: impl Fn(Vec3, Vec3) -> Color) {
        let mut grid = Vec::with_capacity((rings + 1) * sectors);
        for k in 0..=rings {
            for s in 0..sectors {
                grid.push(pos(s, k));
            }
        }
        let at = |s: usize, k: usize| grid[k.min(rings) * sectors + s % sectors];
        let mut shaded = Vec::with_capacity(grid.len());
        for k in 0..=rings {
            for s in 0..sectors {
                let p = at(s, k);
                let n = if k == 0 {
                    Vec3::Y
                } else {
                    let around = at(s + 1, k) - at(s + sectors - 1, k);
                    let down = at(s, k + 1) - at(s, k - 1);
                    let n = around.cross(down).normalize_or_zero();
                    // outward and up
                    if n.dot(vec3(p.x, 0.0, p.z).normalize_or_zero() + Vec3::Y * 0.5) < 0.0 { -n } else { n }
                };
                shaded.push((m.transform_point3(p), self.light.shade(paint(p, n), m.transform_vector3(n).normalize_or_zero())));
            }
        }
        self.ring_grid(sectors, rings + 1, |s, k| shaded[k * sectors + s]);
    }

    /// Flat disc on the ground (light pools, shadows), `segments` slices.
    pub fn disc(&mut self, center: Vec3, radius: f32, segments: usize, inner: Color, outer: Color) {
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * TAU;
            let a1 = (i + 1) as f32 / segments as f32 * TAU;
            let p0 = center + vec3(a0.sin() * radius, 0.0, a0.cos() * radius);
            let p1 = center + vec3(a1.sin() * radius, 0.0, a1.cos() * radius);
            self.tri_colors([center, p0, p1], [inner, outer, outer]);
        }
    }

    pub fn tri_colors(&mut self, p: [Vec3; 3], c: [Color; 3]) {
        if self.mesh.vertices.len() + 3 > MAX_VERTS || self.mesh.indices.len() + 3 > MAX_INDICES {
            self.flush();
        }
        let base = self.mesh.vertices.len() as u16;
        for k in 0..3 {
            self.mesh.vertices.push(Vertex::new2(p[k], Vec2::ZERO, with_alpha(c[k], c[k].a * self.fade)));
        }
        self.mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
}

/// Soft round sprite for smoke, dust and light glows.
pub fn soft_sprite() -> Texture2D {
    let size = 64u16;
    let mut img = Image::gen_image_color(size, size, Color::new(1.0, 1.0, 1.0, 0.0));
    for y in 0..size as u32 {
        for x in 0..size as u32 {
            let dx = (x as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / size as f32 * 2.0 - 1.0;
            let a = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            img.set_pixel(x, y, Color::new(1.0, 1.0, 1.0, a * a));
        }
    }
    Texture2D::from_image(&img)
}

/// Camera-facing squares (smoke, dust, glows), drawn back to front.
pub struct Billboards {
    items: Vec<(Vec3, f32, Color)>,
}

impl Billboards {
    pub fn new() -> Billboards {
        Billboards { items: Vec::new() }
    }

    pub fn push(&mut self, pos: Vec3, size: f32, c: Color) {
        self.items.push((pos, size, c));
    }

    pub fn draw(&mut self, cam: &Camera3D, tex: &Texture2D) {
        if self.items.is_empty() {
            return;
        }
        let fwd = (cam.target - cam.position).normalize();
        let right = fwd.cross(cam.up).normalize_or_zero();
        let up = right.cross(fwd);
        // nothing behind the camera; then back to front (distances are never
        // negative, so their bits sort like the numbers)
        let eye = cam.position;
        self.items.retain(|it| (it.0 - eye).dot(fwd) > -it.1);
        self.items.sort_by_cached_key(|it| std::cmp::Reverse(it.0.distance_squared(eye).to_bits()));
        for chunk in self.items.chunks(MAX_INDICES / 6) {
            let mut mesh = Mesh {
                vertices: Vec::with_capacity(chunk.len() * 4),
                indices: Vec::with_capacity(chunk.len() * 6),
                texture: Some(tex.clone()),
            };
            for &(p, s, c) in chunk {
                let (r, u) = (right * s * 0.5, up * s * 0.5);
                let base = mesh.vertices.len() as u16;
                mesh.vertices.push(Vertex::new2(p - r - u, vec2(0.0, 1.0), c));
                mesh.vertices.push(Vertex::new2(p + r - u, vec2(1.0, 1.0), c));
                mesh.vertices.push(Vertex::new2(p + r + u, vec2(1.0, 0.0), c));
                mesh.vertices.push(Vertex::new2(p - r + u, vec2(0.0, 0.0), c));
                mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            draw_mesh(&mesh);
        }
        self.items.clear();
    }
}

// ------------------------------------------------------------------ text

thread_local! {
    // loaded once and kept for the whole program, so TextParams can borrow it
    static FONT: Cell<Option<&'static Font>> = const { Cell::new(None) };
}

/// Loads the UI font (DejaVu Sans Bold, it has every French accent).
pub fn load_font() {
    let bytes = include_bytes!("../../assets/DejaVuSans-Bold.ttf");
    if let Ok(mut f) = load_ttf_font_from_bytes(bytes) {
        f.set_filter(FilterMode::Linear);
        let f: &'static Font = Box::leak(Box::new(f));
        FONT.with(|cell| cell.set(Some(f)));
    }
}

/// Glyphs are drawn from sizes 2 px apart (24 px and up: 4 px), stretched a
/// little to the size asked: half as many glyphs to rasterise the first time
/// a screen shows, so no stutter when a race begins.
fn params(size: f32, color: Color) -> TextParams<'static> {
    let size = size.max(1.0);
    let step = if size >= 24.0 { 4.0 } else { 2.0 };
    let base = (size / step).round().max(1.0) * step;
    TextParams { font: FONT.with(|c| c.get()), font_size: base as u16, font_scale: size / base, color, ..Default::default() }
}

pub fn text_width(s: &str, size: f32) -> f32 {
    let p = params(size, WHITE);
    measure_text(s, p.font, p.font_size, p.font_scale).width
}

/// Text with a soft drop shadow, `y` is the baseline.
pub fn text(s: &str, x: f32, y: f32, size: f32, c: Color) {
    draw_text_ex(s, x + 2.0, y + 2.0, params(size, Color::new(0.0, 0.0, 0.0, 0.5 * c.a)));
    draw_text_ex(s, x, y, params(size, c));
}

pub fn text_center(s: &str, cx: f32, y: f32, size: f32, c: Color) {
    text(s, cx - text_width(s, size) * 0.5, y, size, c);
}

pub fn text_right(s: &str, right: f32, y: f32, size: f32, c: Color) {
    text(s, right - text_width(s, size), y, size, c);
}

pub fn fmt_time(t: f32) -> String {
    let m = (t / 60.0).floor() as u32;
    format!("{}:{:06.3}", m, t - m as f32 * 60.0)
}

pub fn fmt_money(n: u32) -> String {
    fmt_points(n) + " $"
}

/// A number with its thousands apart: "12 345".
pub fn fmt_points(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// Rounded-looking panel: a dark translucent rectangle with a thin top line.
pub fn panel(x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    // the top right corner cut off
    let c = (12.0 * (screen_height() / 900.0).clamp(0.7, 1.6)).min(h * 0.3).min(w * 0.3);
    let fill = Color::new(0.02, 0.03, 0.06, alpha);
    let v = |px: f32, py: f32| Vertex::new2(vec3(px, py, 0.0), Vec2::ZERO, fill);
    draw_mesh(&Mesh {
        vertices: vec![v(x, y), v(x + w - c, y), v(x + w, y + c), v(x + w, y + h), v(x, y + h)],
        indices: vec![0, 1, 2, 0, 2, 3, 0, 3, 4],
        texture: None,
    });
    let line = Color::new(1.0, 1.0, 1.0, 0.12 * alpha / 0.6);
    draw_rectangle(x, y, w - c, 2.0, line);
    draw_line(x + w - c, y + 1.0, x + w, y + c + 1.0, 2.0, line);
}

// ------------------------------------------------------------------ alpha fix-up

/// Forces the window's alpha channel to 1 at the end of the frame: translucent
/// HUD panels and smoke would otherwise leave see-through areas with some
/// compositors (and in screenshots).
pub struct OpaqueAlpha {
    material: Option<Material>,
}

impl OpaqueAlpha {
    const VERTEX: &'static str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
}
"#;
    const FRAGMENT: &'static str = r#"#version 100
precision lowp float;
void main() {
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
}
"#;

    pub fn new() -> OpaqueAlpha {
        let material = load_material(
            ShaderSource::Glsl { vertex: Self::VERTEX, fragment: Self::FRAGMENT },
            MaterialParams {
                pipeline_params: PipelineParams { color_write: (false, false, false, true), ..Default::default() },
                ..Default::default()
            },
        )
        .ok();
        OpaqueAlpha { material }
    }

    pub fn apply(&self) {
        if let Some(m) = &self.material {
            set_default_camera();
            gl_use_material(m);
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), WHITE);
            gl_use_default_material();
            // a draw with the default pipeline restores glColorMask, otherwise
            // the next frame's clear would only clear the alpha channel
            draw_rectangle(0.0, 0.0, 1.0, 1.0, Color::new(0.0, 0.0, 0.0, 0.0));
        }
    }
}
