//! The car models as data: the sections of each body and cabin, and how each
//! car is dressed (windows, lamps, grille, trim, parts, its own livery). The
//! proportions follow real cars of each class; no real model is copied.

use crate::carmesh::{circle, poly, rect, rrect, Kit, Proj, Role};
use macroquad::prelude::{vec3, Color, Mat4};

/// One cross-section of a lofted shape, in car space (x left, y up, z
/// forward): on each side three points, from the sill (0) by the shoulder
/// (1) to the edge of the top (2); `y` heights, `w` half widths.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub z: f32,
    pub y: [f32; 3],
    pub w: [f32; 3],
}

const fn st(z: f32, y: [f32; 3], w: [f32; 3]) -> Station {
    Station { z, y, w }
}

/// A car's look: a body and a cabin lofted through sections (front to
/// back), rounded at the sill, the shoulder and the top edge, then dressed.
pub struct CarModel {
    pub body: &'static [Station],
    pub cabin: &'static [Station],
    /// radii of the sill, shoulder and top edge (m)
    pub round: [f32; 3],
    pub cabin_round: [f32; 3],
    /// how much the bonnet and the roof are domed (m)
    pub crown: f32,
    pub roof_crown: f32,
    /// windows, lamps, grille, trim and parts
    pub dress: fn(&mut Kit),
    /// the car's own livery ("D'origine")
    pub livery: fn(&mut Kit),
    /// stripes of the "Bandes" design: from this offset to that one each side of the middle
    pub stripes: (f32, f32),
    /// the race number on the doors: centre (z, y) and size
    pub door: (f32, f32, f32),
    pub spokes: usize,
    /// a solid wheel (gravel rally style) instead of spokes
    pub dish: bool,
    /// colour of the rims: Chrome (silver), Dark, Paint, Second or White
    pub rim: Role,
    /// brake callipers, and their colour
    pub caliper: Option<Color>,
    /// knobbly off-road tyres
    pub lugs: bool,
    /// a spare wheel on the tailgate: centre and radius
    pub spare: Option<([f32; 3], f32)>,
    /// the wheel arches
    pub arch: Arch,
    /// where the exhaust comes out (smoke, flames)
    pub exhaust: &'static [[f32; 3]],
    /// the engine heard (`audio::ENGINE_SOUNDS`): each car has its own
    pub voice: u8,
}

/// A wheel arch: the opening round the tyre and the lip round its edge.
#[derive(Clone, Copy, Debug)]
pub struct Arch {
    /// from the tyre to the edge of the opening (m)
    pub gap: f32,
    /// width of the lip, and how far it stands out from the body
    pub lip: f32,
    pub out: f32,
    pub role: Role,
    /// a flat flare with a step down to the body, not a lip blending into it
    pub flare: bool,
}

impl CarModel {
    /// From the middle to the front or back end, whichever is further.
    pub fn half_length(&self) -> f32 {
        self.body.iter().map(|s| s.z.abs()).fold(0.0, f32::max)
    }

    pub fn half_width(&self) -> f32 {
        self.body.iter().map(|s| s.w[0].max(s.w[1])).fold(0.0, f32::max)
    }

    /// Height of the top of the body (bonnet and boot), for the cameras.
    pub fn deck(&self) -> f32 {
        self.body.iter().map(|s| s.y[2]).fold(0.0, f32::max)
    }
}

const RED_CALIPER: Color = Color::new(0.78, 0.1, 0.07, 1.0);
const YELLOW_CALIPER: Color = Color::new(0.95, 0.7, 0.08, 1.0);

/// Thin dark lines: the panel gaps of the doors, from the sill to the shoulder.
fn seams(k: &mut Kit, zs: &[f32]) {
    for &z in zs {
        let s = k.body_at(z);
        k.sides(&rect(z, (s.y[0] + s.y[1]) * 0.5 + 0.01, 0.0035, (s.y[1] - s.y[0]) * 0.5 - 0.03), Role::Black, 2);
    }
}

/// A band between the wheel arches on each side, from `low` to `high` of
/// the side's height (0 the sill, 1 the shoulder).
fn sills(k: &mut Kit, low: f32, high: f32, role: Role) {
    let a = k.model.arch;
    let r = k.spec.wheel_radius + a.gap + a.lip * 0.5;
    let (f, b) = (k.spec.base.cg_front - r, -k.spec.base.cg_rear + r);
    k.side_strip(f, b, low, high, role, 2);
}

/// A door handle on each side.
fn handles(k: &mut Kit, zs: &[f32], y: f32) {
    for &z in zs {
        k.sides(&rrect(z, y, 0.065, 0.013, 0.012), Role::Black, 2);
    }
}

// ================================================================== Lynx S: light sports coupé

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

fn lynx_dress(k: &mut Kit) {
    k.top_glass(0.55, -0.16, 0.07);
    k.top_glass(-1.0, -1.78, 0.09);
    k.side_window((0.48, -0.14), (-0.62, -0.62), 0.03, 0.05, Role::Glass);
    k.side_window((-0.7, -0.7), (-1.5, -0.92), 0.03, 0.05, Role::Glass);
    // swept headlights, a wide intake
    k.laid(Proj::Front, &poly(&[(0.4, 0.44), (0.8, 0.47), (0.78, 0.56), (0.44, 0.54)]), Role::Black, 3, true);
    k.laid(Proj::Front, &poly(&[(0.43, 0.455), (0.77, 0.48), (0.75, 0.545), (0.47, 0.53)]), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.3, 0.42, 0.075, 0.03), Role::Dark, 3, false);
    k.laid(Proj::Front, &rrect(0.64, 0.29, 0.1, 0.045, 0.02), Role::Dark, 3, true);
    k.laid(Proj::Front, &circle(0.64, 0.29, 0.03), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.7, 0.395, 0.055, 0.016, 0.01), Role::Amber, 3, true);
    // tail lights joined by a black panel, reversing lamps, diffuser, plate, exhausts
    k.laid(Proj::Back, &poly(&[(0.38, 0.62), (0.83, 0.62), (0.8, 0.72), (0.4, 0.72)]), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.0, 0.67, 0.4, 0.04), Role::Black, 3, false);
    k.laid(Proj::Back, &poly(&[(0.41, 0.635), (0.8, 0.635), (0.78, 0.705), (0.43, 0.705)]), Role::Tail, 4, true);
    k.laid(Proj::Back, &rrect(0.49, 0.67, 0.035, 0.02, 0.01), Role::White, 5, true);
    k.laid(Proj::Back, &rect(0.0, 0.34, 0.66, 0.08), Role::Dark, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.52, 0.2, 0.055), Role::Plate, 3, false);
    if k.own_exhaust() {
        k.rod([0.3, 0.3, -2.05], [0.3, 0.3, -2.24], 0.042, 0.045, 14, Role::Metal, true, true);
    }
    // ducktail, splitter, mirrors
    if k.own_wing() {
        let tail = Mat4::from_translation(vec3(0.0, 0.885, -2.06)) * Mat4::from_rotation_x(-0.14);
        k.part_at(&tail, [0.0, 0.0, 0.0], [1.22, 0.028, 0.22], 0.012, Role::Paint, false);
    }
    k.part([0.0, 0.18, 2.12], [1.46, 0.03, 0.2], 0.01, Role::Dark, false);
    k.mirrors(0.38, 0.92, 0.86, Role::Paint);
    sills(k, 0.0, 0.1, Role::Dark);
    // a vent behind the door, the fuel filler
    k.sides(&poly(&[(-0.86, 0.47), (-1.12, 0.47), (-1.12, 0.6)]), Role::Black, 2);
    k.decal(Proj::Right, &circle(-1.58, 0.7, 0.045), Role::Black, 2);
    seams(k, &[0.5, -0.64]);
    handles(k, &[-0.5], 0.66);
}

fn lynx_livery(k: &mut Kit) {
    k.top_stripes(0.1, 0.24, Role::Second);
}

pub const LYNX: CarModel = CarModel {
    body: LYNX_BODY,
    cabin: LYNX_CABIN,
    round: [0.04, 0.08, 0.12],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.03,
    roof_crown: 0.03,
    dress: lynx_dress,
    livery: lynx_livery,
    stripes: (0.12, 0.3),
    door: (-0.05, 0.46, 0.36),
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.04, lip: 0.025, out: 0.01, role: Role::Paint, flare: false },
    exhaust: &[[0.3, 0.3, -2.25], [-0.3, 0.3, -2.25]],
    voice: 0,
};

