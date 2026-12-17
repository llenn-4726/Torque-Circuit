//! The cars, their upgrades, their 3D models (as data), their looks and their stats.

use crate::physics::{Car, CarParams, Input, Surface};
use serde::{Deserialize, Serialize};
use macroquad::math::{vec2, vec3, Vec2, Vec3};

pub const PART_COUNT: usize = 5;
pub const MAX_LEVEL: usize = 3;
pub const PART_NAMES: [&str; PART_COUNT] = ["Moteur", "Turbo / Transmission", "Pneus", "Freins", "Suspensions"];
/// What each part gives, and what it costs besides the money.
pub const PART_EFFECTS: [&str; PART_COUNT] = [
    "+ vitesse de pointe   ·   - plus lourd (+20 kg par niveau)",
    "+ accélération   ·   - plus lourd (+10 kg), patine plus facilement",
    "+ adhérence sur le bitume   ·   - un peu de vitesse et de motricité sur la terre",
    "- distance de freinage   ·   - un peu plus lourd (+6 kg)",
    "+ stabilité en virage sur le bitume   ·   - moins à l'aise sur la terre",
];
/// Price of levels 1, 2 and 3 of each part.
pub const PART_PRICES: [[u32; MAX_LEVEL]; PART_COUNT] = [
    // priced by what level 3 saves per lap (balance_report in ai.rs):
    // tyres the most, then suspension, engine, turbo, brakes; 17 800 $ for a full car
    [500, 1100, 2200],
    [400, 900, 1800],
    [700, 1400, 2800],
    [300, 600, 1300],
    [500, 1100, 2200],
];

/// Chassis preparations, one per loadout: 0 is neutral.
pub const TUNES: [&str; 3] = ["Polyvalent", "Asphalte", "Terre"];
pub const TUNE_EFFECTS: [&str; 3] = [
    "Réglage d'origine, bon partout",
    "Plus bas et plus ferme : + adhérence sur le bitume, - sur la terre et l'herbe",
    "Plus haut et plus souple : + motricité sur la terre, - adhérence sur le bitume",
];

/// Body colours offered in the garage (RGB).
pub const PAINTS: [(u8, u8, u8); 10] = [
    (240, 92, 36),
    (220, 30, 45),
    (250, 200, 30),
    (40, 170, 90),
    (30, 120, 230),
    (120, 60, 200),
    (240, 240, 240),
    (35, 35, 40),
    (0, 190, 200),
    (255, 110, 170),
];
pub const PAINT_NAMES: [&str; 10] = ["Orange", "Rouge", "Jaune", "Vert", "Bleu", "Violet", "Blanc", "Noir", "Turquoise", "Rose"];

/// Number of cars (`specs()`).
pub const CAR_COUNT: usize = 6;

/// Where the secondary paint goes.
pub const DESIGNS: [&str; 5] = ["D'origine", "Unie", "Bandes", "Bicolore", "Rallye"];
/// Rim styles: the car's own, or a spoke count, or a solid gravel wheel.
pub const RIM_STYLES: [&str; 4] = ["D'origine", "5 branches", "Multibranches", "Pleine (terre)"];
/// Rim colours; `None` keeps the car's own, the last one takes the body paint.
pub const RIM_COLORS: [(&str, Option<(u8, u8, u8)>); 7] = [
    ("D'origine", None),
    ("Argent", Some((205, 208, 215))),
    ("Noir", Some((28, 28, 32))),
    ("Or", Some((214, 170, 60))),
    ("Blanc", Some((240, 240, 240))),
    ("Bronze", Some((150, 100, 55))),
    ("Couleur carrosserie", None),
];
/// Headlight colours.
pub const LIGHTS: [(&str, (u8, u8, u8)); 4] = [("Halogène", (255, 240, 205)), ("Xénon", (215, 232, 255)), ("Jaune", (255, 205, 80)), ("Bleuté", (170, 200, 255))];

/// How a car looks besides its main paint: all indices, 0 is the car's own look.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Livery {
    /// 0: a shade that shows on the paint, else `PAINTS[paint2 - 1]`
    pub paint2: usize,
    /// `DESIGNS`
    pub design: usize,
    /// `RIM_STYLES`
    pub rims: usize,
    /// `RIM_COLORS`
    pub rim_color: usize,
    /// `LIGHTS`
    pub lights: usize,
}

impl Livery {
    /// Brings every index back into its table.
    pub fn sanitized(self) -> Livery {
        Livery {
            paint2: self.paint2.min(PAINTS.len()),
            design: self.design.min(DESIGNS.len() - 1),
            rims: self.rims.min(RIM_STYLES.len() - 1),
            rim_color: self.rim_color.min(RIM_COLORS.len() - 1),
            lights: self.lights.min(LIGHTS.len() - 1),
        }
    }

    /// A varied look for AI driver `k`.
    pub fn for_ai(k: usize) -> Livery {
        Livery { paint2: [0, 7, 3, 0, 8, 1][k % 6], design: [0, 4, 2, 3, 0, 4][k % 6], rims: [0, 3, 1, 0, 2, 3][k % 6], rim_color: [0, 4, 2, 0, 3, 1][k % 6], lights: [0, 2, 1, 0, 2, 1][k % 6] }
    }

    pub fn secondary_name(&self) -> &'static str {
        if self.paint2 == 0 { "Auto (contraste)" } else { PAINT_NAMES[(self.paint2 - 1) % PAINTS.len()] }
    }
}

/// Which colour a model part takes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Paint,
    Dark,
    Glass,
    Chrome,
    Stripe,
    Head,
    Tail,
}

/// One box of a car model, in car space (x = left, y = up, z = forward).
pub struct ModelBox {
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub role: Role,
}

