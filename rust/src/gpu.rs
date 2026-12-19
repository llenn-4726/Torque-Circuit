//! Geometry kept on the graphics card: the scenery of a circuit (baked once,
//! drawn with distance fog) and the car models (built once per look, lit per
//! pixel, with the sky reflected in the paint and the glass). Drawn with
//! miniquad between macroquad's own batches.

use macroquad::miniquad::{
    BlendFactor, BlendState, BlendValue, BufferLayout, BufferSource, BufferType, BufferUsage, Bindings, Comparison, Equation, PassAction, Pipeline, PipelineParams, ShaderMeta, ShaderSource,
    UniformBlockLayout, UniformDesc, UniformType, UniformsSource, VertexAttribute, VertexFormat,
};
use macroquad::prelude::{Camera, Camera3D, Color, Mat4, Mesh, Vec3};
use crate::gfx::Fog;
use macroquad::window::get_internal_gl;
use std::cell::OnceCell;

// ------------------------------------------------------------------ data

/// A scenery vertex: its place and its colour, lit when baked.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SceneVertex {
    pub pos: [f32; 3],
    pub color: [u8; 4],
}

/// A car vertex, in car space: place, normal, colour and material
/// (gloss, metal, lamp group, clear coat; each 0..255).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CarVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [u8; 4],
    pub mat: [u8; 4],
}

/// Lamp groups of the car material: they glow when their lamps are on.
pub const LAMP_HEAD: u8 = 1;
pub const LAMP_TAIL: u8 = 2;
// group 3 is always lit (the shader keeps it for glowing parts)
/// Paint groups: the colour and finish come from the uniforms when the car is
/// drawn, so a new colour needs no new mesh. The gradient mixes the body and
/// the second colour by the vertex colour's red channel.
pub const PAINT_BODY: u8 = 4;
pub const PAINT_SECOND: u8 = 5;
pub const PAINT_RIM: u8 = 6;
pub const PAINT_FADE: u8 = 7;
/// Bare carbon fibre: the shader weaves it.
pub const CARBON: u8 = 8;

/// Scenery baked on the CPU, to be sent to the graphics card on its first
/// draw: one list of triangles cut in groups drawn or skipped together.
#[derive(Default)]
pub struct SceneData {
    pub vertices: Vec<SceneVertex>,
    pub indices: Vec<u32>,
    /// first index and index count of each group
    pub groups: Vec<(u32, u32)>,
}

impl SceneData {
    /// Appends what a batch captured as one more group; returns its number.
    pub fn add_group(&mut self, meshes: Vec<Mesh>) -> usize {
        let first = self.indices.len() as u32;
        for m in meshes {
            let base = self.vertices.len() as u32;
            self.vertices.extend(m.vertices.iter().map(|v| SceneVertex { pos: v.position.to_array(), color: v.color }));
            self.indices.extend(m.indices.iter().map(|&i| base + i as u32));
        }
        self.groups.push((first, self.indices.len() as u32 - first));
        self.groups.len() - 1
    }
}

// ------------------------------------------------------------------ buffers

/// Triangles stored on the graphics card (freed with it).
pub struct GpuMesh {
    bindings: Bindings,
    pub count: i32,
}

impl GpuMesh {
    pub fn new<V>(vertices: &[V], indices: &[u32]) -> GpuMesh {
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let vb = ctx.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(vertices));
        let ib = ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(indices));
        GpuMesh { bindings: Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: vec![] }, count: indices.len() as i32 }
    }
}

/// False once the window is closing: what is left on the graphics card goes with it.
static GL_ALIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Called before the program ends (the looks kept for the cars are freed after it).
pub fn shutdown() {
    GL_ALIVE.store(false, std::sync::atomic::Ordering::Relaxed);
}

impl Drop for GpuMesh {
    fn drop(&mut self) {
        if !GL_ALIVE.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let ctx = unsafe { get_internal_gl() }.quad_context;
        ctx.delete_buffer(self.bindings.vertex_buffers[0]);
        ctx.delete_buffer(self.bindings.index_buffer);
    }
}

/// The scenery of a world on the graphics card, with its groups.
pub struct Scenery {
    mesh: GpuMesh,
    groups: Vec<(u32, u32)>,
}

impl Scenery {
    pub fn upload(data: &SceneData) -> Scenery {
        Scenery { mesh: GpuMesh::new(&data.vertices, &data.indices), groups: data.groups.clone() }
    }
}