// ================================================================== Bison V8: muscle car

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

fn bison_dress(k: &mut Kit) {
    k.top_glass(0.22, -0.42, 0.07);
    k.top_glass(-1.33, -1.82, 0.09);
    k.side_window((0.18, -0.4), (-0.8, -0.8), 0.03, 0.05, Role::Glass);
    k.side_window((-0.86, -0.86), (-1.6, -1.25), 0.03, 0.05, Role::Glass);
    // a black grille across the nose with four round lamps
    k.laid(Proj::Front, &rrect(0.0, 0.6, 0.86, 0.12, 0.03), Role::Black, 3, false);
    for x in [0.56f32, 0.76] {
        k.laid(Proj::Front, &circle(x, 0.6, 0.075), Role::Chrome, 4, true);
        k.laid(Proj::Front, &circle(x, 0.6, 0.06), Role::Head, 5, true);
    }
    for i in 0..5 {
        k.laid(Proj::Front, &rect(0.0, 0.53 + i as f32 * 0.035, 0.4, 0.006), Role::Chrome, 4, false);
    }
    k.laid(Proj::Front, &rrect(0.62, 0.46, 0.08, 0.022, 0.01), Role::Amber, 3, true);
    // chrome bumpers and a chrome moulding along the sills
    sills(k, 0.06, 0.11, Role::Chrome);
    k.part([0.0, 0.36, 2.42], [1.86, 0.12, 0.1], 0.035, Role::Chrome, false);
    k.part([0.0, 0.4, -2.42], [1.86, 0.12, 0.1], 0.035, Role::Chrome, false);
    // a full-width tail light bar
    k.laid(Proj::Back, &rect(0.0, 0.7, 0.8, 0.06), Role::Black, 3, false);
    k.laid(Proj::Back, &rect(0.395, 0.7, 0.385, 0.045), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.56, 0.2, 0.06), Role::Plate, 3, false);
    // bonnet scoop, ducktail, exhausts, mirrors
    if k.own_bonnet() {
        k.part([0.0, 0.9, 1.15], [0.56, 0.1, 0.9], 0.04, Role::Paint, false);
        k.part([0.0, 0.915, 1.6], [0.44, 0.05, 0.02], 0.008, Role::Black, false);
    }
    if k.own_wing() {
        k.part([0.0, 0.96, -2.3], [1.56, 0.04, 0.16], 0.015, Role::Paint, false);
    }
    if k.own_exhaust() {
        k.rod([0.55, 0.28, -2.3], [0.55, 0.28, -2.5], 0.05, 0.055, 14, Role::Chrome, true, true);
    }
    k.mirrors(0.15, 0.98, 0.92, Role::Chrome);
    seams(k, &[0.22, -1.08]);
    handles(k, &[-0.95], 0.74);
}

fn bison_livery(k: &mut Kit) {
    k.top_stripes(0.08, 0.26, Role::Second);
}

pub const BISON: CarModel = CarModel {
    body: BISON_BODY,
    cabin: BISON_CABIN,
    round: [0.04, 0.06, 0.1],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.025,
    roof_crown: 0.025,
    dress: bison_dress,
    livery: bison_livery,
    stripes: (0.1, 0.3),
    door: (-0.45, 0.5, 0.4),
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: None,
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.05, lip: 0.03, out: 0.012, role: Role::Paint, flare: false },
    exhaust: &[[0.55, 0.28, -2.51], [-0.55, 0.28, -2.51]],
    voice: 1,
};

// ================================================================== Ridge 4x4: off-roader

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

fn ridge_dress(k: &mut Kit) {
    k.top_glass(0.9, 0.4, 0.07);
    k.side_window((0.82, 0.38), (-0.55, -0.55), 0.04, 0.06, Role::Glass);
    k.side_window((-0.63, -0.63), (-1.4, -1.4), 0.04, 0.06, Role::Glass);
    k.side_window((-1.48, -1.48), (-1.98, -1.98), 0.04, 0.06, Role::Glass);
    k.laid(Proj::Back, &rect(0.0, 1.5, 0.66, 0.17), Role::Glass, 3, false);
    // a tall grille with chrome bars, square lamps
    k.laid(Proj::Front, &rect(0.0, 0.86, 0.6, 0.16), Role::Black, 3, false);
    for i in 0..4 {
        k.laid(Proj::Front, &rect(0.0, 0.76 + i as f32 * 0.065, 0.56, 0.01), Role::Chrome, 4, false);
    }
    k.laid(Proj::Front, &rrect(0.73, 0.97, 0.13, 0.08, 0.02), Role::Chrome, 4, true);
    k.laid(Proj::Front, &rrect(0.73, 0.97, 0.11, 0.065, 0.02), Role::Head, 5, true);
    // vertical tail lights
    k.laid(Proj::Back, &rect(0.8, 1.0, 0.07, 0.18), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.8, 1.0, 0.055, 0.165), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.78, 0.2, 0.06), Role::Plate, 3, false);
    // steel bumpers, bull bar, roof rack, side steps, mirrors
    k.part([0.0, 0.52, 2.24], [1.8, 0.16, 0.14], 0.03, Role::Dark, false);
    k.part([0.0, 0.58, -2.24], [1.84, 0.16, 0.12], 0.03, Role::Dark, false);
    k.rod([0.45, 0.6, 2.34], [0.45, 1.0, 2.3], 0.03, 0.03, 10, Role::Chrome, false, true);
    k.rod([0.45, 1.0, 2.3], [-0.45, 1.0, 2.3], 0.03, 0.03, 10, Role::Chrome, false, false);
    if k.own_roof() {
        for x in [0.7f32, -0.7] {
            k.part([x, 1.84, -0.85], [0.05, 0.06, 2.4], 0.015, Role::Dark, false);
        }
        for z in [0.0f32, -0.8, -1.6] {
            k.part([0.0, 1.86, z], [1.45, 0.04, 0.05], 0.012, Role::Dark, false);
        }
    }
    k.part([0.95, 0.4, -0.3], [0.12, 0.05, 1.6], 0.015, Role::Dark, true);
    k.mirrors(0.75, 1.36, 0.94, Role::Dark);
    if k.own_exhaust() {
        k.rod([-0.6, 0.42, -2.12], [-0.6, 0.42, -2.32], 0.045, 0.045, 12, Role::Metal, true, false);
    }
    k.laid(Proj::Front, &rrect(0.73, 0.85, 0.08, 0.022, 0.01), Role::Amber, 4, true);
    // a snorkel up the right pillar, a bar of lamps on the rack
    k.rod([-0.99, 0.9, 0.62], [-0.99, 1.72, 0.42], 0.045, 0.045, 12, Role::Dark, true, false);
    k.part([-0.99, 1.76, 0.47], [0.1, 0.09, 0.2], 0.03, Role::Dark, false);
    if k.own_roof() && !k.interior {
        k.part([0.0, 1.88, 0.36], [1.3, 0.04, 0.06], 0.012, Role::Dark, false);
        for x in [0.18f32, 0.5] {
            k.spot([x, 1.95, 0.42], 0.065, 0.1, true);
        }
    }
    seams(k, &[0.33, -0.6, -1.44]);
    handles(k, &[0.12, -0.75], 1.06);
}

fn ridge_livery(k: &mut Kit) {
    k.side_strip(1.9, -2.0, 0.62, 0.72, Role::Second, 0);
}

pub const RIDGE: CarModel = CarModel {
    body: RIDGE_BODY,
    cabin: RIDGE_CABIN,
    round: [0.03, 0.05, 0.07],
    cabin_round: [0.02, 0.04, 0.07],
    crown: 0.015,
    roof_crown: 0.02,
    dress: ridge_dress,
    livery: ridge_livery,
    stripes: (0.15, 0.3),
    door: (-0.1, 0.82, 0.42),
    spokes: 6,
    dish: false,
    rim: Role::Dark,
    caliper: None,
    lugs: true,
    spare: Some(([0.0, 1.25, -2.36], 0.38)),
    arch: Arch { gap: 0.06, lip: 0.09, out: 0.04, role: Role::Dark, flare: true },
    exhaust: &[[-0.6, 0.42, -2.33]],
    voice: 2,
};

// ================================================================== Vortex R4: turbo 4WD rally hatch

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