const fn b(center: [f32; 3], size: [f32; 3], role: Role) -> ModelBox {
    ModelBox { center, size, role }
}

/// One cross-section of a lofted car shape, in car space: on each side three
/// points, from the sill (0) by the shoulder (1) to the edge of the top (2);
/// `y` heights, `w` half widths.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub z: f32,
    pub y: [f32; 3],
    pub w: [f32; 3],
}

const fn st(z: f32, y: [f32; 3], w: [f32; 3]) -> Station {
    Station { z, y, w }
}

/// A car's look: a body and a cabin lofted through cross-sections (front to
/// back), boxes for the lamps and the trim, and the wheel style. The
/// proportions follow real cars of each class (no real model is copied).
pub struct CarModel {
    pub body: &'static [Station],
    /// sides in glass up to the shoulder, then the roof rail; the top in glass where it is steep
    pub cabin: &'static [Station],
    pub details: &'static [ModelBox],
    /// two stripes along the top: from this offset to that one on each side of the middle
    pub stripes: Option<(f32, f32)>,
    /// door cuts on the body sides (z)
    pub seams: &'static [f32],
    /// pillars across the side windows (z)
    pub pillars: &'static [f32],
    pub pillar: Role,
    pub spokes: usize,
    /// a solid wheel (gravel rally style) instead of spokes
    pub dish: bool,
    pub rim: Role,
    /// red brake callipers behind the spokes
    pub caliper: bool,
    /// the lip around the wheel arches: colour and width
    pub lip: (Role, f32),
    /// a spare wheel on the tailgate: centre and radius
    pub spare: Option<([f32; 3], f32)>,
}

impl CarModel {
    /// The lofted section at `z` (clamped to the ends).
    pub fn body_at(&self, z: f32) -> Station {
        section_at(self.body, z)
    }

    pub fn cabin_at(&self, z: f32) -> Station {
        section_at(self.cabin, z)
    }

    /// From the middle to the front or back end, whichever is further.
    pub fn half_length(&self) -> f32 {
        let body = self.body.iter().map(|s| s.z.abs()).fold(0.0, f32::max);
        self.details.iter().map(|d| d.center[2].abs() + d.size[2] * 0.5).fold(body, f32::max)
    }

    pub fn half_width(&self) -> f32 {
        self.body.iter().map(|s| s.w[0].max(s.w[1])).fold(0.0, f32::max)
    }

    /// Height of the top of the body (bonnet and boot), for the cameras.
    pub fn deck(&self) -> f32 {
        self.body.iter().map(|s| s.y[2]).fold(0.0, f32::max)
    }
}

fn section_at(list: &[Station], z: f32) -> Station {
    let first = list[0];
    let last = list[list.len() - 1];
    if z >= first.z {
        return first;
    }
    if z <= last.z {
        return last;
    }
    let k = list.iter().position(|s| s.z < z).unwrap_or(1).max(1);
    let (a, c) = (list[k - 1], list[k]);
    let t = (a.z - z) / (a.z - c.z);
    let mix = |u: [f32; 3], v: [f32; 3]| [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t, u[2] + (v[2] - u[2]) * t];
    Station { z, y: mix(a.y, c.y), w: mix(a.w, c.w) }
}

pub struct CarSpec {
    pub name: &'static str,
    pub class: &'static str,
    pub description: &'static str,
    pub base: CarParams,
    pub wheel_radius: f32,
    pub wheel_width: f32,
    pub half_track: f32,
    /// body roll per m/s² of lateral acceleration (rad)
    pub roll: f32,
    pub default_paint: usize,
    pub model: &'static CarModel,
}

const LYNX_BODY: &[Station] = &[
    st(2.19, [0.22, 0.42, 0.52], [0.7, 0.74, 0.6]),
    st(2.05, [0.17, 0.52, 0.62], [0.84, 0.86, 0.7]),
    st(1.22, [0.17, 0.64, 0.72], [0.88, 0.9, 0.74]),
    st(0.55, [0.17, 0.72, 0.8], [0.88, 0.89, 0.76]),
    st(-0.6, [0.17, 0.76, 0.84], [0.88, 0.9, 0.76]),
    st(-1.28, [0.18, 0.79, 0.88], [0.89, 0.91, 0.74]),
    st(-1.95, [0.22, 0.78, 0.86], [0.86, 0.86, 0.7]),
    st(-2.19, [0.28, 0.72, 0.82], [0.8, 0.8, 0.66]),
];

const LYNX_CABIN: &[Station] = &[
    st(0.58, [0.8, 0.8, 0.8], [0.76, 0.74, 0.7]),
    st(-0.2, [0.82, 1.21, 1.27], [0.8, 0.7, 0.62]),
    st(-0.95, [0.84, 1.19, 1.25], [0.8, 0.7, 0.62]),
    st(-1.85, [0.86, 0.86, 0.87], [0.72, 0.7, 0.66]),
];

