//! The three cars, their upgrades, their 3D models (as data) and their stats.
//! Port twin: ../csharp/Cars.cs (keep the tables identical).

use crate::physics::{Car, CarParams, Input, Surface};
use macroquad::math::{vec2, vec3, Vec2, Vec3};

pub const PART_COUNT: usize = 5;
pub const MAX_LEVEL: usize = 3;
pub const PART_NAMES: [&str; PART_COUNT] = ["Moteur", "Turbo / Transmission", "Pneus", "Freins", "Suspensions"];
pub const PART_EFFECTS: [&str; PART_COUNT] = [
    "+ vitesse de pointe",
    "+ accélération",
    "+ adhérence",
    "- distance de freinage",
    "+ stabilité en virage",
];
/// Price of levels 1, 2 and 3 of each part.
pub const PART_PRICES: [[u32; MAX_LEVEL]; PART_COUNT] = [
    // priced by what level 3 saves per lap (balance_report in ai.rs):
    // tyres about 2.4 s, suspension 0.9 s, engine 0.6 s, turbo 0.4 s, brakes 0.3 s
    [500, 1200, 2600],
    [400, 1000, 2200],
    [700, 1600, 3400],
    [300, 700, 1600],
    [500, 1200, 2600],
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
    pub model: &'static [ModelBox],
}

const LYNX_MODEL: &[ModelBox] = &[
    b([0.0, 0.48, 0.05], [1.80, 0.36, 4.20], Role::Paint),
    b([0.0, 0.70, 1.45], [1.70, 0.08, 1.30], Role::Paint),
    b([0.0, 0.86, -0.35], [1.48, 0.40, 1.80], Role::Glass),
    b([0.0, 1.07, -0.45], [1.40, 0.05, 1.30], Role::Paint),
    b([0.35, 0.745, 1.30], [0.22, 0.02, 1.60], Role::Stripe),
    b([-0.35, 0.745, 1.30], [0.22, 0.02, 1.60], Role::Stripe),
    b([0.0, 0.36, 2.12], [1.84, 0.20, 0.14], Role::Dark),
    b([0.0, 0.40, -2.12], [1.84, 0.24, 0.14], Role::Dark),
    b([0.0, 0.88, -2.00], [1.70, 0.05, 0.36], Role::Dark),
    b([0.5, 0.75, -1.95], [0.06, 0.22, 0.10], Role::Dark),
    b([-0.5, 0.75, -1.95], [0.06, 0.22, 0.10], Role::Dark),
    b([0.62, 0.55, 2.13], [0.38, 0.10, 0.05], Role::Head),
    b([-0.62, 0.55, 2.13], [0.38, 0.10, 0.05], Role::Head),
    b([0.60, 0.55, -2.13], [0.46, 0.10, 0.05], Role::Tail),
    b([-0.60, 0.55, -2.13], [0.46, 0.10, 0.05], Role::Tail),
    b([0.92, 0.33, 0.0], [0.05, 0.12, 2.40], Role::Dark),
    b([-0.92, 0.33, 0.0], [0.05, 0.12, 2.40], Role::Dark),
];

const BISON_MODEL: &[ModelBox] = &[
    b([0.0, 0.62, 0.0], [1.96, 0.50, 4.80], Role::Paint),
    b([0.0, 0.93, 1.35], [0.60, 0.14, 1.00], Role::Dark),
    b([0.0, 1.10, -0.55], [1.70, 0.46, 1.90], Role::Glass),
    b([0.0, 1.35, -0.60], [1.64, 0.06, 1.50], Role::Paint),
    b([0.28, 0.875, 0.30], [0.26, 0.02, 4.60], Role::Stripe),
    b([-0.28, 0.875, 0.30], [0.26, 0.02, 4.60], Role::Stripe),
    b([0.0, 0.48, 2.42], [2.00, 0.20, 0.12], Role::Chrome),
    b([0.0, 0.48, -2.42], [2.00, 0.20, 0.12], Role::Chrome),
    b([0.0, 0.72, 2.40], [1.30, 0.22, 0.06], Role::Dark),
    b([0.66, 0.72, 2.41], [0.26, 0.20, 0.05], Role::Head),
    b([-0.66, 0.72, 2.41], [0.26, 0.20, 0.05], Role::Head),
    b([0.0, 0.70, -2.41], [1.80, 0.14, 0.05], Role::Tail),
    b([0.50, 0.30, -2.30], [0.12, 0.12, 0.30], Role::Chrome),
    b([-0.50, 0.30, -2.30], [0.12, 0.12, 0.30], Role::Chrome),
];