fn vortex_dress(k: &mut Kit) {
    k.top_glass(0.56, -0.12, 0.07);
    k.top_glass(-1.58, -1.88, 0.08);
    k.side_window((0.5, -0.12), (-0.62, -0.62), 0.03, 0.05, Role::Glass);
    k.side_window((-0.7, -0.7), (-1.45, -1.3), 0.03, 0.05, Role::Glass);
    // headlights, grille, a pair of spot lamps in the bumper
    k.laid(Proj::Front, &rrect(0.56, 0.6, 0.18, 0.065, 0.02), Role::Black, 3, true);
    k.laid(Proj::Front, &rrect(0.56, 0.6, 0.16, 0.05, 0.02), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.58, 0.32, 0.07, 0.02), Role::Black, 3, false);
    k.laid(Proj::Front, &rrect(0.0, 0.33, 0.6, 0.09, 0.03), Role::Dark, 3, false);
    k.spot([0.32, 0.37, 2.09], 0.08, 0.12, true);
    k.laid(Proj::Front, &rrect(0.7, 0.51, 0.06, 0.02, 0.01), Role::Amber, 3, true);
    // bonnet vent, roof scoop, big wing on the hatch
    if k.own_bonnet() {
        k.decal(Proj::Top, &rrect(0.0, 1.0, 0.3, 0.17, 0.03), Role::Black, 3);
    }
    if k.own_roof() {
        k.part([0.0, 1.45, -0.55], [0.32, 0.08, 0.32], 0.03, Role::Dark, false);
    }
    // a wing off the back of the roof, with end plates
    if k.own_wing() {
        let wing = Mat4::from_translation(vec3(0.0, 1.45, -1.72)) * Mat4::from_rotation_x(0.1);
        k.part_at(&wing, [0.0, 0.0, 0.0], [1.34, 0.035, 0.36], 0.015, Role::Paint, false);
        k.part_at(&wing, [0.66, 0.03, -0.02], [0.03, 0.12, 0.38], 0.01, Role::Dark, true);
    }
    // tail lights, exhaust, mud flaps, mirrors
    k.laid(Proj::Back, &rrect(0.64, 0.76, 0.14, 0.07, 0.02), Role::Black, 3, true);
    k.laid(Proj::Back, &rrect(0.64, 0.76, 0.12, 0.055, 0.02), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.5, 0.2, 0.055), Role::Plate, 3, false);
    k.part([0.0, 0.36, -2.02], [1.5, 0.12, 0.06], 0.02, Role::Dark, false);
    if k.own_exhaust() {
        k.rod([0.48, 0.26, -1.95], [0.48, 0.26, -2.14], 0.05, 0.055, 14, Role::Metal, true, false);
    }
    k.part([0.78, 0.2, -1.72], [0.2, 0.28, 0.02], 0.005, Role::Dark, true);
    k.part([0.78, 0.2, 0.72], [0.2, 0.24, 0.02], 0.005, Role::Dark, true);
    k.mirrors(0.45, 0.98, 0.88, Role::Paint);
    seams(k, &[0.55, -0.64]);
    handles(k, &[-0.5], 0.7);
}

fn vortex_livery(k: &mut Kit) {
    // rally colours: a band low on the sides and a stripe over the bonnet and roof
    k.side_strip(2.0, -2.0, 0.05, 0.4, Role::Second, 0);
    k.decal(Proj::Top, &rect(0.0, 0.0, 0.14, 2.0), Role::Second, 0);
}

pub const VORTEX: CarModel = CarModel {
    body: VORTEX_BODY,
    cabin: VORTEX_CABIN,
    round: [0.04, 0.07, 0.1],
    cabin_round: [0.02, 0.05, 0.09],
    crown: 0.025,
    roof_crown: 0.03,
    dress: vortex_dress,
    livery: vortex_livery,
    stripes: (0.14, 0.32),
    door: (-0.05, 0.5, 0.38),
    spokes: 6,
    dish: true,
    rim: Role::White,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.05, lip: 0.07, out: 0.03, role: Role::Paint, flare: true },
    exhaust: &[[0.48, 0.26, -2.15]],
    voice: 3,
};

// ================================================================== Aster B: mid-engine rally coupé

const ASTER_BODY: &[Station] = &[
    st(1.95, [0.2, 0.38, 0.46], [0.76, 0.82, 0.7]),
    st(1.8, [0.16, 0.6, 0.68], [0.88, 0.92, 0.78]),
    st(1.0, [0.16, 0.72, 0.8], [0.92, 0.95, 0.8]),
    st(0.3, [0.16, 0.71, 0.79], [0.92, 0.94, 0.8]),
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

fn aster_dress(k: &mut Kit) {
    k.top_glass(0.9, 0.04, 0.06);
    k.side_window((0.82, 0.02), (-0.55, -0.45), 0.03, 0.05, Role::Glass);
    // slim lamps, a pod of four spot lamps on the nose
    k.laid(Proj::Front, &rrect(0.55, 0.47, 0.17, 0.035, 0.015), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.28, 0.5, 0.06, 0.02), Role::Dark, 3, false);
    k.laid(Proj::Front, &rrect(0.66, 0.37, 0.06, 0.018, 0.01), Role::Amber, 3, true);
    let nose = k.body_at(1.52).y[2];
    k.part([0.0, nose + 0.05, 1.52], [0.98, 0.05, 0.1], 0.02, Role::Dark, false);
    for x in [0.13f32, 0.37] {
        k.spot([x, nose + 0.13, 1.6], 0.08, 0.08, true);
    }
    // louvres over the engine, a ducktail, side intakes
    for i in 0..4 {
        k.decal(Proj::Top, &rect(0.0, -0.75 - i as f32 * 0.13, 0.45, 0.03), Role::Black, 3);
    }
    if k.own_wing() {
        k.part([0.0, 0.96, -1.86], [1.5, 0.035, 0.24], 0.015, Role::Paint, false);
        k.part([0.6, 0.91, -1.84], [0.04, 0.09, 0.14], 0.01, Role::Dark, true);
    }
    k.sides(&poly(&[(-0.3, 0.36), (-0.62, 0.36), (-0.74, 0.66), (-0.42, 0.66)]), Role::Black, 3);
    // round tail lamps, twin exhausts, mirrors
    for x in [0.42f32, 0.68] {
        k.laid(Proj::Back, &circle(x, 0.62, 0.075), Role::Black, 3, true);
        k.laid(Proj::Back, &circle(x, 0.62, 0.06), Role::Tail, 4, true);
    }
    k.laid(Proj::Back, &rect(0.0, 0.32, 0.7, 0.08), Role::Dark, 3, false);
    if k.own_exhaust() {
        k.rod([0.2, 0.3, -1.9], [0.2, 0.3, -2.06], 0.045, 0.05, 14, Role::Chrome, true, true);
    }
    k.mirrors(0.55, 0.84, 0.88, Role::Paint);
    seams(k, &[0.85, -0.3]);
    handles(k, &[-0.2], 0.62);
}

fn aster_livery(k: &mut Kit) {
    // three thin bands along the sides
    for (f0, f1) in [(0.36, 0.44), (0.5, 0.58), (0.64, 0.72)] {
        k.side_strip(1.85, -0.36, f0, f1, Role::Second, 0);
    }
}

pub const ASTER: CarModel = CarModel {
    body: ASTER_BODY,
    cabin: ASTER_CABIN,
    round: [0.04, 0.08, 0.12],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.03,
    roof_crown: 0.03,
    dress: aster_dress,
    livery: aster_livery,
    stripes: (0.08, 0.24),
    door: (0.3, 0.44, 0.34),
    spokes: 8,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(YELLOW_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.04, lip: 0.08, out: 0.035, role: Role::Paint, flare: true },
    exhaust: &[[0.2, 0.3, -2.07], [-0.2, 0.3, -2.07]],
    voice: 4,
};

// ================================================================== Kestrel 1600: classic RWD rally saloon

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