const LYNX_DETAILS: &[ModelBox] = &[
    b([0.55, 0.46, 2.18], [0.3, 0.08, 0.06], Role::Head),
    b([-0.55, 0.46, 2.18], [0.3, 0.08, 0.06], Role::Head),
    b([0.0, 0.3, 2.18], [0.9, 0.12, 0.06], Role::Dark),
    b([0.0, 0.2, 2.12], [1.5, 0.04, 0.18], Role::Dark),
    b([0.58, 0.66, -2.2], [0.36, 0.08, 0.05], Role::Tail),
    b([-0.58, 0.66, -2.2], [0.36, 0.08, 0.05], Role::Tail),
    b([0.0, 0.34, -2.18], [1.3, 0.12, 0.08], Role::Dark),
    b([0.0, 0.5, -2.205], [0.42, 0.11, 0.03], Role::Chrome),
    b([0.35, 0.3, -2.21], [0.1, 0.08, 0.1], Role::Chrome),
    b([-0.35, 0.3, -2.21], [0.1, 0.08, 0.1], Role::Chrome),
    b([0.0, 0.98, -1.98], [1.5, 0.04, 0.26], Role::Paint),
    b([0.45, 0.92, -1.98], [0.04, 0.1, 0.1], Role::Dark),
    b([-0.45, 0.92, -1.98], [0.04, 0.1, 0.1], Role::Dark),
    b([0.92, 0.88, 0.45], [0.12, 0.08, 0.16], Role::Paint),
    b([-0.92, 0.88, 0.45], [0.12, 0.08, 0.16], Role::Paint),
    b([0.895, 0.21, -0.03], [0.04, 0.06, 1.7], Role::Dark),
    b([-0.895, 0.21, -0.03], [0.04, 0.06, 1.7], Role::Dark),
];

const LYNX_MODEL: CarModel = CarModel {
    body: LYNX_BODY,
    cabin: LYNX_CABIN,
    details: LYNX_DETAILS,
    stripes: Some((0.12, 0.3)),
    seams: &[0.5, -0.62],
    pillars: &[],
    pillar: Role::Paint,
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: true,
    lip: (Role::Paint, 0.05),
    spare: None,
};

const BISON_BODY: &[Station] = &[
    st(2.4, [0.24, 0.52, 0.7], [0.88, 0.92, 0.8]),
    st(2.25, [0.2, 0.7, 0.8], [0.94, 0.96, 0.84]),
    st(1.3, [0.2, 0.76, 0.84], [0.95, 0.96, 0.84]),
    st(0.25, [0.2, 0.8, 0.88], [0.95, 0.96, 0.85]),
    st(-1.4, [0.21, 0.84, 0.92], [0.95, 0.97, 0.84]),
    st(-2.2, [0.24, 0.84, 0.93], [0.93, 0.94, 0.82]),
    st(-2.4, [0.3, 0.78, 0.9], [0.9, 0.9, 0.8]),
];

const BISON_CABIN: &[Station] = &[
    st(0.25, [0.88, 0.88, 0.88], [0.84, 0.82, 0.8]),
    st(-0.45, [0.9, 1.3, 1.37], [0.88, 0.8, 0.74]),
    st(-1.3, [0.92, 1.3, 1.36], [0.88, 0.8, 0.74]),
    st(-1.85, [0.93, 0.93, 0.94], [0.84, 0.82, 0.78]),
];

const BISON_DETAILS: &[ModelBox] = &[
    b([0.0, 0.58, 2.41], [1.4, 0.22, 0.05], Role::Dark),
    b([0.58, 0.6, 2.42], [0.16, 0.14, 0.04], Role::Head),
    b([-0.58, 0.6, 2.42], [0.16, 0.14, 0.04], Role::Head),
    b([0.76, 0.6, 2.42], [0.14, 0.13, 0.04], Role::Head),
    b([-0.76, 0.6, 2.42], [0.14, 0.13, 0.04], Role::Head),
    b([0.0, 0.36, 2.44], [1.86, 0.12, 0.1], Role::Chrome),
    b([0.0, 0.4, -2.44], [1.86, 0.12, 0.1], Role::Chrome),
    b([0.0, 0.9, 1.25], [0.56, 0.14, 0.9], Role::Dark),
    b([0.0, 0.72, -2.42], [1.5, 0.1, 0.04], Role::Tail),
    b([0.0, 0.95, -2.3], [1.56, 0.05, 0.16], Role::Paint),
    b([0.52, 0.3, -2.42], [0.12, 0.1, 0.2], Role::Chrome),
    b([-0.52, 0.3, -2.42], [0.12, 0.1, 0.2], Role::Chrome),
    b([1.0, 0.98, 0.15], [0.1, 0.08, 0.14], Role::Chrome),
    b([-1.0, 0.98, 0.15], [0.1, 0.08, 0.14], Role::Chrome),
];

const BISON_MODEL: CarModel = CarModel {
    body: BISON_BODY,
    cabin: BISON_CABIN,
    details: BISON_DETAILS,
    stripes: Some((0.1, 0.3)),
    seams: &[0.22, -1.08],
    pillars: &[-1.15],
    pillar: Role::Paint,
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: false,
    lip: (Role::Paint, 0.05),
    spare: None,
};

const RIDGE_BODY: &[Station] = &[
    st(2.2, [0.45, 0.95, 1.1], [0.86, 0.9, 0.8]),
    st(2.05, [0.42, 1.08, 1.18], [0.92, 0.95, 0.86]),
    st(1.35, [0.42, 1.12, 1.2], [0.93, 0.95, 0.86]),
    st(0.95, [0.42, 1.14, 1.22], [0.93, 0.95, 0.87]),
    st(-1.35, [0.42, 1.16, 1.22], [0.93, 0.95, 0.88]),
    st(-2.05, [0.45, 1.16, 1.22], [0.92, 0.94, 0.88]),
    st(-2.2, [0.5, 1.14, 1.2], [0.9, 0.92, 0.86]),
];

const RIDGE_CABIN: &[Station] = &[
    st(0.95, [1.22, 1.22, 1.22], [0.88, 0.88, 0.84]),
    st(0.35, [1.22, 1.74, 1.8], [0.9, 0.86, 0.82]),
    st(-2.05, [1.22, 1.74, 1.8], [0.9, 0.86, 0.82]),
    st(-2.15, [1.2, 1.72, 1.78], [0.9, 0.86, 0.82]),
];

