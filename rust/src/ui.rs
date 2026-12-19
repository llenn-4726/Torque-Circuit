//! Menu widgets: a list of rows (keyboard, gamepad and mouse), the map
//! preview, the car turntable and the stat bars.

use crate::cars::{all_specs, Livery, Stats, STAT_NAMES};
use crate::gfx::{panel, text, text_center, text_right, text_width, with_alpha, Batch, Light};
use crate::input::Nav;
use crate::maps::all_maps;
use crate::track::{Layout, Track};
use crate::gpu::Env;
use crate::world::{body_matrix, draw_car, map_accent, CarPose, CarView, Cockpit};
use macroquad::prelude::*;

pub const ACCENT: Color = Color::new(1.0, 0.45, 0.12, 1.0);
pub const DIM: Color = Color::new(0.75, 0.77, 0.82, 1.0);

/// One line of a menu: a label and, for settings, a value changed with left/right.
pub struct Row {
    pub label: String,
    pub value: Option<String>,
    pub enabled: bool,
}

impl Row {
    pub fn button(label: impl Into<String>) -> Row {
        Row { label: label.into(), value: None, enabled: true }
    }
    pub fn value(label: impl Into<String>, value: impl Into<String>) -> Row {
        Row { label: label.into(), value: Some(value.into()), enabled: true }
    }
    pub fn disabled(mut self, off: bool) -> Row {
        self.enabled = !off;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// left (-1) or right (+1) on a value row
    Adjust(i32),
    Activate,
    Back,
}

/// Selection state of a row list.
pub struct Menu {
    pub sel: usize,
    last_mouse: Vec2,
    /// row height at scale 1 (46 by default)
    pub row: f32,
    /// the highlight glides to the selected row: its place, in rows (-1: not drawn yet)
    bar: f32,
}

impl Default for Menu {
    fn default() -> Self {
        Menu::new()
    }
}

impl Menu {
    pub fn new() -> Menu {
        Menu { sel: 0, last_mouse: vec2(-1.0, -1.0), row: 46.0, bar: -1.0 }
    }

    /// Draws the rows in a column and returns the action of this frame, if any.
    pub fn run(&mut self, rows: &[Row], x: f32, y: f32, w: f32, nav: Nav) -> Option<(usize, Action)> {
        let s = scale();
        let row_h = self.row * s;
        self.navigate(rows, x, y, w, row_h, nav).flatten()
    }

    /// Keyboard, gamepad and mouse over rows `row_h` apart, then the rows
    /// drawn; returns the action of this frame. `None` twice: no rows, or
    /// nothing done.
    fn navigate(&mut self, rows: &[Row], x: f32, y: f32, w: f32, row_h: f32, nav: Nav) -> Option<Option<(usize, Action)>> {
        let s = scale();
        let count = rows.len();
        if count == 0 {
            return None;
        }
        self.sel = self.sel.min(count - 1);
        let step = |sel: usize, d: i32| -> usize {
            let mut k = sel as i32;
            for _ in 0..count {
                k = (k + d).rem_euclid(count as i32);
                if rows[k as usize].enabled {
                    break;
                }
            }
            k as usize
        };
        if !rows[self.sel].enabled {
            self.sel = step(self.sel, 1);
        }
        let mut action = None;
        if nav.up {
            self.sel = step(self.sel, -1);
        }
        if nav.down {
            self.sel = step(self.sel, 1);
        }
        if nav.left && rows[self.sel].value.is_some() {
            action = Some((self.sel, Action::Adjust(-1)));
        }
        if nav.right && rows[self.sel].value.is_some() {
            action = Some((self.sel, Action::Adjust(1)));
        }
        if nav.ok {
            action = Some((self.sel, if rows[self.sel].value.is_some() { Action::Adjust(1) } else { Action::Activate }));
        }
        if nav.back {
            action = Some((self.sel, Action::Back));
        }

        // mouse: hover selects, click activates (or steps a value on its arrows)
        let m = vec2(mouse_position().0, mouse_position().1);
        let moved = m.distance(self.last_mouse) > 0.5;
        self.last_mouse = m;
        for (i, r) in rows.iter().enumerate() {
            let ry = y + i as f32 * row_h;
            let inside = m.x >= x && m.x <= x + w && m.y >= ry && m.y < ry + row_h - 4.0;
            if inside && r.enabled {
                if moved {
                    self.sel = i;
                }
                if is_mouse_button_pressed(MouseButton::Left) {
                    self.sel = i;
                    action = Some((i, if r.value.is_some() { Action::Adjust(if m.x < x + w * 0.62 { -1 } else { 1 }) } else { Action::Activate }));
                }
            }
        }

        // the highlight slides to the selected row
        let target = self.sel as f32;
        self.bar = if self.bar < 0.0 { target } else { self.bar + (target - self.bar) * (1.0 - (-get_frame_time() * 18.0).exp()) };
        if (self.bar - target).abs() < 0.01 {
            self.bar = target;
        }
        if self.row > 0.0 {
            self.draw_rows(rows, x, y, w, row_h, s);
        }
        Some(action)
    }