fn kestrel_dress(k: &mut Kit) {
    k.top_glass(0.5, 0.03, 0.06);
    k.top_glass(-1.03, -1.42, 0.07);
    k.side_window((0.45, 0.0), (-0.5, -0.5), 0.03, 0.05, Role::Glass);
    k.side_window((-0.56, -0.56), (-1.3, -0.98), 0.03, 0.05, Role::Glass);
    // four round lamps in a black grille, chrome bumpers, two big spot lamps
    k.laid(Proj::Front, &rect(0.0, 0.56, 0.72, 0.1), Role::Black, 3, false);
    for x in [0.42f32, 0.62] {
        k.laid(Proj::Front, &circle(x, 0.56, 0.075), Role::Chrome, 4, true);
        k.laid(Proj::Front, &circle(x, 0.56, 0.06), Role::Head, 5, true);
    }
    k.part([0.0, 0.34, 2.08], [1.66, 0.08, 0.08], 0.03, Role::Chrome, false);
    k.part([0.0, 0.38, -2.08], [1.66, 0.08, 0.08], 0.03, Role::Chrome, false);
    k.spot([0.22, 0.48, 2.12], 0.1, 0.08, true);
    k.laid(Proj::Front, &rrect(0.66, 0.42, 0.06, 0.02, 0.01), Role::Amber, 3, true);
    // a matt black panel against the glare in front of the windscreen, sills
    if k.own_bonnet() {
        k.decal(Proj::Top, &rrect(0.0, 0.84, 0.5, 0.3, 0.04), Role::Dark, 1);
    }
    sills(k, 0.0, 0.1, Role::Dark);
    // tail lights, mud flaps, mirrors, exhaust, roof vent
    k.laid(Proj::Back, &rect(0.58, 0.58, 0.16, 0.055), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.58, 0.58, 0.145, 0.042), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.52, 0.2, 0.055), Role::Plate, 3, false);
    k.part([0.78, 0.2, -1.62], [0.2, 0.26, 0.02], 0.005, Role::Dark, true);
    k.mirrors(0.45, 0.88, 0.84, Role::Chrome);
    if k.own_exhaust() {
        k.rod([-0.45, 0.24, -2.0], [-0.45, 0.24, -2.14], 0.04, 0.04, 12, Role::Chrome, true, false);
    }
    if k.own_roof() {
        k.part([0.0, 1.38, -0.5], [0.3, 0.04, 0.24], 0.015, Role::Black, false);
    }
    seams(k, &[0.45, -0.53, -1.3]);
    handles(k, &[0.25, -0.68], 0.6);
}

fn kestrel_livery(k: &mut Kit) {
    // a contrasting roof and a band along the sides
    k.decal(Proj::Top, &rect(0.0, -0.5, 0.62, 0.48), Role::Second, 0);
    k.side_strip(2.0, -2.0, 0.55, 0.68, Role::Second, 0);
}

pub const KESTREL: CarModel = CarModel {
    body: KESTREL_BODY,
    cabin: KESTREL_CABIN,
    round: [0.03, 0.05, 0.08],
    cabin_round: [0.02, 0.04, 0.07],
    crown: 0.02,
    roof_crown: 0.025,
    dress: kestrel_dress,
    livery: kestrel_livery,
    stripes: (0.1, 0.25),
    door: (0.0, 0.46, 0.34),
    spokes: 8,
    dish: false,
    rim: Role::Chrome,
    caliper: None,
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.045, lip: 0.05, out: 0.02, role: Role::Paint, flare: true },
    exhaust: &[[-0.45, 0.24, -2.15]],
    voice: 5,
};

// ================================================================== Sabre V12: front-engined grand tourer

const SABRE_BODY: &[Station] = &[
    st(2.4, [0.24, 0.4, 0.47], [0.7, 0.74, 0.58]),
    st(2.26, [0.17, 0.54, 0.62], [0.86, 0.9, 0.72]),
    st(1.45, [0.17, 0.68, 0.76], [0.9, 0.93, 0.76]),
    st(0.5, [0.17, 0.7, 0.79], [0.9, 0.92, 0.77]),
    st(-0.8, [0.17, 0.72, 0.81], [0.92, 0.96, 0.78]),
    st(-1.55, [0.18, 0.76, 0.85], [0.95, 0.99, 0.78]),
    st(-2.15, [0.22, 0.75, 0.84], [0.9, 0.93, 0.74]),
    st(-2.4, [0.3, 0.7, 0.8], [0.82, 0.84, 0.68]),
];

const SABRE_CABIN: &[Station] = &[
    st(0.42, [0.77, 0.77, 0.77], [0.78, 0.76, 0.72]),
    st(-0.42, [0.79, 1.15, 1.21], [0.82, 0.72, 0.62]),
    st(-1.05, [0.81, 1.12, 1.18], [0.82, 0.72, 0.62]),
    st(-2.05, [0.84, 0.85, 0.86], [0.76, 0.74, 0.7]),
];

fn sabre_dress(k: &mut Kit) {
    k.top_glass(0.38, -0.38, 0.07);
    k.top_glass(-1.12, -1.95, 0.1);
    k.side_window((0.34, -0.34), (-0.92, -0.86), 0.03, 0.05, Role::Glass);
    // long swept headlights, an oval grille with chrome bars, brake ducts
    k.laid(Proj::Front, &poly(&[(0.42, 0.44), (0.8, 0.5), (0.76, 0.58), (0.46, 0.53)]), Role::Black, 3, true);
    k.laid(Proj::Front, &poly(&[(0.45, 0.455), (0.77, 0.505), (0.74, 0.565), (0.48, 0.52)]), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.34, 0.36, 0.09, 0.08), Role::Black, 3, false);
    for i in 0..4 {
        k.laid(Proj::Front, &rect(0.0, 0.285 + i as f32 * 0.035, 0.33, 0.005), Role::Chrome, 4, false);
    }
    k.laid(Proj::Front, &rrect(0.66, 0.3, 0.09, 0.03, 0.012), Role::Dark, 3, true);
    k.laid(Proj::Front, &rrect(0.72, 0.41, 0.06, 0.016, 0.008), Role::Amber, 3, true);
    // vents on the long bonnet, gills behind the front wheels
    if k.own_bonnet() {
        for x in [0.3f32, -0.3] {
            k.decal(Proj::Top, &rrect(x, 1.3, 0.09, 0.24, 0.03), Role::Black, 3);
        }
    }
    for i in 0..3 {
        let z = 0.84 - i as f32 * 0.1;
        k.sides(&poly(&[(z, 0.42), (z - 0.035, 0.42), (z - 0.075, 0.6), (z - 0.04, 0.6)]), Role::Black, 3);
    }
    // four round tail lamps, a diffuser, four tailpipes
    for x in [0.5f32, 0.72] {
        k.laid(Proj::Back, &circle(x, 0.62, 0.068), Role::Black, 3, true);
        k.laid(Proj::Back, &circle(x, 0.62, 0.055), Role::Tail, 4, true);
    }
    k.laid(Proj::Back, &rect(0.0, 0.5, 0.2, 0.055), Role::Plate, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.33, 0.7, 0.07), Role::Dark, 3, false);
    if k.own_exhaust() {
        for x in [0.34f32, 0.5] {
            k.rod([x, 0.27, -2.3], [x, 0.27, -2.46], 0.04, 0.042, 14, Role::Chrome, true, true);
        }
    }
    // a lip on the boot, a splitter, mirrors
    if k.own_wing() {
        let lip = Mat4::from_translation(vec3(0.0, 0.85, -2.26)) * Mat4::from_rotation_x(-0.12);
        k.part_at(&lip, [0.0, 0.0, 0.0], [1.3, 0.02, 0.16], 0.008, Role::Paint, false);
    }
    k.part([0.0, 0.18, 2.32], [1.4, 0.03, 0.18], 0.01, Role::Dark, false);
    k.mirrors(0.3, 0.9, 0.88, Role::Paint);
    sills(k, 0.0, 0.08, Role::Dark);
    seams(k, &[0.36, -0.88]);
    handles(k, &[-0.66], 0.66);
}

fn sabre_livery(k: &mut Kit) {
    // the lower body in the second colour, a pinstripe along the shoulder
    k.side_strip(2.3, -2.3, 0.0, 0.2, Role::Second, 0);
    k.side_strip(2.2, -2.2, 0.82, 0.86, Role::Second, 0);
}

pub const SABRE: CarModel = CarModel {
    body: SABRE_BODY,
    cabin: SABRE_CABIN,
    round: [0.04, 0.09, 0.13],
    cabin_round: [0.02, 0.06, 0.11],
    crown: 0.035,
    roof_crown: 0.03,
    dress: sabre_dress,
    livery: sabre_livery,
    stripes: (0.1, 0.22),
    door: (-0.3, 0.46, 0.34),
    spokes: 10,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.04, lip: 0.02, out: 0.008, role: Role::Paint, flare: false },
    exhaust: &[[0.42, 0.27, -2.47], [-0.42, 0.27, -2.47]],
    voice: 6,
};