/// Starts drawing with miniquad: macroquad's queued drawing goes first.
fn begin() -> &'static mut dyn macroquad::miniquad::RenderingBackend {
    let mut gl = unsafe { get_internal_gl() };
    gl.flush();
    let ctx = gl.quad_context;
    let (w, h) = macroquad::miniquad::window::screen_size();
    ctx.begin_default_pass(PassAction::Nothing);
    ctx.apply_viewport(0, 0, w as i32, h as i32);
    ctx.apply_scissor_rect(0, 0, w as i32, h as i32);
    ctx
}

// ------------------------------------------------------------------ fog

fn rgb4(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

fn v4(v: Vec3, w: f32) -> [f32; 4] {
    [v.x, v.y, v.z, w]
}

// ------------------------------------------------------------------ scenery pipeline

const SCENE_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec4 color0;
varying lowp vec4 color;
varying highp float dist;
uniform mat4 mvp;
uniform vec4 cam;
void main() {
    gl_Position = mvp * vec4(position, 1.0);
    color = color0 / 255.0;
    dist = length(position - cam.xyz);
}
"#;

const SCENE_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying highp float dist;
uniform vec4 fog_color;
uniform vec4 fog_range;
void main() {
    float f = clamp((dist - fog_range.x) / max(fog_range.y - fog_range.x, 1.0), 0.0, 1.0) * fog_range.z;
    gl_FragColor = vec4(mix(color.rgb, fog_color.rgb, f), color.a);
}
"#;

#[repr(C)]
struct SceneUniforms {
    mvp: [f32; 16],
    cam: [f32; 4],
    fog_color: [f32; 4],
    fog_range: [f32; 4],
}

fn blend() -> Option<BlendState> {
    Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha)))
}

thread_local! {
    static SCENE_PIPELINE: OnceCell<Option<Pipeline>> = const { OnceCell::new() };
    static CAR_PIPELINE: OnceCell<Option<Pipeline>> = const { OnceCell::new() };
}

fn scene_pipeline() -> Option<Pipeline> {
    SCENE_PIPELINE.with(|cell| {
        *cell.get_or_init(|| {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let meta = ShaderMeta {
                images: vec![],
                uniforms: UniformBlockLayout {
                    uniforms: vec![
                        UniformDesc::new("mvp", UniformType::Mat4),
                        UniformDesc::new("cam", UniformType::Float4),
                        UniformDesc::new("fog_color", UniformType::Float4),
                        UniformDesc::new("fog_range", UniformType::Float4),
                    ],
                },
            };
            let shader = ctx.new_shader(ShaderSource::Glsl { vertex: SCENE_VERTEX, fragment: SCENE_FRAGMENT }, meta);
            let shader = match shader {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("shader du décor : {e:?}");
                    return None;
                }
            };
            Some(ctx.new_pipeline(
                &[BufferLayout { stride: std::mem::size_of::<SceneVertex>() as i32, ..Default::default() }],
                &[VertexAttribute::new("position", VertexFormat::Float3), VertexAttribute::new("color0", VertexFormat::Byte4)],
                shader,
                PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, color_blend: blend(), ..Default::default() },
            ))
        })
    })
}

/// Draws the groups of the scenery picked by `shown`, in the fog.
pub fn draw_scenery(scenery: &Scenery, camera: &Camera3D, fog: &Fog, shown: impl Fn(usize) -> bool) {
    let Some(pipeline) = scene_pipeline() else { return };
    let ctx = begin();
    ctx.apply_pipeline(&pipeline);
    ctx.apply_bindings(&scenery.mesh.bindings);
    let u = SceneUniforms {
        mvp: camera.matrix().to_cols_array(),
        cam: v4(camera.position, 1.0),
        fog_color: rgb4(fog.color),
        fog_range: [fog.start, fog.end, fog.max, 0.0],
    };
    ctx.apply_uniforms(UniformsSource::table(&u));
    // neighbouring groups go in one call
    let mut run: Option<(u32, u32)> = None;
    for (k, &(first, count)) in scenery.groups.iter().enumerate() {
        if count == 0 || !shown(k) {
            continue;
        }
        run = match run {
            Some((f, c)) if f + c == first => Some((f, c + count)),
            Some((f, c)) => {
                ctx.draw(f as i32, c as i32, 1);
                Some((first, count))
            }
            None => Some((first, count)),
        };
    }
    if let Some((f, c)) = run {
        ctx.draw(f as i32, c as i32, 1);
    }
    ctx.end_render_pass();
}

