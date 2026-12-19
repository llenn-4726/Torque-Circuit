//! The cars, their upgrades, their 3D models (as data), their looks and their stats.

use crate::models::{self, CarModel};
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
pub const CAR_COUNT: usize = 13;

/// Where the secondary paint goes.
pub const DESIGNS: [&str; 10] = ["D'origine", "Unie", "Bandes", "Bicolore", "Rallye", "Flammes", "Damier", "Éclair", "Dégradé", "Course"];
/// Rim styles: the car's own, or a spoke count, a solid gravel wheel, a
/// turbine, split spokes or a deep dish with a polished lip.
pub const RIM_STYLES: [&str; 7] = ["D'origine", "5 branches", "Multibranches", "Pleine (terre)", "Turbine", "6 doubles branches", "Jante à rebord"];
/// Paint finishes: (name, gloss, metal, clear coat, effect). Effect 0.5 is a
/// pearl shimmer, 2 a colour shift to the second paint at grazing angles.
pub const FINISHES: [(&str, f32, f32, f32, f32); 7] = [
    ("Brillant", 0.82, 0.0, 1.0, 0.0),
    ("Métallisé", 0.8, 0.45, 1.0, 0.0),
    ("Nacré", 0.86, 0.15, 1.0, 0.5),
    ("Caméléon", 0.84, 0.3, 1.0, 2.0),
    ("Satiné", 0.45, 0.1, 0.35, 0.0),
    ("Mat", 0.12, 0.0, 0.04, 0.0),
    ("Chromé", 0.97, 0.95, 0.0, 0.0),
];
/// Bonnets: the car's own, an air scoop, louvres, a power bulge, bare carbon.
pub const BONNETS: [&str; 5] = ["D'origine", "Prise d'air", "Ouïes", "Bossage", "Carbone"];
/// On the roof.
pub const ROOFS: [&str; 5] = ["D'origine", "Écope de toit", "Barres de toit", "Rampe de phares", "Toit carbone"];
/// Exhausts: the car's own or other tailpipes.
pub const EXHAUSTS: [&str; 5] = ["D'origine", "Double", "Quadruple", "Gros diamètre", "Sortie latérale"];
/// Ride heights: (name, body offset in m).
pub const HEIGHTS: [(&str, f32); 4] = [("D'origine", 0.0), ("Rabaissée", -0.035), ("Très basse", -0.065), ("Surélevée", 0.05)];
/// Wheel camber: (name, angle in rad, the top of the wheels in).
pub const CAMBERS: [(&str, f32); 3] = [("Droit", 0.0), ("Léger", 0.04), ("Prononcé", 0.1)];
/// Rim sizes: (name, share of the wheel's radius taken by the rim).
pub const RIM_SIZES: [(&str, f32); 3] = [("D'origine", 0.0), ("+1 pouce", 0.74), ("+2 pouces", 0.8)];
/// Window tints: (name, glass colour, gloss).
pub const TINTS: [(&str, (u8, u8, u8)); 5] = [("Claires", (10, 14, 18)), ("Teintées", (6, 8, 10)), ("Fumées", (3, 3, 4)), ("Miroir", (60, 66, 74)), ("Bleutées", (8, 16, 34))];
/// Tail light lenses.
pub const TAILS: [&str; 3] = ["Rouges", "Fumés", "Cristal"];
/// Underbody neon (`None`: off).
pub const NEONS: [(&str, Option<(u8, u8, u8)>); 7] = [
    ("Aucun", None),
    ("Bleu", Some((40, 120, 255))),
    ("Rouge", Some((255, 40, 40))),
    ("Vert", Some((40, 255, 110))),
    ("Violet", Some((180, 60, 255))),
    ("Blanc", Some((235, 240, 255))),
    ("Orange", Some((255, 140, 20))),
];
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
/// Highest race number.
pub const MAX_NUMBER: u8 = 99;
/// Headlight colours.
pub const LIGHTS: [(&str, (u8, u8, u8)); 4] = [("Halogène", (255, 240, 205)), ("Xénon", (215, 232, 255)), ("Jaune", (255, 205, 80)), ("Bleuté", (170, 200, 255))];