// ================================================================== Comet RX: rotary-engined coupé

const COMET_BODY: &[Station] = &[
    st(2.18, [0.22, 0.34, 0.4], [0.68, 0.72, 0.58]),
    st(2.04, [0.17, 0.48, 0.56], [0.84, 0.86, 0.7]),
    st(1.25, [0.17, 0.63, 0.71], [0.86, 0.88, 0.72]),
    st(0.45, [0.17, 0.66, 0.74], [0.86, 0.87, 0.74]),
    st(-0.9, [0.17, 0.71, 0.79], [0.88, 0.91, 0.75]),
    st(-1.75, [0.19, 0.73, 0.81], [0.87, 0.88, 0.72]),
    st(-2.18, [0.26, 0.7, 0.79], [0.8, 0.8, 0.66]),
];

const COMET_CABIN: &[Station] = &[
    st(0.5, [0.74, 0.74, 0.74], [0.76, 0.74, 0.7]),
    st(-0.28, [0.76, 1.13, 1.19], [0.8, 0.7, 0.6]),
    st(-0.85, [0.78, 1.11, 1.17], [0.8, 0.7, 0.6]),
    st(-1.95, [0.8, 0.81, 0.82], [0.74, 0.72, 0.68]),
];

fn comet_dress(k: &mut Kit) {
    k.top_glass(0.47, -0.24, 0.07);
    // a big curved glass hatch
    k.top_glass(-0.9, -1.85, 0.1);
    k.side_window((0.42, -0.24), (-0.78, -0.7), 0.03, 0.05, Role::Glass);
    // pop-up headlamps, raised: pods standing on the bonnet, tilted with
    // it, a dark bezel round each lens
    let (a, b) = (k.body_at(1.6), k.body_at(1.9));
    let slope = ((a.y[2] - b.y[2]) / 0.3).atan();
    let pod = Mat4::from_translation(vec3(0.0, (a.y[2] + b.y[2]) * 0.5 - 0.015, 1.75)) * Mat4::from_rotation_x(slope);
    k.part_at(&pod, [0.5, 0.075, 0.0], [0.38, 0.15, 0.22], 0.03, Role::Paint, true);
    k.part_at(&pod, [0.5, 0.08, 0.11], [0.33, 0.1, 0.012], 0.02, Role::Black, true);
    k.part_at(&pod, [0.5, 0.08, 0.116], [0.29, 0.07, 0.01], 0.016, Role::Head, true);
    // a low intake, driving lamps and indicators in the nose
    k.laid(Proj::Front, &rrect(0.0, 0.3, 0.5, 0.06, 0.03), Role::Black, 3, false);
    k.laid(Proj::Front, &rrect(0.6, 0.36, 0.14, 0.03, 0.012), Role::Black, 3, true);
    k.laid(Proj::Front, &rrect(0.6, 0.36, 0.125, 0.02, 0.01), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.6, 0.305, 0.12, 0.016, 0.008), Role::Amber, 3, true);
    // a band of tail lights across the back
    k.laid(Proj::Back, &rect(0.0, 0.64, 0.82, 0.065), Role::Black, 3, false);
    k.laid(Proj::Back, &rect(0.56, 0.64, 0.24, 0.048), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.64, 0.3, 0.04), Role::Tail, 4, false);
    k.laid(Proj::Back, &rect(0.0, 0.47, 0.2, 0.055), Role::Plate, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.31, 0.68, 0.07), Role::Dark, 3, false);
    // a wing on the hatch, one big tailpipe, a splitter, mirrors
    if k.own_wing() {
        let wing = Mat4::from_translation(vec3(0.0, 0.93, -1.98)) * Mat4::from_rotation_x(-0.06);
        k.part_at(&wing, [0.0, 0.0, 0.0], [1.4, 0.03, 0.2], 0.012, Role::Paint, false);
        k.part_at(&wing, [0.55, -0.05, 0.02], [0.05, 0.09, 0.1], 0.01, Role::Paint, true);
    }
    if k.own_exhaust() {
        k.rod([-0.45, 0.27, -2.05], [-0.45, 0.27, -2.24], 0.055, 0.06, 14, Role::Metal, true, false);
    }
    k.part([0.0, 0.16, 2.1], [1.4, 0.03, 0.16], 0.01, Role::Dark, false);
    k.mirrors(0.4, 0.86, 0.86, Role::Paint);
    sills(k, 0.0, 0.09, Role::Dark);
    // a vent behind the front wheel
    k.sides(&poly(&[(0.86, 0.4), (0.62, 0.4), (0.62, 0.48)]), Role::Black, 3);
    seams(k, &[0.42, -0.78]);
    handles(k, &[-0.6], 0.64);
}

fn comet_livery(k: &mut Kit) {
    // two tones: the lower body in the second colour, a thin line above it
    k.side_strip(2.1, -2.1, 0.0, 0.34, Role::Second, 0);
    k.side_strip(2.0, -2.0, 0.42, 0.46, Role::Second, 0);
}

pub const COMET: CarModel = CarModel {
    body: COMET_BODY,
    cabin: COMET_CABIN,
    round: [0.04, 0.08, 0.12],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.03,
    roof_crown: 0.03,
    dress: comet_dress,
    livery: comet_livery,
    stripes: (0.1, 0.26),
    door: (-0.15, 0.44, 0.34),
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.04, lip: 0.03, out: 0.012, role: Role::Paint, flare: false },
    exhaust: &[[-0.45, 0.27, -2.25]],
    voice: 7,
};

// ================================================================== Mesa TT: desert trophy truck

const MESA_BODY: &[Station] = &[
    st(2.7, [0.72, 0.98, 1.08], [0.82, 0.86, 0.76]),
    st(2.55, [0.6, 1.1, 1.18], [0.96, 1.0, 0.88]),
    st(1.7, [0.58, 1.16, 1.24], [1.0, 1.02, 0.9]),
    st(0.75, [0.58, 1.18, 1.26], [0.98, 1.0, 0.9]),
    st(-0.6, [0.6, 1.22, 1.3], [0.98, 1.0, 0.92]),
    st(-2.45, [0.62, 1.24, 1.32], [1.0, 1.02, 0.92]),
    st(-2.7, [0.72, 1.2, 1.3], [0.94, 0.96, 0.88]),
];

const MESA_CABIN: &[Station] = &[
    st(0.75, [1.26, 1.26, 1.26], [0.92, 0.9, 0.86]),
    st(0.1, [1.27, 1.84, 1.9], [0.94, 0.86, 0.8]),
    st(-0.45, [1.29, 1.84, 1.9], [0.94, 0.86, 0.8]),
    st(-0.62, [1.3, 1.82, 1.88], [0.94, 0.86, 0.8]),
];

fn mesa_dress(k: &mut Kit) {
    k.top_glass(0.72, 0.14, 0.07);
    k.side_window((0.66, 0.12), (-0.5, -0.5), 0.04, 0.06, Role::Glass);
    // the cab's back window, laid on its back wall over the bed
    if !k.interior {
        k.laid(Proj::Back, &rrect(0.0, 1.6, 0.58, 0.12, 0.03), Role::Glass, 3, false);
    }
    // a wide black grille, square lamps, a skid plate under the nose
    k.laid(Proj::Front, &rect(0.0, 1.0, 0.66, 0.13), Role::Black, 3, false);
    k.laid(Proj::Front, &rect(0.0, 1.0, 0.6, 0.012), Role::Chrome, 4, false);
    k.laid(Proj::Front, &rrect(0.74, 1.02, 0.12, 0.075, 0.02), Role::Chrome, 4, true);
    k.laid(Proj::Front, &rrect(0.74, 1.02, 0.1, 0.06, 0.02), Role::Head, 5, true);
    k.laid(Proj::Front, &rrect(0.74, 0.9, 0.08, 0.02, 0.01), Role::Amber, 4, true);
    k.part([0.0, 0.62, 2.66], [1.5, 0.1, 0.3], 0.03, Role::Dark, false);
    // the supercharger's scoop through the bonnet
    if k.own_bonnet() {
        k.part([0.0, 1.32, 1.45], [0.5, 0.14, 0.62], 0.04, Role::Dark, false);
        k.part([0.0, 1.35, 1.77], [0.42, 0.08, 0.02], 0.01, Role::Black, false);
    }
    // a bar of lamps on the roof
    if k.own_roof() && !k.interior {
        k.part([0.0, 1.96, 0.24], [1.5, 0.05, 0.06], 0.012, Role::Dark, false);
        for x in [0.14f32, 0.42, 0.7] {
            k.spot([x, 2.02, 0.3], 0.06, 0.1, true);
        }
    }
    // the bed: a cover, its rails, a cage over it from the cab
    k.decal(Proj::Top, &rect(0.0, -1.64, 0.86, 0.98), Role::Dark, 2);
    k.part([0.97, 1.35, -1.64], [0.06, 0.07, 2.0], 0.015, Role::Dark, true);
    k.rod([0.82, 1.84, -0.66], [0.9, 1.36, -2.55], 0.035, 0.035, 8, Role::Dark, false, true);
    k.rod([0.82, 1.84, -0.66], [-0.82, 1.84, -0.66], 0.035, 0.035, 8, Role::Dark, false, false);
    // vertical tail lights, a bumper with a step, twin pipes
    k.laid(Proj::Back, &rect(0.84, 1.05, 0.07, 0.16), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.84, 1.05, 0.055, 0.145), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.92, 0.2, 0.06), Role::Plate, 3, false);
    k.part([0.0, 0.66, -2.72], [1.7, 0.14, 0.12], 0.03, Role::Dark, false);
    if k.own_exhaust() {
        k.rod([0.7, 0.6, -2.55], [0.7, 0.6, -2.8], 0.06, 0.065, 14, Role::Metal, true, true);
    }
    k.mirrors(0.62, 1.44, 1.0, Role::Dark);
    sills(k, 0.0, 0.12, Role::Dark);
    seams(k, &[0.68, -0.45]);
    handles(k, &[-0.32], 1.12);
}