    /// The rows: leaning bands, the selected one lit in the accent colour.
    fn draw_rows(&self, rows: &[Row], x: f32, y: f32, w: f32, row_h: f32, s: f32) {
        let h = row_h - 6.0 * s;
        let k = h * 0.28;
        for i in 0..rows.len() {
            skew_rect(x, y + i as f32 * row_h, w, h, k, Color::new(0.03, 0.04, 0.08, 0.78), Color::new(0.03, 0.04, 0.08, 0.5));
        }
        let by = y + self.bar * row_h;
        skew_rect(x, by, w, h, k, ACCENT, Color::new(0.82, 0.22, 0.06, 0.92));
        skew_rect(x, by, 7.0 * s, h, k, WHITE, WHITE);
        skew_rect(x + 3.0 * s, by + h, w, 3.0 * s, 0.0, with_alpha(ACCENT, 0.35), with_alpha(ACCENT, 0.0));
        for (i, r) in rows.iter().enumerate() {
            let ry = y + i as f32 * row_h;
            let selected = i == self.sel;
            // the selected label steps right as the bar arrives
            let near = (1.0 - (self.bar - i as f32).abs()).clamp(0.0, 1.0);
            let c = if !r.enabled { with_alpha(DIM, 0.4) } else if selected { WHITE } else { DIM };
            let base = ry + h * 0.66;
            text(&r.label, x + (24.0 + 8.0 * near) * s, base, 22.0 * s, c);
            if let Some(v) = &r.value {
                let size = 21.0 * s;
                let right = x + w + k * 0.3 - 18.0 * s;
                if selected {
                    // the value in a darker slot, with its arrows
                    let vw = text_width(v, size);
                    let slot = vw + 56.0 * s;
                    skew_rect(right - slot + 8.0 * s, ry + 6.0 * s, slot, h - 12.0 * s, k * 0.6, Color::new(0.0, 0.0, 0.0, 0.28), Color::new(0.0, 0.0, 0.0, 0.18));
                    text_right(v, right - 20.0 * s, base, size, WHITE);
                    let mid = ry + h * 0.5;
                    arrow(right - slot + 22.0 * s, mid, -1.0, 6.0 * s, WHITE);
                    arrow(right - 2.0 * s, mid, 1.0, 6.0 * s, WHITE);
                } else {
                    text_right(v, right - 20.0 * s, base, size, c);
                }
            }
        }
    }