const RIDGE_DETAILS: &[ModelBox] = &[
    b([0.0, 0.85, 2.21], [1.2, 0.3, 0.05], Role::Dark),
    b([0.0, 0.92, 2.235], [1.2, 0.04, 0.03], Role::Chrome),
    b([0.0, 0.8, 2.235], [1.2, 0.04, 0.03], Role::Chrome),
    b([0.66, 0.98, 2.215], [0.3, 0.14, 0.05], Role::Head),
    b([-0.66, 0.98, 2.215], [0.3, 0.14, 0.05], Role::Head),
    b([0.0, 0.52, 2.24], [1.8, 0.16, 0.14], Role::Dark),
    b([0.0, 0.4, 2.1], [1.0, 0.05, 0.4], Role::Chrome),
    b([0.8, 1.0, -2.215], [0.18, 0.34, 0.05], Role::Tail),
    b([-0.8, 1.0, -2.215], [0.18, 0.34, 0.05], Role::Tail),
    b([0.0, 0.58, -2.24], [1.84, 0.16, 0.12], Role::Dark),
    b([0.7, 1.84, -0.85], [0.05, 0.06, 2.4], Role::Dark),
    b([-0.7, 1.84, -0.85], [0.05, 0.06, 2.4], Role::Dark),
    b([0.0, 1.86, 0.0], [1.45, 0.04, 0.05], Role::Dark),
    b([0.0, 1.86, -1.6], [1.45, 0.04, 0.05], Role::Dark),
    b([1.02, 1.32, 0.85], [0.1, 0.14, 0.18], Role::Dark),
    b([-1.02, 1.32, 0.85], [0.1, 0.14, 0.18], Role::Dark),
    b([0.95, 0.4, 0.0], [0.12, 0.05, 1.6], Role::Dark),
    b([-0.95, 0.4, 0.0], [0.12, 0.05, 1.6], Role::Dark),
];

const RIDGE_MODEL: CarModel = CarModel {
    body: RIDGE_BODY,
    cabin: RIDGE_CABIN,
    details: RIDGE_DETAILS,
    stripes: None,
    seams: &[0.33, -0.78],
    pillars: &[-0.75, -1.55],
    pillar: Role::Dark,
    spokes: 6,
    dish: false,
    rim: Role::Dark,
    caliper: false,
    lip: (Role::Dark, 0.09),
    spare: Some(([0.0, 1.25, -2.33], 0.38)),
};

const VORTEX_BODY: &[Station] = &[
    st(2.02, [0.22, 0.45, 0.58], [0.78, 0.82, 0.66]),
    st(1.9, [0.18, 0.58, 0.7], [0.88, 0.9, 0.76]),
    st(1.2, [0.18, 0.68, 0.8], [0.9, 0.92, 0.78]),
    st(0.6, [0.18, 0.74, 0.86], [0.9, 0.92, 0.78]),
    st(-1.2, [0.18, 0.78, 0.9], [0.91, 0.93, 0.8]),
    st(-1.8, [0.2, 0.8, 0.92], [0.9, 0.92, 0.78]),
    st(-2.0, [0.26, 0.78, 0.9], [0.84, 0.86, 0.74]),
];

const VORTEX_CABIN: &[Station] = &[
    st(0.6, [0.86, 0.86, 0.86], [0.8, 0.78, 0.74]),
    st(-0.15, [0.88, 1.36, 1.42], [0.84, 0.74, 0.66]),
    st(-1.55, [0.9, 1.36, 1.42], [0.84, 0.74, 0.66]),
    st(-1.92, [0.92, 1.0, 1.02], [0.8, 0.76, 0.7]),
];

const VORTEX_DETAILS: &[ModelBox] = &[
    // lamps, grille, a pair of rally spot lamps in the bumper
    b([0.56, 0.6, 1.97], [0.34, 0.12, 0.06], Role::Head),
    b([-0.56, 0.6, 1.97], [0.34, 0.12, 0.06], Role::Head),
    b([0.0, 0.58, 1.98], [0.66, 0.14, 0.05], Role::Dark),
    b([0.3, 0.36, 2.04], [0.17, 0.17, 0.06], Role::Head),
    b([-0.3, 0.36, 2.04], [0.17, 0.17, 0.06], Role::Head),
    b([0.0, 0.2, 1.98], [1.56, 0.05, 0.22], Role::Dark),
    // bonnet vent, roof scoop, big wing on the hatch
    b([0.0, 0.82, 1.0], [0.6, 0.02, 0.34], Role::Dark),
    b([0.0, 1.45, -0.55], [0.32, 0.08, 0.32], Role::Dark),
    b([0.0, 1.5, -1.86], [1.46, 0.04, 0.3], Role::Paint),
    b([0.5, 1.43, -1.84], [0.04, 0.14, 0.14], Role::Dark),
    b([-0.5, 1.43, -1.84], [0.04, 0.14, 0.14], Role::Dark),
    // tail lamps, exhaust, mud flaps, mirrors
    b([0.66, 0.76, -2.0], [0.24, 0.12, 0.05], Role::Tail),
    b([-0.66, 0.76, -2.0], [0.24, 0.12, 0.05], Role::Tail),
    b([0.0, 0.36, -2.02], [1.5, 0.12, 0.06], Role::Dark),
    b([0.48, 0.26, -2.04], [0.12, 0.1, 0.1], Role::Chrome),
    b([0.78, 0.2, -1.72], [0.2, 0.28, 0.02], Role::Dark),
    b([-0.78, 0.2, -1.72], [0.2, 0.28, 0.02], Role::Dark),
    b([0.78, 0.2, 0.72], [0.2, 0.24, 0.02], Role::Dark),
    b([-0.78, 0.2, 0.72], [0.2, 0.24, 0.02], Role::Dark),
    b([0.94, 0.98, 0.45], [0.12, 0.09, 0.16], Role::Paint),
    b([-0.94, 0.98, 0.45], [0.12, 0.09, 0.16], Role::Paint),
    b([0.92, 0.23, -0.25], [0.04, 0.06, 1.6], Role::Dark),
    b([-0.92, 0.23, -0.25], [0.04, 0.06, 1.6], Role::Dark),
];