fn mesa_livery(k: &mut Kit) {
    // a desert racer's colours: a wide band along the sides, a stripe over the bonnet and the cab
    k.side_strip(2.6, -2.6, 0.12, 0.42, Role::Second, 0);
    k.decal(Proj::Top, &rect(0.0, 1.0, 0.2, 1.7), Role::Second, 0);
}

pub const MESA: CarModel = CarModel {
    body: MESA_BODY,
    cabin: MESA_CABIN,
    round: [0.04, 0.06, 0.08],
    cabin_round: [0.02, 0.05, 0.08],
    crown: 0.02,
    roof_crown: 0.02,
    dress: mesa_dress,
    livery: mesa_livery,
    stripes: (0.15, 0.32),
    door: (0.2, 0.9, 0.42),
    spokes: 8,
    dish: true,
    rim: Role::Dark,
    caliper: None,
    lugs: true,
    spare: Some(([0.0, 1.42, -1.25], 0.48)),
    arch: Arch { gap: 0.08, lip: 0.12, out: 0.07, role: Role::Dark, flare: true },
    exhaust: &[[0.7, 0.6, -2.81], [-0.7, 0.6, -2.81]],
    voice: 8,
};

// ================================================================== Orca 20V: front-drive sports estate

const ORCA_BODY: &[Station] = &[
    st(2.35, [0.24, 0.46, 0.56], [0.74, 0.78, 0.66]),
    st(2.22, [0.18, 0.6, 0.7], [0.84, 0.87, 0.74]),
    st(1.4, [0.18, 0.7, 0.8], [0.87, 0.89, 0.76]),
    st(0.7, [0.18, 0.74, 0.84], [0.88, 0.89, 0.77]),
    st(-0.6, [0.18, 0.76, 0.86], [0.88, 0.9, 0.78]),
    st(-1.6, [0.19, 0.77, 0.87], [0.88, 0.9, 0.78]),
    st(-2.25, [0.22, 0.76, 0.86], [0.86, 0.87, 0.76]),
    st(-2.36, [0.3, 0.72, 0.82], [0.8, 0.8, 0.7]),
];

const ORCA_CABIN: &[Station] = &[
    st(0.75, [0.84, 0.84, 0.84], [0.8, 0.78, 0.74]),
    st(-0.05, [0.86, 1.33, 1.38], [0.84, 0.76, 0.68]),
    st(-2.0, [0.87, 1.32, 1.37], [0.84, 0.76, 0.68]),
    st(-2.3, [0.87, 1.24, 1.29], [0.82, 0.74, 0.66]),
];

fn orca_dress(k: &mut Kit) {
    k.top_glass(0.72, -0.02, 0.07);
    // three windows a side: the doors and the long quarter of an estate
    k.side_window((0.62, -0.03), (-0.74, -0.74), 0.03, 0.05, Role::Glass);
    k.side_window((-0.82, -0.82), (-1.52, -1.52), 0.03, 0.05, Role::Glass);
    k.side_window((-1.6, -1.6), (-2.16, -2.06), 0.03, 0.05, Role::Glass);
    if !k.interior {
        // the tailgate's window
        k.laid(Proj::Back, &rrect(0.0, 1.07, 0.52, 0.16, 0.03), Role::Glass, 3, false);
    }
    // square lamps either side of a slim grille, fog lamps low in the bumper
    k.laid(Proj::Front, &rect(0.56, 0.6, 0.19, 0.06), Role::Black, 3, true);
    k.laid(Proj::Front, &rect(0.56, 0.6, 0.175, 0.048), Role::Head, 4, true);
    k.laid(Proj::Front, &rect(0.0, 0.6, 0.32, 0.055), Role::Black, 3, false);
    for i in 0..3 {
        k.laid(Proj::Front, &rect(0.0, 0.57 + i as f32 * 0.03, 0.3, 0.004), Role::Chrome, 4, false);
    }
    k.laid(Proj::Front, &rect(0.0, 0.33, 0.5, 0.05), Role::Black, 3, false);
    k.laid(Proj::Front, &circle(0.6, 0.33, 0.042), Role::Black, 3, true);
    k.laid(Proj::Front, &circle(0.6, 0.33, 0.032), Role::Head, 4, true);
    k.laid(Proj::Front, &rect(0.76, 0.6, 0.03, 0.05), Role::Amber, 4, true);
    // tall tail lamps up the sides of the tailgate, wide ones under them, a
    // plate, a black bumper
    k.laid(Proj::Back, &rect(0.65, 1.05, 0.055, 0.15), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.65, 1.05, 0.043, 0.138), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.62, 0.7, 0.13, 0.05), Role::Black, 3, true);
    k.laid(Proj::Back, &rect(0.62, 0.7, 0.118, 0.038), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.6, 0.2, 0.055), Role::Plate, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.36, 0.78, 0.07), Role::Dark, 3, false);
    // rails on the roof, a spoiler over the tailgate
    if k.own_roof() && !k.interior {
        k.part([0.6, 1.425, -1.0], [0.045, 0.04, 1.9], 0.012, Role::Dark, true);
        for z in [-0.1f32, -1.9] {
            k.part([0.6, 1.4, z], [0.06, 0.05, 0.08], 0.012, Role::Dark, true);
        }
    }
    if k.own_wing() {
        k.part([0.0, 1.3, -2.24], [1.24, 0.03, 0.16], 0.012, Role::Paint, false);
    }
    if k.own_exhaust() {
        k.rod([0.45, 0.28, -2.28], [0.45, 0.28, -2.44], 0.045, 0.048, 14, Role::Metal, true, false);
    }
    k.part([0.0, 0.17, 2.26], [1.5, 0.03, 0.18], 0.01, Role::Dark, false);
    k.mirrors(0.58, 0.97, 0.88, Role::Black);
    sills(k, 0.0, 0.14, Role::Dark);
    seams(k, &[0.6, -0.78, -1.56]);
    handles(k, &[-0.6, -1.36], 0.7);
}

fn orca_livery(k: &mut Kit) {
    // touring colours: a wide band low on the sides, a pinstripe above it
    k.side_strip(2.3, -2.3, 0.14, 0.34, Role::Second, 0);
    k.side_strip(2.3, -2.3, 0.4, 0.43, Role::Second, 0);
}

pub const ORCA: CarModel = CarModel {
    body: ORCA_BODY,
    cabin: ORCA_CABIN,
    round: [0.04, 0.06, 0.09],
    cabin_round: [0.02, 0.05, 0.08],
    crown: 0.025,
    roof_crown: 0.025,
    dress: orca_dress,
    livery: orca_livery,
    stripes: (0.12, 0.3),
    door: (-0.05, 0.5, 0.36),
    spokes: 7,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.04, lip: 0.03, out: 0.012, role: Role::Paint, flare: false },
    exhaust: &[[0.45, 0.28, -2.45]],
    voice: 9,
};