/// Wings: the car's own, none, or one of three; the bigger ones press the
/// rear onto the road at speed (and slow the car a little).
pub const WINGS: [&str; 5] = ["D'origine", "Aucun", "Becquet", "Aileron GT", "Aileron rallye"];
/// Body kits.
pub const KITS: [&str; 3] = ["D'origine", "Sport (jupes, lame, diffuseur)", "Large (extensions d'ailes)"];
/// Tyre sidewalls.
pub const TYRE_STYLES: [&str; 4] = ["D'origine", "Lettrage blanc", "Flanc blanc", "Liseré rouge"];
/// Engines: the car's own or a swap, with its price and what it changes.
pub const ENGINES: [(&str, u32, &str); 4] = [
    ("D'origine", 0, "Le moteur de série"),
    ("Atmosphérique pointu", 1500, "+ puissance en haut, monte vite dans les tours   ·   - moins de couple en bas"),
    ("Turbo gros débit", 2500, "+ couple et puissance, sifflement du turbo   ·   - plus lourd (+25 kg)"),
    ("V8 de course", 4000, "+ beaucoup de puissance, hurle jusqu'à 9 000 tr/min   ·   - lourd sur l'avant (+90 kg)"),
];
/// Brake calliper colours (`None`: the car's own; a car without callipers gets some).
pub const CALIPERS: [(&str, Option<(u8, u8, u8)>); 6] =
    [("D'origine", None), ("Rouge", Some((200, 25, 20))), ("Jaune", Some((240, 180, 20))), ("Bleu", Some((30, 90, 210))), ("Noir", Some((25, 25, 28))), ("Vert", Some((40, 160, 70)))];
/// Steering wheels, seen from the driver's seat.
pub const WHEELS: [&str; 4] = ["D'origine", "Sport", "Rallye (baquet)", "Papillon"];
/// Interiors, seen from the driver's seat.
pub const INTERIORS: [&str; 4] = ["Course (arceau)", "Route", "Cuir fauve", "Carbone"];

/// How a car looks besides its main paint: all indices, 0 is the car's own look.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
    /// race number on the doors, 0 for none
    pub number: u8,
    /// `WINGS`, `KITS`, `TYRE_STYLES`, `ENGINES`, `CALIPERS`, `WHEELS`, `INTERIORS`
    pub wing: usize,
    pub kit: usize,
    pub tyres: usize,
    pub engine: usize,
    pub calipers: usize,
    pub wheel: usize,
    pub interior: usize,
    /// colours of its own, 0 for none: `CUSTOM | 0xRRGGBB` for the body, the
    /// second paint and the rims
    pub body_rgb: u32,
    pub second_rgb: u32,
    pub rim_rgb: u32,
    /// `FINISHES`, `BONNETS`, `ROOFS`, `EXHAUSTS`, `HEIGHTS`, `CAMBERS`, `RIM_SIZES`, `TINTS`, `TAILS`, `NEONS`
    pub finish: usize,
    pub bonnet: usize,
    pub roof: usize,
    pub exhaust: usize,
    pub height: usize,
    pub camber: usize,
    pub rim_size: usize,
    pub tint: usize,
    pub tails: usize,
    pub neon: usize,
}

/// Marks a colour of the player's own in a livery (`Livery::body_rgb`...).
pub const CUSTOM: u32 = 1 << 24;