const VORTEX_MODEL: CarModel = CarModel {
    body: VORTEX_BODY,
    cabin: VORTEX_CABIN,
    details: VORTEX_DETAILS,
    stripes: Some((0.14, 0.32)),
    seams: &[0.55, -0.62],
    pillars: &[-0.95],
    pillar: Role::Dark,
    spokes: 6,
    dish: true,
    rim: Role::Chrome,
    caliper: true,
    lip: (Role::Paint, 0.07),
    spare: None,
};

const ASTER_BODY: &[Station] = &[
    st(1.95, [0.2, 0.38, 0.46], [0.76, 0.82, 0.7]),
    st(1.8, [0.16, 0.48, 0.56], [0.88, 0.92, 0.78]),
    st(1.0, [0.16, 0.6, 0.68], [0.92, 0.94, 0.8]),
    st(0.3, [0.16, 0.66, 0.74], [0.92, 0.94, 0.8]),
    st(-1.2, [0.16, 0.74, 0.84], [0.94, 0.97, 0.82]),
    st(-1.8, [0.18, 0.76, 0.86], [0.92, 0.94, 0.8]),
    st(-1.95, [0.24, 0.74, 0.84], [0.86, 0.88, 0.76]),
];

const ASTER_CABIN: &[Station] = &[
    st(0.95, [0.66, 0.66, 0.66], [0.82, 0.8, 0.74]),
    st(0.0, [0.72, 1.12, 1.17], [0.86, 0.72, 0.62]),
    st(-0.6, [0.76, 1.12, 1.17], [0.86, 0.72, 0.62]),
    st(-1.3, [0.82, 0.86, 0.88], [0.84, 0.8, 0.74]),
];

const ASTER_DETAILS: &[ModelBox] = &[
    // slim lamps, a pod of four spot lamps on the nose
    b([0.55, 0.5, 1.93], [0.32, 0.07, 0.05], Role::Head),
    b([-0.55, 0.5, 1.93], [0.32, 0.07, 0.05], Role::Head),
    b([0.0, 0.6, 1.5], [0.98, 0.06, 0.1], Role::Dark),
    b([0.13, 0.68, 1.55], [0.17, 0.17, 0.07], Role::Head),
    b([-0.13, 0.68, 1.55], [0.17, 0.17, 0.07], Role::Head),
    b([0.37, 0.68, 1.55], [0.17, 0.17, 0.07], Role::Head),
    b([-0.37, 0.68, 1.55], [0.17, 0.17, 0.07], Role::Head),
    b([0.0, 0.26, 1.92], [1.4, 0.1, 0.08], Role::Dark),
    // louvres over the engine, a ducktail, side air intakes
    b([0.0, 0.86, -1.35], [1.0, 0.02, 0.07], Role::Dark),
    b([0.0, 0.87, -1.5], [1.0, 0.02, 0.07], Role::Dark),
    b([0.0, 0.88, -1.65], [1.0, 0.02, 0.07], Role::Dark),
    b([0.0, 0.96, -1.88], [1.66, 0.04, 0.22], Role::Paint),
    b([0.6, 0.91, -1.86], [0.04, 0.08, 0.12], Role::Dark),
    b([-0.6, 0.91, -1.86], [0.04, 0.08, 0.12], Role::Dark),
    b([0.95, 0.5, -0.55], [0.04, 0.18, 0.42], Role::Dark),
    b([-0.95, 0.5, -0.55], [0.04, 0.18, 0.42], Role::Dark),
    // round tail lamps, twin exhausts, mirrors
    b([0.6, 0.6, -1.96], [0.2, 0.14, 0.05], Role::Tail),
    b([-0.6, 0.6, -1.96], [0.2, 0.14, 0.05], Role::Tail),
    b([0.0, 0.3, -1.96], [1.5, 0.12, 0.06], Role::Dark),
    b([0.2, 0.3, -2.0], [0.1, 0.09, 0.1], Role::Chrome),
    b([-0.2, 0.3, -2.0], [0.1, 0.09, 0.1], Role::Chrome),
    b([0.9, 0.82, 0.55], [0.12, 0.08, 0.14], Role::Paint),
    b([-0.9, 0.82, 0.55], [0.12, 0.08, 0.14], Role::Paint),
];

const ASTER_MODEL: CarModel = CarModel {
    body: ASTER_BODY,
    cabin: ASTER_CABIN,
    details: ASTER_DETAILS,
    stripes: Some((0.08, 0.24)),
    seams: &[0.85, -0.45],
    pillars: &[],
    pillar: Role::Paint,
    spokes: 8,
    dish: false,
    rim: Role::Chrome,
    caliper: true,
    lip: (Role::Paint, 0.08),
    spare: None,
};

const KESTREL_BODY: &[Station] = &[
    st(2.05, [0.26, 0.5, 0.62], [0.76, 0.8, 0.7]),
    st(1.98, [0.22, 0.62, 0.7], [0.8, 0.83, 0.74]),
    st(1.0, [0.22, 0.66, 0.74], [0.81, 0.83, 0.76]),
    st(0.55, [0.22, 0.68, 0.76], [0.81, 0.83, 0.76]),
    st(-1.3, [0.22, 0.7, 0.78], [0.81, 0.83, 0.76]),
    st(-1.95, [0.24, 0.7, 0.78], [0.8, 0.82, 0.74]),
    st(-2.05, [0.3, 0.66, 0.76], [0.78, 0.8, 0.72]),
];