    /// The main menu: big leaning cards, a title and a line each; returns
    /// the action of this frame.
    pub fn cards(&mut self, items: &[(&str, &str)], x: f32, y: f32, w: f32, nav: Nav) -> Option<(usize, Action)> {
        let s = scale();
        let rows: Vec<Row> = items.iter().map(|(t, _)| Row::button(*t)).collect();
        let card_h = 60.0 * s;
        let saved = self.row;
        self.row = 0.0;
        let action = self.navigate(&rows, x, y, w, card_h, nav).flatten();
        self.row = saved;
        let h = card_h - 8.0 * s;
        let k = h * 0.3;
        for (i, (title, line)) in items.iter().enumerate() {
            let cy = y + i as f32 * card_h;
            let near = (1.0 - (self.bar - i as f32).abs()).clamp(0.0, 1.0);
            let cw = w + 40.0 * s * near;
            skew_rect(x, cy, cw, h, k, Color::new(0.03, 0.04, 0.08, 0.8), Color::new(0.03, 0.04, 0.08, 0.35));
            if near > 0.0 {
                skew_rect(x, cy, cw, h, k, with_alpha(ACCENT, near), Color::new(0.82, 0.22, 0.06, 0.9 * near));
                skew_rect(x, cy, 7.0 * s, h, k, with_alpha(WHITE, near), with_alpha(WHITE, near));
            }
            let selected = i == self.sel;
            let tx = x + (26.0 + 10.0 * near) * s;
            if line.is_empty() {
                text(title, tx, cy + h * 0.66, 24.0 * s, if selected { WHITE } else { DIM });
            } else {
                text(title, tx, cy + h * 0.47, 25.0 * s, if selected { WHITE } else { Color::new(0.9, 0.91, 0.94, 1.0) });
                text(line, tx, cy + h * 0.83, 15.0 * s, if selected { with_alpha(WHITE, 0.9) } else { with_alpha(DIM, 0.75) });
            }
        }
        action
    }
}

/// A band leaning right: its top edge `k` further right than its bottom,
/// shaded from `left` to `right`.
pub fn skew_rect(x: f32, y: f32, w: f32, h: f32, k: f32, left: Color, right: Color) {
    let v = |px: f32, py: f32, c: Color| Vertex::new2(vec3(px, py, 0.0), Vec2::ZERO, c);
    draw_mesh(&Mesh { vertices: vec![v(x + k, y, left), v(x + w + k, y, right), v(x + w, y + h, right), v(x, y + h, left)], indices: vec![0, 1, 2, 0, 2, 3], texture: None });
}

/// A small triangle pointing left (`dir` < 0) or right, centred on (x, y).
pub fn arrow(x: f32, y: f32, dir: f32, r: f32, c: Color) {
    draw_triangle(vec2(x + dir * r, y), vec2(x - dir * r * 0.6, y - r), vec2(x - dir * r * 0.6, y + r), c);
}

/// UI scale for the window height (1 at 900 px).
pub fn scale() -> f32 {
    (screen_height() / 900.0).clamp(0.7, 1.6)
}

pub fn title(t: &str, sub: &str) {
    let s = scale();
    text(t, 60.0 * s, 92.0 * s, 52.0 * s, WHITE);
    speed_line(60.0 * s, 106.0 * s, text_width(t, 52.0 * s).min(500.0 * s), s);
    text(sub, 60.0 * s, 142.0 * s, 20.0 * s, DIM);
}

/// The accent line under a title, trailed by three dashes.
pub fn speed_line(x: f32, y: f32, w: f32, s: f32) {
    let h = 5.0 * s;
    skew_rect(x, y, w, h, 3.0 * s, ACCENT, ACCENT);
    let mut dx = x + w + 10.0 * s;
    for (len, a) in [(34.0, 0.7), (20.0, 0.45), (10.0, 0.25)] {
        skew_rect(dx, y, len * s, h, 3.0 * s, with_alpha(ACCENT, a), with_alpha(ACCENT, a));
        dx += (len + 8.0) * s;
    }
}

/// Darkens the background so menus stay readable over the demo race.
pub fn shade_left(width: f32) {
    let h = screen_height();
    let dark = Color::new(0.0, 0.0, 0.03, 0.78);
    let clear = Color::new(0.0, 0.0, 0.03, 0.0);
    let v = |x: f32, y: f32, c: Color| Vertex::new2(vec3(x, y, 0.0), Vec2::ZERO, c);
    let mid = width * 0.45;
    draw_mesh(&Mesh {
        vertices: vec![v(0.0, 0.0, dark), v(mid, 0.0, dark), v(mid, h, dark), v(0.0, h, dark), v(width, 0.0, clear), v(width, h, clear)],
        indices: vec![0, 1, 2, 0, 2, 3, 1, 4, 5, 1, 5, 2],
        texture: None,
    });
}

thread_local! {
    static PREVIEW: std::cell::RefCell<Option<((usize, Layout), std::rc::Rc<Track>)>> = const { std::cell::RefCell::new(None) };
}

/// The track of a map preview, built once while the same one is shown.
pub fn preview_track(map_index: usize, layout: Layout) -> std::rc::Rc<Track> {
    PREVIEW.with(|cell| {
        let mut slot = cell.borrow_mut();
        match &*slot {
            Some((key, t)) if *key == (map_index, layout) => t.clone(),
            _ => {
                let t = std::rc::Rc::new(Track::for_map(&all_maps()[map_index], layout));
                *slot = Some(((map_index, layout), t.clone()));
                t
            }
        }
    })
}

/// Track outline of a map, fitted into a box; `record` is shown at the bottom.
pub fn draw_map_preview(map_index: usize, layout: Layout, x: f32, y: f32, w: f32, h: f32, record: String) {
    let s = scale();
    let map = &all_maps()[map_index];
    let accent = map_accent(map);
    panel(x, y, w, h, 0.7);
    text(map.name, x + 20.0 * s, y + 40.0 * s, 30.0 * s, WHITE);
    text(map.subtitle, x + 20.0 * s, y + 66.0 * s, 18.0 * s, accent);
    let track = preview_track(map_index, layout);
    let label = if all_maps()[map_index].route.is_some() { (if layout.reverse { "De B vers A" } else { "De A vers B" }).to_string() } else { layout.label() };
    text_right(&label, x + w - 20.0 * s, y + 40.0 * s, 18.0 * s, DIM);
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for p in &track.center {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let area = (x + 20.0 * s, y + 84.0 * s, w - 40.0 * s, h - 190.0 * s);
    let span = hi - lo;
    let k = (area.2 / span.x).min(area.3 / span.y);
    let off = vec2(area.0 + (area.2 - span.x * k) * 0.5, area.1 + (area.3 - span.y * k) * 0.5);
    let pt = |p: Vec2| vec2(off.x + (hi.x - p.x) * k, off.y + (hi.y - p.y) * k);
    let n = track.len();
    for i in 0..track.segments() {
        let a = pt(track.center[i]);
        let b = pt(track.center[track.next(i)]);
        draw_line(a.x, a.y, b.x, b.y, 9.0 * s, Color::new(0.0, 0.0, 0.0, 0.5));
    }
    for i in 0..track.segments() {
        let a = pt(track.center[i]);
        let b = pt(track.center[track.next(i)]);
        draw_line(a.x, a.y, b.x, b.y, 5.0 * s, accent);
    }
    let st = pt(track.center[track.start]);
    draw_circle(st.x, st.y, 6.0 * s, WHITE);
    if track.open {
        // the finish: a chequered flag
        let f = pt(track.center[track.finish]);
        for k in 0..4 {
            let c = if k % 3 == 0 { WHITE } else { BLACK };
            draw_rectangle(f.x - 6.0 * s + (k % 2) as f32 * 6.0 * s, f.y - 6.0 * s + (k / 2) as f32 * 6.0 * s, 6.0 * s, 6.0 * s, c);
        }
        draw_rectangle_lines(f.x - 7.0 * s, f.y - 7.0 * s, 14.0 * s, 14.0 * s, 2.0, WHITE);
    }
    // which way the cars go: an arrow a little after the start
    let ahead = track.step(track.start, (n / 30).max(1) as isize);
    let (a, b) = (pt(track.center[ahead]), pt(track.center[track.step(ahead, 2)]));
    let d = (b - a).normalize_or_zero();
    let side = vec2(-d.y, d.x);
    let tip = b + d * 10.0 * s;
    draw_triangle(tip, b - d * 6.0 * s + side * 8.0 * s, b - d * 6.0 * s - side * 8.0 * s, WHITE);
    // description, wrapped
    let mut ly = y + h - 96.0 * s;
    for line in wrap(map.description, 17.0 * s, w - 40.0 * s) {
        text(&line, x + 20.0 * s, ly, 17.0 * s, DIM);
        ly += 22.0 * s;
    }
    let what = if track.open { "Étape" } else { "Longueur" };
    text(&format!("{what} {:.2} km   ·   Record : {record}", track.stage() / 1000.0), x + 20.0 * s, y + h - 22.0 * s, 17.0 * s, WHITE);
}

/// A word wider than `width` (a file path) is cut anywhere.
fn split_long(word: &str, size: f32, width: f32) -> Vec<String> {
    if text_width(word, size) <= width {
        return vec![word.to_string()];
    }
    let mut pieces = Vec::new();
    let mut piece = String::new();
    for c in word.chars() {
        piece.push(c);
        if piece.chars().count() > 1 && text_width(&piece, size) > width {
            piece.pop();
            pieces.push(std::mem::replace(&mut piece, c.to_string()));
        }
    }
    pieces.push(piece);
    pieces
}

/// Splits a text into lines no wider than `width`.
pub fn wrap(t: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let words = t.split(' ').flat_map(|w| split_long(w, size, width));
    for word in words {
        let word = word.as_str();
        let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && text_width(&candidate, size) > width {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = candidate;
        }
    }
    lines.push(line);
    lines
}

/// The four stat bars; `preview` shows what an upgrade would change.
pub fn draw_stats(stats: &Stats, preview: Option<&Stats>, x: f32, y: f32, w: f32) {
    let s = scale();
    let bars = stats.bars();
    let values = [
        format!("{:.0} km/h", stats.top_speed_kmh),
        format!("0-100 en {:.2} s", stats.zero_to_100),
        format!("{:.2} g", stats.grip_g),
        format!("100-0 en {:.1} m", stats.braking_100_m),
    ];
    for k in 0..4 {
        let ry = y + k as f32 * 52.0 * s;
        text(STAT_NAMES[k], x, ry + 18.0 * s, 18.0 * s, WHITE);
        text_right(&values[k], x + w, ry + 18.0 * s, 16.0 * s, DIM);
        let by = ry + 26.0 * s;
        draw_rectangle(x, by, w, 12.0 * s, Color::new(1.0, 1.0, 1.0, 0.12));
        if let Some(p) = preview {
            let pb = p.bars()[k];
            let c = if pb >= bars[k] { Color::new(0.3, 1.0, 0.45, 0.9) } else { Color::new(1.0, 0.3, 0.25, 0.9) };
            draw_rectangle(x, by, w * pb, 12.0 * s, c);
        }
        draw_rectangle(x, by, w * bars[k], 12.0 * s, ACCENT);
        for t in 1..10 {
            draw_rectangle(x + w * t as f32 * 0.1, by, 2.0, 12.0 * s, Color::new(0.0, 0.0, 0.0, 0.35));
        }
    }
}

/// Where the garage camera stands: round the car (`yaw`: 0 in front, PI/2
/// on its left side), how far and how high, and the point it looks at; or
/// in the driver's seat (`seat`), looking `yaw` to the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub yaw: f32,
    pub dist: f32,
    pub height: f32,
    pub look: Vec3,
    pub seat: bool,
}

impl View {
    /// The garage's: the whole car from a little above.
    pub const ROUND: View = View { yaw: 0.6, dist: 8.0, height: 2.4, look: Vec3::new(0.0, 0.7, 0.0), seat: false };