/// A colour of the player's own as (r, g, b), if the livery has one.
pub fn custom_rgb(c: u32) -> Option<(u8, u8, u8)> {
    (c & CUSTOM != 0).then(|| ((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

/// (r, g, b) as a colour of the player's own.
pub fn pack_rgb((r, g, b): (u8, u8, u8)) -> u32 {
    CUSTOM | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// Hue (0..360), saturation and value (0..1) to (r, g, b).
pub fn hsv_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let byte = |f: f32| ((f + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    (byte(r), byte(g), byte(b))
}

/// (r, g, b) to hue (0..360), saturation and value (0..1).
pub fn rgb_hsv((r, g, b): (u8, u8, u8)) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-6 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max > 0.0 { d / max } else { 0.0 }, max)
}

/// The body colour of a car: its own, or the palette's.
pub fn body_rgb(paint_index: usize, livery: &Livery) -> (u8, u8, u8) {
    custom_rgb(livery.body_rgb).unwrap_or_else(|| paint(paint_index))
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
            number: self.number.min(MAX_NUMBER),
            wing: self.wing.min(WINGS.len() - 1),
            kit: self.kit.min(KITS.len() - 1),
            tyres: self.tyres.min(TYRE_STYLES.len() - 1),
            engine: self.engine.min(ENGINES.len() - 1),
            calipers: self.calipers.min(CALIPERS.len() - 1),
            wheel: self.wheel.min(WHEELS.len() - 1),
            interior: self.interior.min(INTERIORS.len() - 1),
            body_rgb: self.body_rgb & (CUSTOM | 0xFF_FFFF),
            second_rgb: self.second_rgb & (CUSTOM | 0xFF_FFFF),
            rim_rgb: self.rim_rgb & (CUSTOM | 0xFF_FFFF),
            finish: self.finish.min(FINISHES.len() - 1),
            bonnet: self.bonnet.min(BONNETS.len() - 1),
            roof: self.roof.min(ROOFS.len() - 1),
            exhaust: self.exhaust.min(EXHAUSTS.len() - 1),
            height: self.height.min(HEIGHTS.len() - 1),
            camber: self.camber.min(CAMBERS.len() - 1),
            rim_size: self.rim_size.min(RIM_SIZES.len() - 1),
            tint: self.tint.min(TINTS.len() - 1),
            tails: self.tails.min(TAILS.len() - 1),
            neon: self.neon.min(NEONS.len() - 1),
        }
    }

    /// The same look without its colours and finish: what the mesh of the
    /// car depends on (the colours are given when it is drawn).
    pub fn shape(&self) -> Livery {
        let l = self.sanitized();
        // a painted rim and a polished one differ in the mesh, not their colours
        let rim_color = match l.rim_color {
            0 | 1 => l.rim_color,
            _ => 2,
        };
        Livery { paint2: 0, body_rgb: 0, second_rgb: 0, rim_rgb: 0, finish: 0, neon: 0, height: 0, camber: 0, rim_color: if l.rim_rgb != 0 { 2 } else { rim_color }, ..l }
    }

    /// A varied look for AI driver `k`.
    pub fn for_ai(k: usize) -> Livery {
        Livery {
            paint2: [0, 7, 3, 0, 8, 1][k % 6],
            design: [0, 4, 2, 3, 0, 4][k % 6],
            rims: [0, 3, 1, 0, 2, 3][k % 6],
            rim_color: [0, 4, 2, 0, 3, 1][k % 6],
            lights: [0, 2, 1, 0, 2, 1][k % 6],
            number: [7, 12, 3, 21, 9, 44][k % 6],
            wing: [0, 3, 0, 2, 4, 0][k % 6],
            kit: [0, 1, 2, 0, 1, 0][k % 6],
            tyres: [0, 1, 0, 3, 0, 2][k % 6],
            engine: 0,
            calipers: [0, 1, 2, 0, 3, 0][k % 6],
            wheel: 0,
            interior: 0,
            finish: [1, 0, 2, 1, 0, 4][k % 6],
            bonnet: [0, 2, 0, 1, 0, 3][k % 6],
            roof: [0, 0, 2, 0, 1, 0][k % 6],
            exhaust: [0, 1, 0, 3, 2, 0][k % 6],
            rim_size: [0, 1, 0, 2, 1, 0][k % 6],
            tint: [1, 0, 2, 1, 0, 2][k % 6],
            ..Livery::default()
        }
    }

    pub fn secondary_name(&self) -> &'static str {
        if self.paint2 == 0 { "Auto (contraste)" } else { PAINT_NAMES[(self.paint2 - 1) % PAINTS.len()] }
    }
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
                downforce: 0.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.26,
            half_track: 0.80,
            roll: 0.0045,
            default_paint: 0,
            model: &models::LYNX,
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
                downforce: 0.0,
            },
            wheel_radius: 0.36,
            wheel_width: 0.30,
            half_track: 0.85,
            roll: 0.0065,
            default_paint: 1,
            model: &models::BISON,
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
                downforce: 0.0,
            },
            wheel_radius: 0.46,
            wheel_width: 0.34,
            half_track: 0.86,
            roll: 0.0085,
            default_paint: 3,
            model: &models::RIDGE,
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
                downforce: 0.0,
            },
            wheel_radius: 0.33,
            wheel_width: 0.26,
            half_track: 0.78,
            roll: 0.006,
            default_paint: 4,
            model: &models::VORTEX,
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
                downforce: 0.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.28,
            half_track: 0.80,
            roll: 0.005,
            default_paint: 6,
            model: &models::ASTER,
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
                downforce: 0.0,
            },
            wheel_radius: 0.31,
            wheel_width: 0.20,
            half_track: 0.72,
            roll: 0.0075,
            default_paint: 2,
            model: &models::KESTREL,
        },
        CarSpec {
            name: "Sabre V12",
            class: "Grand tourisme V12",
            description: "Un long capot et un V12 : très rapide en ligne droite, lourde à jeter en virage.",
            base: CarParams {
                mass: 1680.0,
                inertia: 2700.0,
                cg_front: 1.38,
                cg_rear: 1.47,
                cg_height: 0.46,
                mu_front: 1.12,
                mu_rear: 1.17,
                power: 265_000.0,
                max_drive: 10_800.0,
                reverse_drive: 4_000.0,
                brake_force: 13_000.0,
                brake_front: 0.68,
                transfer_grip: 0.5,
                drag: 0.46,
                rolling: 14.0,
                drive_front: 0.0,
                max_steer: 0.54,
                steer_falloff: 0.016,
                steer_rate: 3.4,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.05,
                engine_brake: 600.0,
                downforce: 0.0,
            },
            wheel_radius: 0.34,
            wheel_width: 0.30,
            half_track: 0.84,
            roll: 0.0055,
            default_paint: 7,
            model: &models::SABRE,
        },
        CarSpec {
            name: "Comet RX",
            class: "Coupé à moteur rotatif",
            description: "Légère et vive, son moteur rotatif hurle jusqu'à 9 000 tr/min.",
            base: CarParams {
                mass: 1180.0,
                inertia: 1600.0,
                cg_front: 1.22,
                cg_rear: 1.23,
                cg_height: 0.42,
                mu_front: 1.08,
                mu_rear: 1.15,
                power: 170_000.0,
                max_drive: 8_600.0,
                reverse_drive: 3_600.0,
                brake_force: 10_200.0,
                brake_front: 0.68,
                transfer_grip: 0.5,
                drag: 0.42,
                rolling: 13.0,
                drive_front: 0.0,
                max_steer: 0.58,
                steer_falloff: 0.014,
                steer_rate: 3.8,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.05,
                engine_brake: 380.0,
                downforce: 0.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.26,
            half_track: 0.80,
            roll: 0.005,
            default_paint: 5,
            model: &models::COMET,
        },
        CarSpec {
            name: "Mesa TT",
            class: "Pick-up du désert (trophy truck)",
            description: "Grandes roues, longs débattements et V8 à compresseur : il vole sur la terre.",
            base: CarParams {
                mass: 2050.0,
                inertia: 3700.0,
                cg_front: 1.65,
                cg_rear: 1.65,
                cg_height: 0.82,
                mu_front: 0.95,
                mu_rear: 1.00,
                power: 275_000.0,
                max_drive: 12_500.0,
                reverse_drive: 5_000.0,
                brake_force: 13_000.0,
                brake_front: 0.66,
                transfer_grip: 0.5,
                drag: 0.68,
                rolling: 18.0,
                drive_front: 0.0,
                max_steer: 0.56,
                steer_falloff: 0.017,
                steer_rate: 2.8,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.9,
                engine_brake: 650.0,
                downforce: 0.0,
            },
            wheel_radius: 0.50,
            wheel_width: 0.36,
            half_track: 0.95,
            roll: 0.009,
            default_paint: 8,
            model: &models::MESA,
        },
        CarSpec {
            name: "Orca 20V",
            class: "Break sportif, traction",
            description: "Un break à cinq cylindres turbo : il tire fort et tient le cap, l'avant pousse si on force.",
            base: CarParams {
                mass: 1460.0,
                inertia: 2350.0,
                cg_front: 1.22,
                cg_rear: 1.48,
                cg_height: 0.52,
                mu_front: 1.10,
                mu_rear: 1.05,
                power: 200_000.0,
                max_drive: 9_200.0,
                reverse_drive: 4_000.0,
                brake_force: 11_800.0,
                brake_front: 0.72,
                transfer_grip: 0.5,
                drag: 0.48,
                rolling: 14.0,
                drive_front: 1.0,
                max_steer: 0.56,
                steer_falloff: 0.015,
                steer_rate: 3.5,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.1,
                engine_brake: 450.0,
                downforce: 0.0,
            },
            wheel_radius: 0.32,
            wheel_width: 0.25,
            half_track: 0.80,
            roll: 0.006,
            default_paint: 6,
            model: &models::ORCA,
        },
        CarSpec {
            name: "Vela Spider",
            class: "Roadster léger",
            description: "Petit, léger et bas, un flat-four qui grogne : le plus joueur des virages, court en ligne droite.",
            base: CarParams {
                mass: 980.0,
                inertia: 1250.0,
                cg_front: 1.15,
                cg_rear: 1.15,
                cg_height: 0.38,
                mu_front: 1.11,
                mu_rear: 1.18,
                power: 106_000.0,
                max_drive: 7_400.0,
                reverse_drive: 3_400.0,
                brake_force: 9_800.0,
                brake_front: 0.68,
                transfer_grip: 0.5,
                drag: 0.44,
                rolling: 12.0,
                drive_front: 0.0,
                max_steer: 0.6,
                steer_falloff: 0.013,
                steer_rate: 4.0,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.0,
                engine_brake: 420.0,
                downforce: 0.0,
            },
            wheel_radius: 0.30,
            wheel_width: 0.23,
            half_track: 0.76,
            roll: 0.0045,
            default_paint: 9,
            model: &models::VELA,
        },
        CarSpec {
            name: "Wren 1.0T",
            class: "Citadine sportive, traction",
            description: "Toute petite et vive, un trois-cylindres turbo qui ronronne : agile partout, juste en puissance.",
            base: CarParams {
                mass: 1020.0,
                inertia: 1300.0,
                cg_front: 1.08,
                cg_rear: 1.30,
                cg_height: 0.48,
                mu_front: 1.13,
                mu_rear: 1.12,
                power: 118_000.0,
                max_drive: 7_600.0,
                reverse_drive: 3_400.0,
                brake_force: 9_800.0,
                brake_front: 0.72,
                transfer_grip: 0.5,
                drag: 0.42,
                rolling: 12.0,
                drive_front: 1.0,
                max_steer: 0.6,
                steer_falloff: 0.014,
                steer_rate: 4.2,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.25,
                engine_brake: 380.0,
                downforce: 0.0,
            },
            wheel_radius: 0.29,
            wheel_width: 0.22,
            half_track: 0.74,
            roll: 0.0055,
            default_paint: 1,
            model: &models::WREN,
        },
        CarSpec {
            name: "Draco V10",
            class: "Supercar à moteur central, intégrale",
            description: "Un V10 à 8 700 tr/min et quatre roues motrices : vite et collée à la route, mais lourde à relancer.",
            base: CarParams {
                mass: 1640.0,
                inertia: 2400.0,
                cg_front: 1.33,
                cg_rear: 1.32,
                cg_height: 0.42,
                mu_front: 1.16,
                mu_rear: 1.16,
                power: 255_000.0,
                max_drive: 9_500.0,
                reverse_drive: 4_500.0,
                brake_force: 12_500.0,
                brake_front: 0.64,
                transfer_grip: 0.5,
                drag: 0.44,
                rolling: 14.0,
                drive_front: 0.3,
                max_steer: 0.56,
                steer_falloff: 0.015,
                steer_rate: 3.4,
                max_lock: 0.85,
                counter_steer_assist: 0.75,
                offroad: 0.1,
                engine_brake: 400.0,
                downforce: 0.4,
            },
            wheel_radius: 0.33,
            wheel_width: 0.30,
            half_track: 0.84,
            roll: 0.0045,
            default_paint: 2,
            model: &models::DRACO,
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
    /// the driver changes gear (else the gearbox is automatic)
    pub manual: bool,
}

impl Default for Handling {
    fn default() -> Self {
        Handling { steer_sensitivity: 0.5, assist: 0.75, manual: false }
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

/// What the engine swap and the wing change in the physics.
pub fn fit_parts(p: &mut CarParams, livery: &Livery) {
    match livery.engine {
        1 => {
            p.power *= 1.1;
            p.max_drive *= 0.94;
        }
        2 => {
            p.power *= 1.08;
            p.max_drive *= 1.12;
            p.mass += 25.0;
        }
        3 => {
            p.power *= 1.22;
            p.max_drive *= 1.15;
            p.mass += 90.0;
            p.inertia *= 1.04;
            p.engine_brake *= 1.3;
        }
        _ => {}
    }
    // downforce (N per (m/s)²) and the drag that comes with it
    let (down, drag) = match livery.wing {
        2 => (0.25, 0.01),
        3 => (0.9, 0.04),
        4 => (0.6, 0.025),
        _ => (0.0, 0.0),
    };
    p.downforce += down;
    p.drag += drag;
    // ride height: lower sits steadier on tarmac, higher copes with rough ground
    match livery.height {
        1 => {
            p.cg_height *= 0.96;
            p.offroad -= 0.05;
        }
        2 => {
            p.cg_height *= 0.92;
            p.mu_front *= 1.01;
            p.mu_rear *= 1.01;
            p.offroad -= 0.12;
        }
        3 => {
            p.cg_height *= 1.06;
            p.mu_front *= 0.99;
            p.mu_rear *= 0.99;
            p.offroad += 0.1;
        }
        _ => {}
    }
    p.offroad = p.offroad.clamp(0.0, 1.0);
}

/// What each ride height changes, for the workshop.
pub const HEIGHT_EFFECTS: [&str; 4] = [
    "La hauteur de série",
    "+ un peu plus stable sur le bitume   ·   - moins à l'aise sur la terre",
    "+ plus d'adhérence sur le bitume   ·   - racle sur la terre et l'herbe",
    "+ à l'aise sur la terre et les bosses   ·   - prend plus de roulis sur le bitume",
];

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
            // full at 310 km/h: the fastest car with every part still fits
            ((self.top_speed_kmh - 150.0) / 160.0).clamp(0.05, 1.0),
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

    /// Each car has an engine of its own; the engine swaps are the last engines.
    #[test]
    fn every_car_has_its_own_engine() {
        let cars = crate::audio::ENGINE_SOUNDS.len() - (ENGINES.len() - 1);
        let mut seen = Vec::new();
        for s in specs().iter() {
            let v = s.model.voice as usize;
            assert!(v < cars, "{}: engine {v} is a swap's", s.name);
            assert!(!seen.contains(&v), "{} shares engine {v}", s.name);
            seen.push(v);
        }
    }

    #[test]
    fn a_livery_from_a_bad_save_is_brought_back_into_its_tables() {
        let wild = Livery {
            paint2: 99, design: 99, rims: 99, rim_color: 99, lights: 99, number: 250, wing: 99, kit: 99, tyres: 99, engine: 99, calipers: 99, wheel: 99, interior: 99,
            body_rgb: u32::MAX, second_rgb: u32::MAX, rim_rgb: 0x00FF_0000, finish: 99, bonnet: 99, roof: 99, exhaust: 99, height: 99, camber: 99, rim_size: 99, tint: 99, tails: 99, neon: 99,
        };
        let l = wild.sanitized();
        assert_eq!((l.design, l.rims, l.finish, l.bonnet, l.roof, l.exhaust), (DESIGNS.len() - 1, RIM_STYLES.len() - 1, FINISHES.len() - 1, BONNETS.len() - 1, ROOFS.len() - 1, EXHAUSTS.len() - 1));
        assert_eq!((l.height, l.camber, l.rim_size, l.tint, l.tails, l.neon), (HEIGHTS.len() - 1, CAMBERS.len() - 1, RIM_SIZES.len() - 1, TINTS.len() - 1, TAILS.len() - 1, NEONS.len() - 1));
        assert_eq!(l.number, MAX_NUMBER);
        // a colour of one's own keeps its mark and its colour; without the mark it is none
        assert_eq!(custom_rgb(l.body_rgb), Some((255, 255, 255)));
        assert_eq!(custom_rgb(l.rim_rgb), None);
        assert_eq!(l.sanitized(), l);
    }

    #[test]
    fn colours_go_to_hsv_and_back() {
        for &c in PAINTS.iter().chain(&[(0, 0, 0), (255, 255, 255), (128, 64, 200), (12, 250, 99)]) {
            let (h, s, v) = rgb_hsv(c);
            assert!((0.0..360.0).contains(&h) && (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&v));
            assert_eq!(hsv_rgb(h, s, v), c, "{c:?} by ({h}, {s}, {v})");
            assert_eq!(custom_rgb(pack_rgb(c)), Some(c));
        }
        assert_eq!(hsv_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_rgb(120.0, 1.0, 1.0), (0, 255, 0));
        assert_eq!(hsv_rgb(240.0, 1.0, 1.0), (0, 0, 255));
        assert_eq!(hsv_rgb(360.0, 0.0, 0.5), (128, 128, 128));
    }

    #[test]
    fn the_shape_of_a_look_leaves_out_its_colours() {
        let base = Livery { design: 5, bonnet: 1, roof: 2, exhaust: 3, rims: 4, rim_size: 1, tint: 2, tails: 1, ..Livery::default() };
        let painted = Livery { paint2: 4, body_rgb: pack_rgb((1, 2, 3)), second_rgb: pack_rgb((9, 9, 9)), finish: 3, neon: 2, height: 2, camber: 1, ..base };
        assert_eq!(base.shape(), painted.shape());
        // what changes the mesh is kept
        assert_ne!(base.shape(), Livery { bonnet: 2, ..base }.shape());
        assert_ne!(base.shape(), Livery { tint: 3, ..base }.shape());
        // a painted rim and a polished one differ, not two paints of a rim
        let rim = |rim_color: usize, rim_rgb: u32| Livery { rim_color, rim_rgb, ..base }.shape();
        assert_eq!(rim(3, 0), rim(5, 0));
        assert_eq!(rim(3, 0), rim(0, pack_rgb((5, 5, 5))));
        assert_ne!(rim(1, 0), rim(2, 0));
        // the colour shown on the body
        assert_eq!(body_rgb(2, &base), PAINTS[2]);
        assert_eq!(body_rgb(2, &painted), (1, 2, 3));
    }

    #[test]
    fn ride_height_changes_the_handling_a_little() {
        let spec = &specs()[3];
        let stock = build_params(spec, &[0; PART_COUNT], Handling::default());
        let fitted = |height: usize| {
            let mut p = stock.clone();
            fit_parts(&mut p, &Livery { height, ..Livery::default() });
            p
        };
        assert!(fitted(2).cg_height < fitted(1).cg_height && fitted(1).cg_height < stock.cg_height);
        assert!(fitted(3).cg_height > stock.cg_height);
        assert!(fitted(3).offroad > fitted(0).offroad && fitted(2).offroad < fitted(0).offroad);
    }
}