const KESTREL_CABIN: &[Station] = &[
    st(0.55, [0.78, 0.78, 0.78], [0.76, 0.74, 0.72]),
    st(0.0, [0.8, 1.3, 1.36], [0.78, 0.7, 0.64]),
    st(-1.0, [0.8, 1.3, 1.36], [0.78, 0.7, 0.64]),
    st(-1.45, [0.8, 0.8, 0.8], [0.76, 0.74, 0.72]),
];

const KESTREL_DETAILS: &[ModelBox] = &[
    // four round lamps, grille, chrome bumpers, two big spot lamps
    b([0.42, 0.56, 2.04], [0.16, 0.16, 0.05], Role::Head),
    b([-0.42, 0.56, 2.04], [0.16, 0.16, 0.05], Role::Head),
    b([0.62, 0.56, 2.04], [0.16, 0.16, 0.05], Role::Head),
    b([-0.62, 0.56, 2.04], [0.16, 0.16, 0.05], Role::Head),
    b([0.0, 0.56, 2.05], [0.56, 0.16, 0.04], Role::Dark),
    b([0.0, 0.34, 2.08], [1.66, 0.08, 0.08], Role::Chrome),
    b([0.22, 0.5, 2.12], [0.2, 0.2, 0.07], Role::Head),
    b([-0.22, 0.5, 2.12], [0.2, 0.2, 0.07], Role::Head),
    b([0.0, 0.38, -2.08], [1.66, 0.08, 0.08], Role::Chrome),
    // tail lamps, flared arches, mud flaps, mirrors, exhaust
    b([0.58, 0.58, -2.06], [0.3, 0.1, 0.04], Role::Tail),
    b([-0.58, 0.58, -2.06], [0.3, 0.1, 0.04], Role::Tail),
    b([0.78, 0.2, -1.62], [0.2, 0.26, 0.02], Role::Dark),
    b([-0.78, 0.2, -1.62], [0.2, 0.26, 0.02], Role::Dark),
    b([0.86, 0.86, 0.5], [0.1, 0.07, 0.12], Role::Chrome),
    b([-0.86, 0.86, 0.5], [0.1, 0.07, 0.12], Role::Chrome),
    b([-0.45, 0.24, -2.08], [0.08, 0.08, 0.12], Role::Chrome),
    b([0.0, 1.37, -0.5], [1.3, 0.03, 0.9], Role::Stripe),
];

const KESTREL_MODEL: CarModel = CarModel {
    body: KESTREL_BODY,
    cabin: KESTREL_CABIN,
    details: KESTREL_DETAILS,
    stripes: None,
    seams: &[0.45, -0.75],
    pillars: &[-0.55],
    pillar: Role::Paint,
    spokes: 8,
    dish: false,
    rim: Role::Chrome,
    caliper: false,
    lip: (Role::Paint, 0.04),
    spare: None,
};