// ------------------------------------------------------------------ car pipeline

const CAR_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec3 normal;
attribute vec4 color0;
attribute vec4 material;
varying lowp vec4 color;
varying mediump vec4 mat;
varying highp vec3 world;
varying mediump vec3 nrm;
varying highp vec3 obj;
varying mediump vec3 obj_n;
uniform mat4 mvp;
uniform mat4 model;
void main() {
    vec4 w = model * vec4(position, 1.0);
    world = w.xyz;
    nrm = (model * vec4(normal, 0.0)).xyz;
    obj = position;
    obj_n = normal;
    color = color0 / 255.0;
    mat = material / 255.0;
    gl_Position = mvp * w;
}
"#;

const CAR_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying mediump vec4 mat;
varying highp vec3 world;
varying mediump vec3 nrm;
varying highp vec3 obj;
varying mediump vec3 obj_n;
uniform vec4 cam;
uniform vec4 sun_dir;
uniform vec4 sun_color;
uniform vec4 sky_up;
uniform vec4 sky_down;
uniform vec4 env_top;
uniform vec4 env_horizon;
uniform vec4 env_ground;
uniform vec4 lamps;
uniform vec4 head_color;
uniform vec4 fog_color;
uniform vec4 fog_range;
uniform vec4 paint_color;
uniform vec4 second_color;
uniform vec4 rim_color;
uniform vec4 finish;
void main() {
    vec3 n = normalize(nrm);
    vec3 v = normalize(cam.xyz - world);
    // thin parts are seen from both sides
    if (dot(n, v) < 0.0) n = -n;
    float gloss = mat.x;
    float metal = mat.y;
    float coat = mat.w;
    vec3 base = color.rgb;
    float group = floor(mat.z * 255.0 + 0.5);
    float effect = 0.0;
    if (group > 3.5 && group < 7.5) {
        // the paints: colour and finish of this car
        if (group == 4.0) base = paint_color.rgb;
        else if (group == 5.0) base = second_color.rgb;
        else if (group == 6.0) base = rim_color.rgb;
        else base = mix(paint_color.rgb, second_color.rgb, color.r);
        if (group != 6.0) {
            gloss = finish.x;
            metal = finish.y;
            coat = finish.z;
            effect = finish.w;
        }
    }
    if (group == 8.0) {
        // carbon fibre: a weave of tows 1.5 cm wide, each with a sheen across it,
        // laid on the side of the car the surface faces most
        vec3 an = abs(obj_n);
        highp vec2 uv = an.y > max(an.x, an.z) ? obj.xz : (an.x > an.z ? obj.zy : obj.xy);
        highp vec2 q = uv * 66.0;
        vec2 cell = floor(q);
        vec2 f = q - cell;
        float way = mod(cell.x + cell.y, 2.0);
        float across = way < 0.5 ? f.y : f.x;
        // too fine to see from afar: an even sheen instead
        float near = clamp((10.0 - length(world - cam.xyz)) / 6.0, 0.0, 1.0);
        base *= mix(0.92, 0.5 + sin(across * 3.14159) * (way < 0.5 ? 0.95 : 0.65), near);
    }
    float facing = max(dot(n, v), 0.0);
    if (effect > 1.0) {
        // colour shift: the second colour shows at grazing angles
        base = mix(base, second_color.rgb, pow(1.0 - facing, 1.6));
    }
    float ndl = dot(n, sun_dir.xyz);
    float diff = max(ndl, 0.0) * sun_dir.w;
    vec3 amb = mix(sky_down.rgb, sky_up.rgb, n.y * 0.5 + 0.5) * sun_color.w;
    vec3 lit = base * (amb + diff * sun_color.rgb) * (1.0 - metal * 0.8);
    // the sky and the ground seen in the paint, sharper on glossy parts
    vec3 r = reflect(-v, n);
    vec3 sky = mix(env_horizon.rgb, env_top.rgb, sqrt(max(r.y, 0.0)));
    vec3 ground = mix(env_horizon.rgb * 0.55, env_ground.rgb, clamp(-r.y * 5.0, 0.0, 1.0));
    float edge = clamp(r.y * mix(3.0, 40.0, gloss) + 0.5, 0.0, 1.0);
    vec3 env = mix(ground, sky, edge);
    float fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    float k = max(coat * fres * (0.35 + 0.65 * gloss), metal * (0.45 + 0.5 * gloss));
    vec3 col = mix(lit, env * mix(vec3(1.0), base * 1.25, metal), k);
    // the sun's highlight
    vec3 h = normalize(sun_dir.xyz + v);
    float shine = exp2(1.0 + gloss * 9.0);
    float spec = pow(max(dot(n, h), 0.0), shine) * gloss * (0.15 + 0.85 * max(coat, metal)) * step(0.0, ndl);
    col += sun_color.rgb * sun_dir.w * spec * (1.0 + gloss * 2.0);
    if (effect > 0.0 && effect < 1.0) {
        // pearl: a cool shimmer toward the edges
        float g = pow(1.0 - facing, 2.0) * effect;
        col = mix(col, col * vec3(0.86, 0.98, 1.22) + vec3(0.05, 0.05, 0.08), g);
    }
    // lamps
    if (group == 1.0) {
        col = mix(col, head_color.rgb * 1.3, lamps.x);
    } else if (group == 2.0) {
        col = mix(col, vec3(1.0, 0.13, 0.08) * (0.7 + 0.5 * lamps.z), max(lamps.y, lamps.z));
    } else if (group == 3.0) {
        col = base;
    }
    float f = clamp((length(world - cam.xyz) - fog_range.x) / max(fog_range.y - fog_range.x, 1.0), 0.0, 1.0) * fog_range.z;
    gl_FragColor = vec4(mix(col, fog_color.rgb, f), color.a * cam.w);
}
"#;