const RIDGE_MODEL: &[ModelBox] = &[
    b([0.0, 0.98, 0.0], [1.96, 0.72, 4.30], Role::Paint),
    b([0.0, 1.62, -0.35], [1.82, 0.62, 2.50], Role::Glass),
    b([0.0, 1.96, -0.35], [1.86, 0.08, 2.50], Role::Paint),
    b([0.0, 2.06, -0.35], [1.60, 0.10, 2.00], Role::Dark),
    b([0.0, 0.78, 2.22], [1.70, 0.40, 0.16], Role::Dark),
    b([0.0, 1.00, 2.30], [1.20, 0.08, 0.08], Role::Chrome),
    b([0.0, 0.70, 2.30], [1.20, 0.08, 0.08], Role::Chrome),
    b([0.98, 0.72, 1.35], [0.12, 0.12, 1.00], Role::Dark),
    b([-0.98, 0.72, 1.35], [0.12, 0.12, 1.00], Role::Dark),
    b([0.98, 0.72, -1.35], [0.12, 0.12, 1.00], Role::Dark),
    b([-0.98, 0.72, -1.35], [0.12, 0.12, 1.00], Role::Dark),
    b([0.65, 1.15, 2.16], [0.34, 0.18, 0.05], Role::Head),
    b([-0.65, 1.15, 2.16], [0.34, 0.18, 0.05], Role::Head),
    b([0.80, 1.05, -2.16], [0.20, 0.30, 0.05], Role::Tail),
    b([-0.80, 1.05, -2.16], [0.20, 0.30, 0.05], Role::Tail),
    b([0.0, 1.20, -2.28], [0.70, 0.70, 0.18], Role::Dark),
    b([0.99, 1.10, 0.0], [0.04, 0.10, 3.80], Role::Stripe),
    b([-0.99, 1.10, 0.0], [0.04, 0.10, 3.80], Role::Stripe),
];

pub fn specs() -> [CarSpec; 3] {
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
            },
            wheel_radius: 0.32,
            wheel_width: 0.26,
            half_track: 0.80,
            roll: 0.0045,
            default_paint: 0,
            model: LYNX_MODEL,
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
            },
            wheel_radius: 0.36,
            wheel_width: 0.30,
            half_track: 0.85,
            roll: 0.0065,
            default_paint: 1,
            model: BISON_MODEL,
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
            },
            wheel_radius: 0.46,
            wheel_width: 0.34,
            half_track: 0.86,
            roll: 0.0085,
            default_paint: 3,
            model: RIDGE_MODEL,
        },
    ]
}

/// The car table, built once.
pub fn all_specs() -> &'static [CarSpec; 3] {
    static SPECS: std::sync::OnceLock<[CarSpec; 3]> = std::sync::OnceLock::new();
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

/// Physics parameters of a car with its upgrades and the player's settings.
pub fn build_params(spec: &CarSpec, levels: &Levels, handling: Handling) -> CarParams {
    let mut p = spec.base.clone();
    let l = |i: usize| levels[i] as f32;
    // engine: top speed
    p.power *= 1.0 + 0.12 * l(0);
    // turbo / transmission: acceleration (low-speed pull and mid-range power)
    p.max_drive *= 1.0 + 0.12 * l(1);
    p.power *= 1.0 + 0.04 * l(1);
    // tyres: grip
    p.mu_front *= 1.0 + 0.05 * l(2);
    p.mu_rear *= 1.0 + 0.05 * l(2);
    // brakes
    p.brake_force *= 1.0 + 0.15 * l(3);
    // suspension: less weight transfer, a little more grip in corners, more yaw stability
    p.cg_height *= 1.0 - 0.12 * l(4);
    p.mu_front *= 1.0 + 0.015 * l(4);
    p.mu_rear *= 1.0 + 0.02 * l(4);
    p.inertia *= 1.0 + 0.04 * l(4);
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
