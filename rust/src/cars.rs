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
/// Highest race number.
pub const MAX_NUMBER: u8 = 99;
/// Headlight colours.
pub const LIGHTS: [(&str, (u8, u8, u8)); 4] = [("Halogène", (255, 240, 205)), ("Xénon", (215, 232, 255)), ("Jaune", (255, 205, 80)), ("Bleuté", (170, 200, 255))];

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
        }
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
            },
            wheel_radius: 0.31,
            wheel_width: 0.20,
            half_track: 0.72,
            roll: 0.0075,
            default_paint: 2,
            model: &models::KESTREL,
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