const CAR_UNIFORMS: [(&str, UniformType); 18] = [
    ("mvp", UniformType::Mat4),
    ("model", UniformType::Mat4),
    ("cam", UniformType::Float4),
    ("sun_dir", UniformType::Float4),
    ("sun_color", UniformType::Float4),
    ("sky_up", UniformType::Float4),
    ("sky_down", UniformType::Float4),
    ("env_top", UniformType::Float4),
    ("env_horizon", UniformType::Float4),
    ("env_ground", UniformType::Float4),
    ("lamps", UniformType::Float4),
    ("head_color", UniformType::Float4),
    ("fog_color", UniformType::Float4),
    ("fog_range", UniformType::Float4),
    ("paint_color", UniformType::Float4),
    ("second_color", UniformType::Float4),
    ("rim_color", UniformType::Float4),
    ("finish", UniformType::Float4),
];

#[repr(C)]
struct CarUniforms {
    mvp: [f32; 16],
    model: [f32; 16],
    cam: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_up: [f32; 4],
    sky_down: [f32; 4],
    env_top: [f32; 4],
    env_horizon: [f32; 4],
    env_ground: [f32; 4],
    lamps: [f32; 4],
    head_color: [f32; 4],
    fog_color: [f32; 4],
    fog_range: [f32; 4],
    paint_color: [f32; 4],
    second_color: [f32; 4],
    rim_color: [f32; 4],
    finish: [f32; 4],
}

fn car_pipeline() -> Option<Pipeline> {
    CAR_PIPELINE.with(|cell| {
        *cell.get_or_init(|| {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let meta = ShaderMeta { images: vec![], uniforms: UniformBlockLayout { uniforms: CAR_UNIFORMS.iter().map(|(n, t)| UniformDesc::new(n, *t)).collect() } };
            let shader = match ctx.new_shader(ShaderSource::Glsl { vertex: CAR_VERTEX, fragment: CAR_FRAGMENT }, meta) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("shader des voitures : {e:?}");
                    return None;
                }
            };
            Some(ctx.new_pipeline(
                &[BufferLayout { stride: std::mem::size_of::<CarVertex>() as i32, ..Default::default() }],
                &[
                    VertexAttribute::new("position", VertexFormat::Float3),
                    VertexAttribute::new("normal", VertexFormat::Float3),
                    VertexAttribute::new("color0", VertexFormat::Byte4),
                    VertexAttribute::new("material", VertexFormat::Byte4),
                ],
                shader,
                PipelineParams { depth_test: Comparison::LessOrEqual, depth_write: true, color_blend: blend(), ..Default::default() },
            ))
        })
    })
}