// ================================================================== Vela Spider: light roadster

const VELA_BODY: &[Station] = &[
    st(1.95, [0.22, 0.4, 0.48], [0.66, 0.7, 0.56]),
    st(1.82, [0.16, 0.52, 0.6], [0.8, 0.83, 0.68]),
    st(1.15, [0.16, 0.65, 0.72], [0.84, 0.86, 0.7]),
    st(0.45, [0.16, 0.68, 0.75], [0.84, 0.85, 0.72]),
    st(-0.75, [0.16, 0.7, 0.77], [0.84, 0.85, 0.72]),
    st(-1.15, [0.17, 0.71, 0.78], [0.85, 0.86, 0.72]),
    st(-1.75, [0.2, 0.7, 0.77], [0.8, 0.82, 0.68]),
    st(-1.95, [0.26, 0.65, 0.73], [0.72, 0.74, 0.6]),
];

const VELA_CABIN: &[Station] = &[
    st(0.48, [0.75, 0.75, 0.75], [0.74, 0.72, 0.68]),
    st(0.0, [0.77, 1.1, 1.14], [0.76, 0.68, 0.6]),
    st(-0.55, [0.78, 1.1, 1.14], [0.76, 0.68, 0.6]),
    st(-1.08, [0.78, 0.81, 0.81], [0.74, 0.72, 0.68]),
];

fn vela_dress(k: &mut Kit) {
    k.top_glass(0.46, 0.0, 0.06);
    if !k.interior {
        // the hood up: black cloth over the cabin, a small window at the back
        k.decal(Proj::Top, &rect(0.0, -0.53, 0.66, 0.5), Role::Dark, 2);
        k.sides(&poly(&[(-0.01, 0.84), (-1.07, 0.8), (-0.56, 1.13), (-0.01, 1.13)]), Role::Dark, 2);
        k.decal(Proj::Top, &rrect(0.0, -0.86, 0.34, 0.09, 0.03), Role::Glass, 3);
    }
    k.side_window((0.42, -0.02), (-0.46, -0.46), 0.03, 0.04, Role::Glass);
    // oval lamps, a small smiling mouth, indicators in the corners
    k.laid(Proj::Front, &rrect(0.5, 0.43, 0.13, 0.05, 0.045), Role::Black, 3, true);
    k.laid(Proj::Front, &rrect(0.5, 0.43, 0.115, 0.038, 0.035), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.3, 0.24, 0.055, 0.05), Role::Black, 3, false);
    k.laid(Proj::Front, &rrect(0.62, 0.3, 0.05, 0.018, 0.01), Role::Amber, 3, true);
    // round-cornered tail lamps, a plate, a diffuser
    k.laid(Proj::Back, &rrect(0.52, 0.6, 0.15, 0.045, 0.03), Role::Black, 3, true);
    k.laid(Proj::Back, &rrect(0.52, 0.6, 0.135, 0.034, 0.025), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.45, 0.18, 0.05), Role::Plate, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.3, 0.56, 0.06), Role::Dark, 3, false);
    if k.own_wing() {
        let lip = Mat4::from_translation(vec3(0.0, 0.79, -1.8)) * Mat4::from_rotation_x(-0.12);
        k.part_at(&lip, [0.0, 0.0, 0.0], [1.0, 0.02, 0.14], 0.008, Role::Paint, false);
    }
    if k.own_exhaust() {
        k.rod([0.32, 0.26, -1.86], [0.32, 0.26, -2.0], 0.04, 0.042, 14, Role::Chrome, true, false);
    }
    k.part([0.0, 0.16, 1.9], [1.2, 0.025, 0.14], 0.01, Role::Dark, false);
    k.mirrors(0.3, 0.84, 0.82, Role::Paint);
    sills(k, 0.0, 0.08, Role::Dark);
    // a vent behind each front wheel
    k.sides(&poly(&[(0.76, 0.46), (0.6, 0.46), (0.6, 0.55)]), Role::Black, 3);
    seams(k, &[0.42, -0.56]);
    handles(k, &[-0.44], 0.62);
}

fn vela_livery(k: &mut Kit) {
    k.top_stripes(0.05, 0.12, Role::Second);
}

pub const VELA: CarModel = CarModel {
    body: VELA_BODY,
    cabin: VELA_CABIN,
    round: [0.04, 0.08, 0.12],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.03,
    roof_crown: 0.03,
    dress: vela_dress,
    livery: vela_livery,
    stripes: (0.08, 0.2),
    door: (-0.1, 0.42, 0.3),
    spokes: 8,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(YELLOW_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.035, lip: 0.025, out: 0.008, role: Role::Paint, flare: false },
    exhaust: &[[0.32, 0.26, -2.01]],
    voice: 10,
};

// ================================================================== Wren 1.0T: front-drive hot hatch

const WREN_BODY: &[Station] = &[
    st(1.9, [0.24, 0.46, 0.56], [0.7, 0.74, 0.6]),
    st(1.78, [0.17, 0.6, 0.7], [0.82, 0.85, 0.7]),
    st(1.1, [0.17, 0.71, 0.8], [0.86, 0.88, 0.72]),
    st(0.6, [0.17, 0.74, 0.84], [0.86, 0.88, 0.73]),
    st(-0.6, [0.17, 0.77, 0.87], [0.86, 0.88, 0.74]),
    st(-1.3, [0.17, 0.79, 0.89], [0.87, 0.89, 0.74]),
    st(-1.8, [0.2, 0.8, 0.9], [0.84, 0.86, 0.72]),
    st(-1.92, [0.28, 0.76, 0.86], [0.78, 0.8, 0.68]),
];

const WREN_CABIN: &[Station] = &[
    st(0.6, [0.84, 0.84, 0.84], [0.8, 0.78, 0.74]),
    st(-0.12, [0.86, 1.34, 1.4], [0.84, 0.74, 0.64]),
    st(-1.45, [0.88, 1.33, 1.39], [0.84, 0.74, 0.64]),
    st(-1.86, [0.9, 1.02, 1.04], [0.8, 0.76, 0.7]),
];

fn wren_dress(k: &mut Kit) {
    k.top_glass(0.56, -0.08, 0.07);
    k.top_glass(-1.5, -1.8, 0.08);
    // three doors: a long door window and a small quarter light
    k.side_window((0.5, -0.08), (-0.78, -0.78), 0.03, 0.05, Role::Glass);
    k.side_window((-0.86, -0.86), (-1.42, -1.32), 0.03, 0.05, Role::Glass);
    // swept lamps, a slim grille with a pinstripe, a wide mouth with fog lamps in its corners
    k.laid(Proj::Front, &poly(&[(0.36, 0.52), (0.72, 0.535), (0.71, 0.6), (0.4, 0.59)]), Role::Black, 3, true);
    k.laid(Proj::Front, &poly(&[(0.385, 0.53), (0.7, 0.543), (0.69, 0.59), (0.415, 0.582)]), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.0, 0.56, 0.3, 0.03, 0.012), Role::Black, 3, false);
    k.laid(Proj::Front, &rect(0.0, 0.548, 0.3, 0.004), Role::Second, 4, false);
    k.laid(Proj::Front, &rrect(0.0, 0.34, 0.55, 0.1, 0.04), Role::Black, 3, false);
    k.laid(Proj::Front, &circle(0.46, 0.34, 0.04), Role::Head, 4, true);
    k.laid(Proj::Front, &rrect(0.7, 0.47, 0.045, 0.014, 0.008), Role::Amber, 3, true);
    if k.own_bonnet() {
        k.laid(Proj::Top, &rrect(0.3, 1.25, 0.1, 0.04, 0.02), Role::Black, 3, true);
    }
    // tail lamps high on the corners, a reversing lamp, the plate, a black bumper
    k.laid(Proj::Back, &rrect(0.62, 0.75, 0.15, 0.055, 0.02), Role::Black, 3, true);
    k.laid(Proj::Back, &rrect(0.62, 0.75, 0.135, 0.042, 0.018), Role::Tail, 4, true);
    k.laid(Proj::Back, &rrect(0.53, 0.73, 0.03, 0.015, 0.008), Role::White, 5, true);
    k.laid(Proj::Back, &rect(0.0, 0.55, 0.2, 0.055), Role::Plate, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.36, 0.72, 0.07), Role::Dark, 3, false);
    // a spoiler over the hatch, twin pipes in the middle
    if k.own_wing() {
        let lip = Mat4::from_translation(vec3(0.0, 1.37, -1.56)) * Mat4::from_rotation_x(-0.1);
        k.part_at(&lip, [0.0, 0.0, 0.0], [1.2, 0.03, 0.24], 0.012, Role::Paint, false);
    }
    if k.own_exhaust() {
        k.rod([0.09, 0.3, -1.86], [0.09, 0.3, -2.0], 0.04, 0.043, 14, Role::Chrome, true, true);
    }
    k.part([0.0, 0.17, 1.84], [1.4, 0.025, 0.16], 0.01, Role::Dark, false);
    k.mirrors(0.42, 0.97, 0.86, Role::Paint);
    sills(k, 0.0, 0.1, Role::Dark);
    k.decal(Proj::Right, &circle(-1.55, 0.7, 0.04), Role::Black, 2);
    seams(k, &[0.52, -0.82]);
    handles(k, &[-0.66], 0.7);
}