    /// Moves a share `k` of the way to `to`, turning the short way round; in
    /// or out of the seat at once.
    pub fn toward(&mut self, to: &View, k: f32) {
        let turn = (to.yaw - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        self.yaw += turn * k;
        self.dist += (to.dist - self.dist) * k;
        self.height += (to.height - self.height) * k;
        self.look += (to.look - self.look) * k;
        self.seat = to.seat;
    }
}

/// A car on a turntable in the left part of the screen (garage, workshop),
/// seen from `view`.
pub fn draw_turntable(b: &mut Batch, car: usize, paint: usize, livery: &Livery, view: &View, night: bool) {
    let spec = &all_specs()[car];
    // background: dark studio gradient
    clear_background(if night { Color::new(0.035, 0.04, 0.055, 1.0) } else { Color::new(0.09, 0.1, 0.13, 1.0) });
    let pose = CarPose { pos: Vec2::ZERO, heading: 0.0, steer: 0.25, interior: view.seat, ..Default::default() };
    let camera = if view.seat {
        // from the driver's seat, turned a little toward the middle of the car
        let body = body_matrix(spec, &pose);
        let eye = Cockpit::of(spec).eye;
        let ahead = eye + vec3(view.yaw.sin() * 10.0, -2.7, view.yaw.cos() * 10.0);
        Camera3D { position: body.transform_point3(eye), target: body.transform_point3(ahead), up: Vec3::Y, fovy: 62f32.to_radians(), z_near: 0.05, z_far: 200.0, ..Default::default() }
    } else {
        let pos = vec3(view.look.x + view.yaw.sin() * view.dist, view.height, view.look.z + view.yaw.cos() * view.dist);
        let d = (view.look - pos).normalize();
        let right = d.cross(Vec3::Y).normalize();
        // the car left of the middle, clear of the menu on the right
        let target = view.look + right * 2.6 * view.dist / 8.0;
        Camera3D { position: pos, target, up: Vec3::Y, fovy: 45f32.to_radians(), z_near: 0.2, z_far: 200.0, ..Default::default() }
    };
    set_camera(&camera);
    let old = b.light;
    b.light = Light::studio();
    // floor: concentric rings
    for k in (0..6).rev() {
        let r = 3.5 + k as f32 * 0.6;
        let g = 0.22 - k as f32 * 0.025;
        b.disc(vec3(0.0, 0.0 + k as f32 * -0.001, 0.0), r, 40, Color::new(g, g, g + 0.02, 1.0), Color::new(g, g, g + 0.02, 1.0));
    }
    b.disc(vec3(0.0, 0.002, 0.0), 3.4, 40, Color::new(0.3, 0.31, 0.34, 1.0), Color::new(0.25, 0.26, 0.29, 1.0));
    let view = CarView::new(&camera, Env::studio(night));
    draw_car(b, None, &view, spec, paint, livery, &pose, night);
    b.flush();
    b.light = old;
    set_default_camera();
}

/// A car alone in the studio, seen from `yaw` (0: from the front, PI/2:
/// from its left side) and `pitch` above, `dist` metres away (model pictures).
#[allow(clippy::too_many_arguments)]
pub fn draw_showroom(b: &mut Batch, car: usize, paint: usize, livery: &Livery, yaw: f32, pitch: f32, dist: f32, night: bool, braking: bool) {
    let spec = &all_specs()[car];
    clear_background(if night { Color::new(0.03, 0.035, 0.05, 1.0) } else { Color::new(0.09, 0.1, 0.13, 1.0) });
    let look = vec3(0.0, 0.62, 0.0);
    let pos = look + vec3(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()) * dist;
    let camera = Camera3D { position: pos, target: look, up: Vec3::Y, fovy: 34f32.to_radians(), z_near: 0.1, z_far: 200.0, ..Default::default() };
    set_camera(&camera);
    let old = b.light;
    b.light = Light::studio();
    b.disc(vec3(0.0, -0.001, 0.0), 6.0, 48, Color::new(0.24, 0.245, 0.27, 1.0), Color::new(0.1, 0.105, 0.12, 1.0));
    let pose = CarPose { pos: Vec2::ZERO, heading: 0.0, steer: 0.2, braking, ..Default::default() };
    let view = CarView::new(&camera, Env::studio(night));
    draw_car(b, None, &view, spec, paint, livery, &pose, night);
    b.flush();
    b.light = old;
    set_default_camera();
}

/// Footer hint line.
/// The help line at the bottom: "key : action" pairs split by "·", each key
/// in a chip.
pub fn hint(t: &str) {
    let s = scale();
    let (w, h) = (screen_width(), screen_height());
    let band = 40.0 * s;
    let v = |px: f32, py: f32, c: Color| Vertex::new2(vec3(px, py, 0.0), Vec2::ZERO, c);
    let (clear, dark) = (Color::new(0.0, 0.0, 0.03, 0.0), Color::new(0.0, 0.0, 0.03, 0.7));
    draw_mesh(&Mesh { vertices: vec![v(0.0, h - band, clear), v(w, h - band, clear), v(w, h, dark), v(0.0, h, dark)], indices: vec![0, 1, 2, 0, 2, 3], texture: None });
    let size = 15.0 * s;
    let pad = 7.0 * s;
    let parts: Vec<(&str, &str)> = t.split('·').map(|p| p.trim()).filter(|p| !p.is_empty()).map(|p| p.split_once(" : ").unwrap_or(("", p))).collect();
    let gap = 26.0 * s;
    let width = |(k, a): &(&str, &str)| (if k.is_empty() { 0.0 } else { text_width(k, size) + pad * 2.0 + 8.0 * s }) + text_width(a, size);
    let total: f32 = parts.iter().map(width).sum::<f32>() + gap * parts.len().saturating_sub(1) as f32;
    let mut x = (w - total) * 0.5;
    let y = h - 14.0 * s;
    for part in &parts {
        let (k, a) = *part;
        if !k.is_empty() {
            let kw = text_width(k, size) + pad * 2.0;
            draw_rectangle(x, y - size * 1.05, kw, size * 1.45, Color::new(1.0, 1.0, 1.0, 0.14));
            draw_rectangle(x, y + size * 0.4 - 2.0 * s, kw, 2.0 * s, Color::new(1.0, 1.0, 1.0, 0.22));
            text(k, x + pad, y, size, WHITE);
            x += kw + 8.0 * s;
        }
        text(a, x, y, size, with_alpha(DIM, 0.9));
        x += text_width(a, size) + gap;
    }
}

/// Short message at the top of the screen.
pub fn toast(msg: &str, age: f32) {
    if age > 3.0 {
        return;
    }
    let s = scale();
    let a = (3.0 - age).min(1.0);
    let w = text_width(msg, 22.0 * s) + 50.0 * s;
    let x = (screen_width() - w) * 0.5;
    skew_rect(x, 24.0 * s, w, 48.0 * s, 10.0 * s, Color::new(0.05, 0.05, 0.08, 0.88 * a), Color::new(0.05, 0.05, 0.08, 0.88 * a));
    skew_rect(x, 24.0 * s, 6.0 * s, 48.0 * s, 10.0 * s, with_alpha(ACCENT, a), with_alpha(ACCENT, a));
    text_center(msg, screen_width() * 0.5, 56.0 * s, 22.0 * s, with_alpha(WHITE, a));
}