pub fn specs() -> [CarSpec; CAR_COUNT] {
    [
        CarSpec {
            name: "Lynx S",
            class: "Sportive légère",
            description: "Légère et précise, elle vire à plat et freine tard.",
            base: CarParams {
                mass: 1080.0,
                inertia: 1500.0,
                cg_front: 1.22,
                cg_rear: 1.28,
                cg_height: 0.40,
                mu_front: 1.10,
                mu_rear: 1.20,
                power: 126_000.0,
                max_drive: 8_000.0,
                reverse_drive: 3_500.0,
                brake_force: 10_400.0,
                brake_front: 0.70,
                transfer_grip: 0.5,
                drag: 0.44,
                rolling: 13.0,
                drive_front: 0.0,
                max_steer: 0.58,
                steer_falloff: 0.014,
                steer_rate: 3.8,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.0,
                engine_brake: 500.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.26,
            half_track: 0.80,
            roll: 0.0045,
            default_paint: 0,
            model: &LYNX_MODEL,
        },
        CarSpec {
            name: "Bison V8",
            class: "Muscle car",
            description: "Un V8 énorme : il pousse fort en ligne droite et l'arrière décroche vite.",
            base: CarParams {
                mass: 1450.0,
                inertia: 2400.0,
                cg_front: 1.30,
                cg_rear: 1.40,
                cg_height: 0.50,
                mu_front: 1.09,
                mu_rear: 1.14,
                power: 225_000.0,
                max_drive: 10_500.0,
                reverse_drive: 4_000.0,
                brake_force: 12_500.0,
                brake_front: 0.70,
                transfer_grip: 0.5,
                drag: 0.50,
                rolling: 15.0,
                drive_front: 0.0,
                max_steer: 0.55,
                steer_falloff: 0.016,
                steer_rate: 3.2,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.1,
                engine_brake: 600.0,
            },
            wheel_radius: 0.36,
            wheel_width: 0.30,
            half_track: 0.85,
            roll: 0.0065,
            default_paint: 1,
            model: &BISON_MODEL,
        },
        CarSpec {
            name: "Ridge 4x4",
            class: "Tout-terrain",
            description: "Quatre roues motrices et pneus à crampons : à l'aise sur la terre et le sable.",
            base: CarParams {
                mass: 1650.0,
                inertia: 2600.0,
                cg_front: 1.35,
                cg_rear: 1.35,
                cg_height: 0.75,
                mu_front: 0.96,
                mu_rear: 1.02,
                power: 165_000.0,
                max_drive: 11_000.0,
                reverse_drive: 4_500.0,
                brake_force: 12_000.0,
                brake_front: 0.70,
                transfer_grip: 0.5,
                drag: 0.62,
                rolling: 18.0,
                drive_front: 0.45,
                max_steer: 0.60,
                steer_falloff: 0.016,
                steer_rate: 3.2,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.85,
                engine_brake: 600.0,
            },
            wheel_radius: 0.46,
            wheel_width: 0.34,
            half_track: 0.86,
            roll: 0.0085,
            default_paint: 3,
            model: &RIDGE_MODEL,
        },
        CarSpec {
            name: "Vortex R4",
            class: "Rallye 4RM turbo",
            description: "Compacte, turbo et quatre roues motrices : la reine des spéciales.",
            base: CarParams {
                mass: 1230.0,
                inertia: 1700.0,
                cg_front: 1.20,
                cg_rear: 1.30,
                cg_height: 0.48,
                mu_front: 1.02,
                mu_rear: 1.06,
                power: 190_000.0,
                max_drive: 10_500.0,
                reverse_drive: 4_000.0,
                brake_force: 11_500.0,
                brake_front: 0.68,
                transfer_grip: 0.5,
                drag: 0.50,
                rolling: 14.0,
                drive_front: 0.40,
                max_steer: 0.55,
                steer_falloff: 0.015,
                steer_rate: 3.6,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.60,
                engine_brake: 550.0,
            },
            wheel_radius: 0.33,
            wheel_width: 0.26,
            half_track: 0.78,
            roll: 0.006,
            default_paint: 4,
            model: &VORTEX_MODEL,
        },
        CarSpec {
            name: "Aster B",
            class: "Coupé rallye moteur central",
            description: "Moteur central et propulsion : très puissante, l'arrière glisse au moindre écart.",
            base: CarParams {
                mass: 1100.0,
                inertia: 1550.0,
                cg_front: 1.30,
                cg_rear: 1.10,
                cg_height: 0.44,
                mu_front: 1.03,
                mu_rear: 1.12,
                power: 175_000.0,
                max_drive: 9_500.0,
                reverse_drive: 3_800.0,
                brake_force: 11_000.0,
                brake_front: 0.62,
                transfer_grip: 0.5,
                drag: 0.48,
                rolling: 13.0,
                drive_front: 0.0,
                max_steer: 0.58,
                steer_falloff: 0.015,
                steer_rate: 3.8,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.30,
                engine_brake: 550.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.28,
            half_track: 0.80,
            roll: 0.005,
            default_paint: 6,
            model: &ASTER_MODEL,
        },
        CarSpec {
            name: "Kestrel 1600",
            class: "Berline rallye classique",
            description: "Légère, propulsion, pneus étroits : elle se pilote au frein à main.",
            base: CarParams {
                mass: 960.0,
                inertia: 1350.0,
                cg_front: 1.20,
                cg_rear: 1.25,
                cg_height: 0.52,
                mu_front: 0.98,
                mu_rear: 1.00,
                power: 112_000.0,
                max_drive: 6_800.0,
                reverse_drive: 3_200.0,
                brake_force: 8_800.0,
                brake_front: 0.66,
                transfer_grip: 0.5,
                drag: 0.46,
                rolling: 12.0,
                drive_front: 0.0,
                max_steer: 0.60,
                steer_falloff: 0.013,
                steer_rate: 3.6,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.40,
                engine_brake: 450.0,
            },
            wheel_radius: 0.31,
            wheel_width: 0.20,
            half_track: 0.72,
            roll: 0.0075,
            default_paint: 2,
            model: &KESTREL_MODEL,
        },
    ]
}

/// The car table, built once.
pub fn all_specs() -> &'static [CarSpec; CAR_COUNT] {
    static SPECS: std::sync::OnceLock<[CarSpec; CAR_COUNT]> = std::sync::OnceLock::new();
    SPECS.get_or_init(specs)
}

/// Equipped upgrade level (0..=3) of each part.
pub type Levels = [usize; PART_COUNT];

/// Player settings that change the handling.
#[derive(Clone, Copy, Debug)]
pub struct Handling {
    /// 0..1, 0.5 = default progressive steering
    pub steer_sensitivity: f32,
    /// 0..1, counter-steer assist
    pub assist: f32,
}

impl Default for Handling {
    fn default() -> Self {
        Handling { steer_sensitivity: 0.5, assist: 0.75 }
    }
}

/// Physics parameters of a car with its upgrades (neutral preparation) and the player's settings.
pub fn build_params(spec: &CarSpec, levels: &Levels, handling: Handling) -> CarParams {
    build_tuned(spec, levels, 0, handling)
}

/// Physics parameters with a chassis preparation (`TUNES`). Each part has a
/// price besides the money: weight, top speed, or ease on loose ground.
pub fn build_tuned(spec: &CarSpec, levels: &Levels, tune: usize, handling: Handling) -> CarParams {
    let mut p = spec.base.clone();
    let l = |i: usize| levels[i] as f32;
    // engine: top speed, but a heavier car
    p.power *= 1.0 + 0.12 * l(0);
    p.mass += 20.0 * l(0);
    // turbo / transmission: acceleration (low-speed pull and mid-range power), a little weight
    p.max_drive *= 1.0 + 0.12 * l(1);
    p.power *= 1.0 + 0.04 * l(1);
    p.mass += 10.0 * l(1);
    // tyres: grip on paved roads; softer compounds roll harder and clog on dirt
    p.mu_front *= 1.0 + 0.05 * l(2);
    p.mu_rear *= 1.0 + 0.05 * l(2);
    p.rolling *= 1.0 + 0.06 * l(2);
    p.offroad -= 0.04 * l(2);
    // brakes
    p.brake_force *= 1.0 + 0.15 * l(3);
    p.mass += 6.0 * l(3);
    // suspension: less weight transfer, a little more grip in corners, more yaw
    // stability; stiffer, so less at ease on loose ground
    p.cg_height *= 1.0 - 0.12 * l(4);
    p.mu_front *= 1.0 + 0.015 * l(4);
    p.mu_rear *= 1.0 + 0.02 * l(4);
    p.inertia *= 1.0 + 0.04 * l(4);
    p.offroad -= 0.03 * l(4);
    // chassis preparation
    match tune {
        1 => {
            p.mu_front *= 1.03;
            p.mu_rear *= 1.03;
            p.cg_height *= 0.95;
            p.offroad *= 0.5;
        }
        2 => {
            p.offroad += 0.35;
            p.mu_front *= 0.96;
            p.mu_rear *= 0.96;
            p.cg_height *= 1.08;
            p.rolling *= 1.05;
        }
        _ => {}
    }
    p.offroad = p.offroad.clamp(0.0, 1.0);
    // settings: progressive steering (sensitivity 1 = sharp at speed) and assist
    p.steer_falloff *= 1.6 - 1.2 * handling.steer_sensitivity;
    p.counter_steer_assist = handling.assist;
    p
}

/// Measured performance, shown as bars and numbers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub top_speed_kmh: f32,
    pub zero_to_100: f32,
    pub braking_100_m: f32,
    /// steady lateral grip (g)
    pub grip_g: f32,
}

