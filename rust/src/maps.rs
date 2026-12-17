//! The three environments: layout, surfaces, lighting, colours and scenery.
//! Port twin: ../csharp/Maps.cs (keep the tables identical).

use crate::physics::Surface;

pub type Rgb = (u8, u8, u8);

/// r(t) = base + Σ amp · sin(freq · t + phase); x = r cos t · stretch_x, z = r sin t
#[derive(Clone, Copy)]
pub struct Shape {
    pub base: f32,
    pub harmonics: [(f32, f32, f32); 3],
    pub stretch_x: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scenery {
    NightCity,
    Mountain,
    Desert,
}

#[derive(Clone, Copy)]
pub struct Lighting {
    pub ambient: f32,
    pub sun: f32,
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
}

pub struct MapSpec {
    pub name: &'static str,
    pub subtitle: &'static str,
    pub description: &'static str,
    pub shape: Shape,
    /// the alternative section: (from, to) angles on the shape (rad), amplitude (m), half waves
    pub alt: (f32, f32, f32, f32),
    pub width: f32,
    pub road: Surface,
    pub off_road: Surface,
    /// guard rails along both edges instead of a run-off area
    pub barriers: bool,
    pub night: bool,
    pub scenery: Scenery,
    pub light: Lighting,
    pub sky: Rgb,
    pub ground: (Rgb, Rgb),
    pub road_color: Rgb,
    pub kerb: (Rgb, Rgb),
    /// smoke colour (asphalt) or dust colour (dirt), with alpha
    pub smoke: (Rgb, f32),
    pub off_dust: (Rgb, f32),
}

pub fn maps() -> [MapSpec; 3] {
    [
        MapSpec {
            name: "Circuit Nocturne",
            subtitle: "Asphalte · nuit",
            description: "Un circuit rapide éclairé par des lampadaires. Bonne adhérence, herbe glissante.",
            shape: Shape {
                base: 135.0,
                harmonics: [(38.0, 2.0, 0.0), (24.0, 3.0, 0.5 + std::f32::consts::FRAC_PI_2), (10.0, 5.0, 1.3)],
                stretch_x: 1.25,
            },
            alt: (1.2, 2.2, 14.0, 2.0),
            width: 16.0,
            road: Surface::ASPHALT,
            off_road: Surface::GRASS,
            barriers: false,
            night: true,
            scenery: Scenery::NightCity,
            light: Lighting { ambient: 0.32, sun: 0.30, sun_dir: [-0.3, 0.9, 0.2], sun_color: [0.65, 0.75, 1.0] },
            sky: (8, 12, 30),
            ground: ((34, 62, 40), (31, 57, 37)),
            road_color: (52, 54, 62),
            kerb: ((200, 40, 40), (230, 230, 230)),
            smoke: ((210, 210, 220), 0.40),
            off_dust: ((90, 110, 80), 0.45),
        },
        MapSpec {
            name: "Col des Aiguilles",
            subtitle: "Route de montagne · rails",
            description: "Une route étroite et sinueuse entre les sapins, bordée de rails de sécurité.",
            shape: Shape { base: 150.0, harmonics: [(30.0, 3.0, 0.2), (16.0, 5.0, 1.1), (6.0, 8.0, 0.4)], stretch_x: 1.1 },
            alt: (3.4, 4.4, 8.0, 2.0),
            width: 11.0,
            road: Surface { grip: 0.97, rolling: 1.0, loose: 0.0 },
            off_road: Surface { grip: 0.60, rolling: 12.0, loose: 1.0 },
            barriers: true,
            night: false,
            scenery: Scenery::Mountain,
            light: Lighting { ambient: 0.55, sun: 0.45, sun_dir: [0.45, 0.85, 0.3], sun_color: [1.0, 1.0, 1.0] },
            sky: (150, 190, 230),
            ground: ((70, 110, 62), (64, 102, 58)),
            road_color: (70, 72, 78),
            kerb: ((235, 235, 235), (60, 60, 64)),
            smoke: ((225, 225, 230), 0.42),
            off_dust: ((120, 110, 90), 0.45),
        },
        MapSpec {
            name: "Canyon Rouge",
            subtitle: "Désert · piste en terre",
            description: "Une large piste de terre dans le désert. Ça glisse partout : le 4x4 est roi.",
            shape: Shape { base: 175.0, harmonics: [(55.0, 2.0, 0.3), (22.0, 4.0, 1.9), (9.0, 6.0, 0.7)], stretch_x: 1.35 },
            alt: (2.5, 3.8, 20.0, 3.0),
            width: 20.0,
            road: Surface { grip: 0.80, rolling: 3.0, loose: 1.0 },
            off_road: Surface { grip: 0.55, rolling: 20.0, loose: 1.0 },
            barriers: false,
            night: false,
            scenery: Scenery::Desert,
            light: Lighting { ambient: 0.58, sun: 0.45, sun_dir: [-0.5, 0.75, 0.35], sun_color: [1.0, 0.93, 0.80] },
            sky: (238, 196, 150),
            ground: ((214, 170, 112), (206, 162, 106)),
            road_color: (165, 112, 72),
            kerb: ((140, 90, 60), (175, 125, 85)),
            smoke: ((200, 150, 100), 0.50),
            off_dust: ((220, 180, 120), 0.50),
        },
    ]
}

/// The map table, built once.
pub fn all_maps() -> &'static [MapSpec; 3] {
    static MAPS: std::sync::OnceLock<[MapSpec; 3]> = std::sync::OnceLock::new();
    MAPS.get_or_init(maps)
}