/// The light around the cars: the sun, the ambient light from the sky and the
/// ground, what the paint reflects, and the fog.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub sun_dir: Vec3,
    pub sun: f32,
    pub sun_color: Vec3,
    pub ambient: f32,
    pub sky_up: Vec3,
    pub sky_down: Vec3,
    pub env_top: Color,
    pub env_horizon: Color,
    pub env_ground: Color,
    pub fog: Fog,
}

impl Env {
    /// The photo studio of the garage: soft light boxes above, a dark floor.
    pub fn studio(night: bool) -> Env {
        let (amb, sun, top, horizon) = if night {
            (0.22, 0.2, Color::new(0.1, 0.11, 0.15, 1.0), Color::new(0.06, 0.07, 0.09, 1.0))
        } else {
            (0.55, 0.55, Color::new(0.95, 0.96, 0.98, 1.0), Color::new(0.58, 0.6, 0.64, 1.0))
        };
        Env {
            sun_dir: Vec3::new(0.4, 0.8, 0.45).normalize(),
            sun,
            sun_color: Vec3::ONE,
            ambient: amb,
            sky_up: Vec3::ONE,
            sky_down: Vec3::splat(0.7),
            env_top: top,
            env_horizon: horizon,
            env_ground: Color::new(0.16, 0.165, 0.18, 1.0),
            fog: Fog { color: Color::new(0.0, 0.0, 0.0, 1.0), start: 1.0e5, end: 2.0e5, max: 0.0 },
        }
    }
}

/// How the lamps of one car glow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lamps {
    /// headlights: 0 off .. 1 lit
    pub head: f32,
    /// tail lights (night)
    pub tail: f32,
    /// brake lights
    pub brake: f32,
    pub head_color: Color,
}

/// The paints of one car: body, second colour, rims, and the body's finish
/// (gloss, metal, clear coat, effect: see `cars::FINISHES`).
#[derive(Clone, Copy, Debug)]
pub struct Paints {
    pub body: Color,
    pub second: Color,
    pub rim: Color,
    pub finish: [f32; 4],
}

impl Default for Paints {
    fn default() -> Self {
        Paints { body: Color::new(0.8, 0.8, 0.8, 1.0), second: Color::new(0.1, 0.1, 0.1, 1.0), rim: Color::new(0.8, 0.81, 0.84, 1.0), finish: [0.82, 0.0, 1.0, 0.0] }
    }
}

/// Several parts of one car drawn in a row with the same light.
pub struct CarDraw {
    ctx: &'static mut dyn macroquad::miniquad::RenderingBackend,
    u: CarUniforms,
}

impl CarDraw {
    /// Starts drawing car parts (None without a working shader).
    pub fn begin(mvp: &Mat4, eye: Vec3, env: &Env, lamps: &Lamps, paints: &Paints, alpha: f32) -> Option<CarDraw> {
        let pipeline = car_pipeline()?;
        let ctx = begin();
        ctx.apply_pipeline(&pipeline);
        let u = CarUniforms {
            mvp: mvp.to_cols_array(),
            model: Mat4::IDENTITY.to_cols_array(),
            cam: v4(eye, alpha),
            sun_dir: v4(env.sun_dir, env.sun),
            sun_color: v4(env.sun_color, env.ambient),
            sky_up: v4(env.sky_up, 0.0),
            sky_down: v4(env.sky_down, 0.0),
            env_top: rgb4(env.env_top),
            env_horizon: rgb4(env.env_horizon),
            env_ground: rgb4(env.env_ground),
            lamps: [lamps.head, lamps.tail, lamps.brake, 0.0],
            head_color: rgb4(lamps.head_color),
            fog_color: rgb4(env.fog.color),
            fog_range: [env.fog.start, env.fog.end, env.fog.max, 0.0],
            paint_color: rgb4(paints.body),
            second_color: rgb4(paints.second),
            rim_color: rgb4(paints.rim),
            finish: paints.finish,
        };
        Some(CarDraw { ctx, u })
    }

    /// One part, placed by `model` (car space to world).
    pub fn part(&mut self, mesh: &GpuMesh, model: &Mat4) {
        if mesh.count == 0 {
            return;
        }
        self.u.model = model.to_cols_array();
        self.ctx.apply_bindings(&mesh.bindings);
        self.ctx.apply_uniforms(UniformsSource::table(&self.u));
        self.ctx.draw(0, mesh.count, 1);
    }
}

impl Drop for CarDraw {
    fn drop(&mut self) {
        self.ctx.end_render_pass();
    }
}