impl Stats {
    /// 0..1 bars: top speed, acceleration, handling, braking.
    pub fn bars(&self) -> [f32; 4] {
        [
            ((self.top_speed_kmh - 150.0) / 120.0).clamp(0.05, 1.0),
            ((9.0 - self.zero_to_100) / 6.5).clamp(0.05, 1.0),
            ((self.grip_g - 0.75) / 0.55).clamp(0.05, 1.0),
            ((60.0 - self.braking_100_m) / 30.0).clamp(0.05, 1.0),
        ]
    }
}

pub const STAT_NAMES: [&str; 4] = ["Vitesse max", "Accélération", "Maniabilité", "Freinage"];

/// Runs the car on a virtual test track (a few thousand physics steps).
pub fn measure(params: &CarParams) -> Stats {
    let dt = 1.0 / 240.0;
    let full = Input { throttle: 1.0, ..Default::default() };
    // acceleration and top speed
    let mut car = Car::new(Vec2::ZERO, 0.0, params.clone());
    let mut t = 0.0;
    let mut zero_to_100 = 99.0;
    while t < 60.0 {
        car.step(&full, Surface::ASPHALT, dt);
        t += dt;
        if zero_to_100 > 90.0 && car.speed() * 3.6 >= 100.0 {
            zero_to_100 = t;
        }
    }
    let top = car.speed() * 3.6;
    // braking from 100 km/h
    let mut car = Car::new(Vec2::ZERO, 0.0, params.clone());
    car.vel = vec2(0.0, 100.0 / 3.6);
    let brake = Input { brake: 1.0, ..Default::default() };
    let mut dist = 0.0;
    for _ in 0..(10.0 / dt) as usize {
        let before = car.pos;
        car.step(&brake, Surface::ASPHALT, dt);
        if car.local_velocity().0 <= 0.5 {
            break;
        }
        dist += car.pos.distance(before);
    }
    // grip: the tyres' peak lateral force over the weight (static loads)
    let wheelbase = params.cg_front + params.cg_rear;
    let mu = (params.mu_front * params.cg_rear + params.mu_rear * params.cg_front) / wheelbase;
    Stats { top_speed_kmh: top, zero_to_100, braking_100_m: dist, grip_g: mu }
}

pub fn paint(index: usize) -> (u8, u8, u8) {
    PAINTS[index % PAINTS.len()]
}

/// Wheel positions (x, z) in car space: FL, FR, RL, RR.
pub fn wheel_layout(spec: &CarSpec) -> [Vec3; 4] {
    let (f, r, t, y) = (spec.base.cg_front, spec.base.cg_rear, spec.half_track, spec.wheel_radius);
    [vec3(t, y, f), vec3(-t, y, f), vec3(t, y, -r), vec3(-t, y, -r)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cars_are_distinct_and_upgrades_help() {
        let specs = specs();
        let mut all = Vec::new();
        for s in &specs {
            let stock = measure(&build_params(s, &[0; PART_COUNT], Handling::default()));
            let maxed = measure(&build_params(s, &[MAX_LEVEL; PART_COUNT], Handling::default()));
            println!(
                "{:10} stock: {:5.1} km/h, 0-100 {:4.2} s, 100-0 {:4.1} m, grip {:.2} g | maxed: {:5.1} km/h, 0-100 {:4.2} s, 100-0 {:4.1} m, grip {:.2} g",
                s.name, stock.top_speed_kmh, stock.zero_to_100, stock.braking_100_m, stock.grip_g,
                maxed.top_speed_kmh, maxed.zero_to_100, maxed.braking_100_m, maxed.grip_g
            );
            assert!(maxed.top_speed_kmh > stock.top_speed_kmh + 5.0);
            assert!(maxed.zero_to_100 < stock.zero_to_100);
            assert!(maxed.braking_100_m < stock.braking_100_m);
            assert!(maxed.grip_g > stock.grip_g);
            all.push(stock);
        }
        // the muscle car is the fastest, the sports car handles best
        assert!(all[1].top_speed_kmh > all[0].top_speed_kmh);
        assert!(all[0].grip_g > all[1].grip_g);
    }
}