fn wren_livery(k: &mut Kit) {
    // a roof in the second colour, two thin stripes low along the sides
    k.decal(Proj::Top, &rect(0.0, -0.8, 0.66, 0.62), Role::Second, 0);
    k.side_strip(1.82, -1.86, 0.1, 0.14, Role::Second, 0);
    k.side_strip(1.82, -1.86, 0.18, 0.2, Role::Second, 0);
}

pub const WREN: CarModel = CarModel {
    body: WREN_BODY,
    cabin: WREN_CABIN,
    round: [0.04, 0.08, 0.11],
    cabin_round: [0.02, 0.05, 0.1],
    crown: 0.03,
    roof_crown: 0.035,
    dress: wren_dress,
    livery: wren_livery,
    stripes: (0.1, 0.24),
    door: (-0.1, 0.5, 0.34),
    spokes: 10,
    dish: false,
    rim: Role::Dark,
    caliper: Some(RED_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.035, lip: 0.035, out: 0.014, role: Role::Paint, flare: false },
    exhaust: &[[0.09, 0.3, -2.01], [-0.09, 0.3, -2.01]],
    voice: 11,
};

// ================================================================== Draco V10: mid-engined supercar

const DRACO_BODY: &[Station] = &[
    st(2.25, [0.2, 0.32, 0.38], [0.78, 0.82, 0.64]),
    st(2.12, [0.14, 0.48, 0.54], [0.9, 0.94, 0.76]),
    st(1.42, [0.14, 0.75, 0.8], [0.96, 0.98, 0.8]),
    st(0.85, [0.14, 0.74, 0.8], [0.96, 0.98, 0.8]),
    st(-0.4, [0.14, 0.7, 0.76], [0.96, 0.99, 0.82]),
    st(-1.23, [0.15, 0.78, 0.84], [0.98, 1.0, 0.84]),
    st(-2.02, [0.18, 0.77, 0.83], [0.96, 0.98, 0.82]),
    st(-2.25, [0.26, 0.7, 0.77], [0.9, 0.92, 0.76]),
];

const DRACO_CABIN: &[Station] = &[
    st(0.85, [0.8, 0.8, 0.8], [0.86, 0.84, 0.78]),
    st(0.0, [0.78, 1.14, 1.19], [0.9, 0.76, 0.6]),
    st(-0.7, [0.78, 1.14, 1.19], [0.9, 0.76, 0.6]),
    st(-1.8, [0.84, 0.88, 0.9], [0.88, 0.84, 0.78]),
];

fn draco_dress(k: &mut Kit) {
    k.top_glass(0.8, 0.02, 0.06);
    k.side_window((0.76, 0.02), (-0.72, -0.62), 0.03, 0.05, Role::Glass);
    if !k.interior {
        // the engine under glass, behind louvres
        k.decal(Proj::Top, &rrect(0.0, -1.25, 0.34, 0.4, 0.04), Role::Glass, 3);
        for i in 0..5 {
            k.decal(Proj::Top, &rect(0.0, -0.95 - i as f32 * 0.15, 0.34, 0.018), Role::Black, 4);
        }
    }
    // slim slanted lamps on the face of the nose (not over its edge, where a
    // sticker would fold), the indicator at their outer end, three intakes
    // low in the nose, a splitter
    k.laid(Proj::Front, &poly(&[(0.4, 0.44), (0.82, 0.41), (0.83, 0.46), (0.43, 0.5)]), Role::Black, 3, true);
    k.laid(Proj::Front, &poly(&[(0.43, 0.448), (0.74, 0.426), (0.745, 0.464), (0.455, 0.49)]), Role::Head, 4, true);
    k.laid(Proj::Front, &poly(&[(0.76, 0.424), (0.815, 0.42), (0.82, 0.455), (0.765, 0.46)]), Role::Amber, 4, true);
    k.laid(Proj::Front, &rrect(0.55, 0.28, 0.2, 0.07, 0.03), Role::Black, 3, true);
    k.laid(Proj::Front, &rrect(0.0, 0.28, 0.24, 0.05, 0.02), Role::Black, 3, false);
    if k.own_bonnet() {
        k.laid(Proj::Top, &rrect(0.22, 1.72, 0.12, 0.1, 0.03), Role::Black, 3, true);
    }
    k.part([0.0, 0.15, 2.18], [1.6, 0.025, 0.18], 0.01, Role::Dark, false);
    // big intakes ahead of the rear wheels
    k.sides(&poly(&[(-0.42, 0.3), (-0.78, 0.3), (-0.78, 0.66), (-0.5, 0.6)]), Role::Black, 3);
    // slim tail lamps joined by a light bar, the engine's grille, a diffuser with fins
    k.laid(Proj::Back, &rrect(0.6, 0.66, 0.24, 0.035, 0.015), Role::Black, 3, true);
    k.laid(Proj::Back, &rrect(0.6, 0.66, 0.225, 0.022, 0.01), Role::Tail, 4, true);
    k.laid(Proj::Back, &rect(0.0, 0.66, 0.36, 0.006), Role::Tail, 4, false);
    k.laid(Proj::Back, &rect(0.0, 0.52, 0.8, 0.08), Role::Black, 3, false);
    k.laid(Proj::Back, &rect(0.0, 0.52, 0.2, 0.055), Role::Plate, 4, false);
    k.laid(Proj::Back, &rect(0.0, 0.32, 0.78, 0.08), Role::Dark, 3, false);
    for x in [0.0f32, 0.18, 0.5] {
        k.part([x, 0.31, -2.2], [0.02, 0.1, 0.24], 0.005, Role::Dark, x > 0.0);
    }
    if k.own_exhaust() {
        k.rod([0.32, 0.38, -2.14], [0.32, 0.38, -2.3], 0.055, 0.058, 16, Role::Metal, true, true);
    }
    // a fixed wing on two stalks
    if k.own_wing() {
        k.part([0.0, 1.05, -2.0], [1.7, 0.035, 0.32], 0.012, Role::Paint, false);
        k.part([0.45, 0.94, -1.98], [0.04, 0.2, 0.12], 0.01, Role::Dark, true);
    }
    k.mirrors(0.62, 0.9, 0.95, Role::Paint);
    sills(k, 0.0, 0.12, Role::Dark);
    seams(k, &[0.78, -0.4]);
}

fn draco_livery(k: &mut Kit) {
    // racing colours: a wide stripe off the middle over the whole car, the sills in the second colour
    k.decal(Proj::Top, &rect(0.3, 0.0, 0.09, 2.3), Role::Second, 0);
    k.side_strip(2.15, -2.2, 0.0, 0.14, Role::Second, 0);
}

pub const DRACO: CarModel = CarModel {
    body: DRACO_BODY,
    cabin: DRACO_CABIN,
    round: [0.04, 0.09, 0.13],
    cabin_round: [0.02, 0.06, 0.12],
    crown: 0.03,
    roof_crown: 0.035,
    dress: draco_dress,
    livery: draco_livery,
    stripes: (0.1, 0.26),
    door: (0.2, 0.46, 0.3),
    spokes: 5,
    dish: false,
    rim: Role::Chrome,
    caliper: Some(YELLOW_CALIPER),
    lugs: false,
    spare: None,
    arch: Arch { gap: 0.03, lip: 0.035, out: 0.012, role: Role::Paint, flare: false },
    exhaust: &[[0.32, 0.38, -2.31], [-0.32, 0.38, -2.31]],
    voice: 12,
};
