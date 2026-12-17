//! Keyboard and gamepad: driving controls and menu navigation.
//! The driving keys can be remapped (Paramètres > Touches); by default QWERTY
//! (WASD) and AZERTY (ZQSD) both work. Échap (pause / back), Entrée and the
//! arrows in menus, and F11 stay fixed. The gamepad buttons of the same actions
//! can be remapped too (Paramètres > Boutons de la manette); in menus the
//! D-pad, A (ok), B (back) and Start (ok) stay fixed.

use crate::physics::Input;
use crate::profile::Settings;
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Repeat, Replay, Ticks};
use gilrs::{Axis, Button, EventType, Gilrs};
use macroquad::prelude::*;
use std::collections::BTreeMap;

/// Remappable actions: (id in the save file, label).
pub const ACTIONS: [(&str, &str); ACTION_COUNT] = [
    ("throttle", "Accélérer"),
    ("brake", "Freiner / reculer"),
    ("left", "Tourner à gauche"),
    ("right", "Tourner à droite"),
    ("handbrake", "Frein à main"),
    ("camera", "Changer de caméra"),
    ("respawn", "Replacer la voiture"),
    ("pause", "Pause"),
    ("shift_up", "Rapport supérieur (boîte manuelle)"),
    ("shift_down", "Rapport inférieur (boîte manuelle)"),
];
const ACTION_COUNT: usize = 10;
const THROTTLE: usize = 0;
const BRAKE: usize = 1;
const LEFT: usize = 2;
const RIGHT: usize = 3;
const HANDBRAKE: usize = 4;
const CAMERA: usize = 5;
const RESPAWN: usize = 6;
const PAUSE: usize = 7;
const SHIFT_UP: usize = 8;
const SHIFT_DOWN: usize = 9;
/// Keys per action.
pub const MAX_KEYS: usize = 3;
const DEFAULT_KEYS: [&[&str]; ACTION_COUNT] = [&["Z", "W", "Up"], &["S", "Down"], &["Q", "A", "Left"], &["D", "Right"], &["Space"], &["C"], &["R"], &["P"], &["E", "LeftShift"], &["X", "LeftControl"]];

/// Keys that can be bound: (name in the save file, label, key). The names
/// are stable; Échap and F11 are left out on purpose.
pub(crate) const KEYS: &[(&str, &str, KeyCode)] = &[
    ("A", "A", KeyCode::A),
    ("B", "B", KeyCode::B),
    ("C", "C", KeyCode::C),
    ("D", "D", KeyCode::D),
    ("E", "E", KeyCode::E),
    ("F", "F", KeyCode::F),
    ("G", "G", KeyCode::G),
    ("H", "H", KeyCode::H),
    ("I", "I", KeyCode::I),
    ("J", "J", KeyCode::J),
    ("K", "K", KeyCode::K),
    ("L", "L", KeyCode::L),
    ("M", "M", KeyCode::M),
    ("N", "N", KeyCode::N),
    ("O", "O", KeyCode::O),
    ("P", "P", KeyCode::P),
    ("Q", "Q", KeyCode::Q),
    ("R", "R", KeyCode::R),
    ("S", "S", KeyCode::S),
    ("T", "T", KeyCode::T),
    ("U", "U", KeyCode::U),
    ("V", "V", KeyCode::V),
    ("W", "W", KeyCode::W),
    ("X", "X", KeyCode::X),
    ("Y", "Y", KeyCode::Y),
    ("Z", "Z", KeyCode::Z),
    ("0", "0", KeyCode::Key0),
    ("1", "1", KeyCode::Key1),
    ("2", "2", KeyCode::Key2),
    ("3", "3", KeyCode::Key3),
    ("4", "4", KeyCode::Key4),
    ("5", "5", KeyCode::Key5),
    ("6", "6", KeyCode::Key6),
    ("7", "7", KeyCode::Key7),
    ("8", "8", KeyCode::Key8),
    ("9", "9", KeyCode::Key9),
    ("Up", "↑", KeyCode::Up),
    ("Down", "↓", KeyCode::Down),
    ("Left", "←", KeyCode::Left),
    ("Right", "→", KeyCode::Right),
    ("Space", "Espace", KeyCode::Space),
    ("Enter", "Entrée", KeyCode::Enter),
    ("Tab", "Tab", KeyCode::Tab),
    ("Backspace", "Retour arr.", KeyCode::Backspace),
    ("Insert", "Inser", KeyCode::Insert),
    ("Delete", "Suppr", KeyCode::Delete),
    ("Home", "Début", KeyCode::Home),
    ("End", "Fin", KeyCode::End),
    ("PageUp", "Page préc.", KeyCode::PageUp),
    ("PageDown", "Page suiv.", KeyCode::PageDown),
    ("CapsLock", "Verr. maj", KeyCode::CapsLock),
    ("LeftShift", "Maj gauche", KeyCode::LeftShift),
    ("RightShift", "Maj droite", KeyCode::RightShift),
    ("LeftControl", "Ctrl gauche", KeyCode::LeftControl),
    ("RightControl", "Ctrl droit", KeyCode::RightControl),
    ("LeftAlt", "Alt", KeyCode::LeftAlt),
    ("RightAlt", "Alt Gr", KeyCode::RightAlt),
    ("Comma", ",", KeyCode::Comma),
    ("Period", ".", KeyCode::Period),
    ("Slash", "/", KeyCode::Slash),
    ("Semicolon", ";", KeyCode::Semicolon),
    ("Apostrophe", "'", KeyCode::Apostrophe),
    ("Minus", "-", KeyCode::Minus),
    ("Equal", "=", KeyCode::Equal),
    ("LeftBracket", "[", KeyCode::LeftBracket),
    ("RightBracket", "]", KeyCode::RightBracket),
    ("Backslash", "\\", KeyCode::Backslash),
    ("Grave", "`", KeyCode::GraveAccent),
    ("Kp0", "Pavé 0", KeyCode::Kp0),
    ("Kp1", "Pavé 1", KeyCode::Kp1),
    ("Kp2", "Pavé 2", KeyCode::Kp2),
    ("Kp3", "Pavé 3", KeyCode::Kp3),
    ("Kp4", "Pavé 4", KeyCode::Kp4),
    ("Kp5", "Pavé 5", KeyCode::Kp5),
    ("Kp6", "Pavé 6", KeyCode::Kp6),
    ("Kp7", "Pavé 7", KeyCode::Kp7),
    ("Kp8", "Pavé 8", KeyCode::Kp8),
    ("Kp9", "Pavé 9", KeyCode::Kp9),
    ("KpAdd", "Pavé +", KeyCode::KpAdd),
    ("KpSubtract", "Pavé -", KeyCode::KpSubtract),
    ("KpMultiply", "Pavé *", KeyCode::KpMultiply),
    ("KpDivide", "Pavé /", KeyCode::KpDivide),
    ("KpDecimal", "Pavé .", KeyCode::KpDecimal),
    ("KpEnter", "Pavé Entrée", KeyCode::KpEnter),
];

/// Gamepad buttons that can be bound: (name in the save file, label, button).
/// LT and RT read how far they are pressed.
pub const PAD_BUTTONS: [(&str, &str, Button); 16] = [
    ("South", "A / Croix", Button::South),
    ("East", "B / Rond", Button::East),
    ("West", "X / Carré", Button::West),
    ("North", "Y / Triangle", Button::North),
    ("LB", "LB / L1", Button::LeftTrigger),
    ("RB", "RB / R1", Button::RightTrigger),
    ("LT", "LT / L2", Button::LeftTrigger2),
    ("RT", "RT / R2", Button::RightTrigger2),
    ("Select", "Select", Button::Select),
    ("Start", "Start", Button::Start),
    ("LStick", "Clic stick gauche", Button::LeftThumb),
    ("RStick", "Clic stick droit", Button::RightThumb),
    ("DPadUp", "Croix dir. ↑", Button::DPadUp),
    ("DPadDown", "Croix dir. ↓", Button::DPadDown),
    ("DPadLeft", "Croix dir. ←", Button::DPadLeft),
    ("DPadRight", "Croix dir. →", Button::DPadRight),
];
/// Buttons per action.
pub const MAX_BUTTONS: usize = 2;
/// Steering stays on the stick (or the wheel) unless buttons are bound to it.
const DEFAULT_BUTTONS: [&[&str]; ACTION_COUNT] = [&["RT"], &["LT"], &[], &[], &["South", "RB"], &["North"], &["Select"], &["Start"], &["East"], &["West"]];

fn defaults(table: &[&[&str]; ACTION_COUNT]) -> BTreeMap<String, Vec<String>> {
    ACTIONS.iter().zip(table).map(|((id, _), names)| (id.to_string(), names.iter().map(|k| k.to_string()).collect())).collect()
}

pub fn default_keys() -> BTreeMap<String, Vec<String>> {
    defaults(&DEFAULT_KEYS)
}

pub fn default_buttons() -> BTreeMap<String, Vec<String>> {
    defaults(&DEFAULT_BUTTONS)
}

/// Keeps known actions and names only, at most `max` each, no name used
/// twice; a missing action gets its defaults.
fn sanitize(binds: &mut BTreeMap<String, Vec<String>>, table: &[&[&str]; ACTION_COUNT], known: impl Fn(&str) -> bool, max: usize) {
    let mut used: Vec<String> = Vec::new();
    let mut clean = BTreeMap::new();
    for (k, (id, _)) in ACTIONS.iter().enumerate() {
        let list = match binds.get(*id) {
            Some(list) => list.clone(),
            None => table[k].iter().map(|s| s.to_string()).collect(),
        };
        let mut kept = Vec::new();
        for name in list {
            if kept.len() < max && known(&name) && !used.contains(&name) {
                used.push(name.clone());
                kept.push(name);
            }
        }
        clean.insert(id.to_string(), kept);
    }
    *binds = clean;
}

/// Keeps known actions and key names only, at most `MAX_KEYS` each, no key
/// used twice; a missing action gets its default keys.
pub fn sanitize_keys(keys: &mut BTreeMap<String, Vec<String>>) {
    sanitize(keys, &DEFAULT_KEYS, |name| KEYS.iter().any(|(n, _, _)| *n == name), MAX_KEYS);
}

/// The same for the gamepad buttons, at most `MAX_BUTTONS` each.
pub fn sanitize_buttons(buttons: &mut BTreeMap<String, Vec<String>>) {
    sanitize(buttons, &DEFAULT_BUTTONS, |name| PAD_BUTTONS.iter().any(|(n, _, _)| *n == name), MAX_BUTTONS);
}

pub fn button_label(name: &str) -> &'static str {
    PAD_BUTTONS.iter().find(|(n, _, _)| *n == name).map_or("?", |(_, l, _)| *l)
}

fn button(name: &str) -> Option<Button> {
    PAD_BUTTONS.iter().find(|(n, _, _)| *n == name).map(|(_, _, b)| *b)
}

pub fn key_label(name: &str) -> &'static str {
    KEYS.iter().find(|(n, _, _)| *n == name).map_or("?", |(_, l, _)| *l)
}

fn key_code(name: &str) -> Option<KeyCode> {
    KEYS.iter().find(|(n, _, _)| *n == name).map(|(_, _, k)| *k)
}

/// The bindable key pressed this frame, if any (for "press a key").
pub fn pressed_key_name() -> Option<&'static str> {
    KEYS.iter().find(|(_, _, k)| is_key_pressed(*k)).map(|(n, _, _)| *n)
}

/// Raw axes a steering wheel and its pedals may use: (label, gilrs axis).
pub const AXES: [(&str, Axis); 6] = [
    ("Axe 1 (stick gauche X)", Axis::LeftStickX),
    ("Axe 2 (stick gauche Y)", Axis::LeftStickY),
    ("Axe 3 (stick droit X)", Axis::RightStickX),
    ("Axe 4 (stick droit Y)", Axis::RightStickY),
    ("Axe 5 (gâchette gauche)", Axis::LeftZ),
    ("Axe 6 (gâchette droite)", Axis::RightZ),
];

/// A pedal from its raw axis (-1..1): 0 at rest, 1 pressed.
pub fn pedal(v: f32, inverted: bool) -> f32 {
    let p = if inverted { (1.0 - v) * 0.5 } else { (v + 1.0) * 0.5 };
    if p < 0.03 { 0.0 } else { p.min(1.0) }
}

/// Steering from a wheel's raw axis (-1..1 over its whole travel): full lock at `range` of it.
pub fn wheel_steer(v: f32, range: f32) -> f32 {
    if v.abs() < 0.01 { 0.0 } else { (v / range.max(0.05)).clamp(-1.0, 1.0) }
}

/// Gamepad stick response: 0.5 is linear, lower is softer near the centre, higher sharper.
pub fn stick_curve(x: f32, sensitivity: f32) -> f32 {
    let exponent = 2f32.powf((0.5 - sensitivity.clamp(0.0, 1.0)) * 2.0);
    x.abs().powf(exponent) * x.signum()
}

/// Menu actions for one frame.
#[derive(Default, Clone, Copy, Debug)]
pub struct Nav {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub ok: bool,
    pub back: bool,
}

/// Race actions pressed this frame (besides driving).
#[derive(Default, Clone, Copy, Debug)]
pub struct RaceKeys {
    pub pause: bool,
    pub camera: bool,
    pub respawn: bool,
    /// +1 up a gear, -1 down, 0 none
    pub shift: i32,
}

pub struct Controls {
    gilrs: Option<Gilrs>,
    pad_nav: Nav,
    pad_keys: RaceKeys,
    stick_was: (i32, i32),
    pub pad_connected: bool,
    pad_steer: f32,
    pad_throttle: f32,
    pad_brake: f32,
    pad_handbrake: bool,
    /// keys of each action, in the order of `ACTIONS`
    binds: Vec<Vec<KeyCode>>,
    /// gamepad buttons of each action, in the order of `ACTIONS`
    pad_binds: Vec<Vec<Button>>,
    /// bindable gamepad buttons pressed this frame (for "press a button")
    pad_pressed: Vec<Button>,
    /// raw values of `AXES` (shown in the settings, to set up a wheel)
    pub axes: [f32; 6],
    /// vibration: a strong (low) and a weak (high) motor, made once a pad that has them is seen
    rumble: Option<(Effect, Effect)>,
    rumble_tried: bool,
    rumble_now: (f32, f32),
}

/// One endless vibration effect, silent until its gain is raised.
fn effect(g: &mut Gilrs, ids: &[gilrs::GamepadId], kind: BaseEffectType) -> Option<Effect> {
    let e = EffectBuilder::new()
        .add_effect(BaseEffect { kind, scheduling: Replay { play_for: Ticks::from_ms(100), ..Default::default() }, envelope: Default::default() })
        .gamepads(ids)
        .repeat(Repeat::Infinitely)
        .finish(g)
        .ok()?;
    e.set_gain(0.0).ok()?;
    e.play().ok()?;
    Some(e)
}

impl Controls {
    pub fn new() -> Controls {
        let mut c = Controls {
            gilrs: Gilrs::new().ok(),
            pad_nav: Nav::default(),
            pad_keys: RaceKeys::default(),
            stick_was: (0, 0),
            pad_connected: false,
            pad_steer: 0.0,
            pad_throttle: 0.0,
            pad_brake: 0.0,
            pad_handbrake: false,
            binds: Vec::new(),
            pad_binds: Vec::new(),
            pad_pressed: Vec::new(),
            axes: [0.0; 6],
            rumble: None,
            rumble_tried: false,
            rumble_now: (0.0, 0.0),
        };
        c.set_bindings(&Settings::default());
        c
    }

    /// Uses the keys and gamepad buttons of the profile (`settings.keys`, `settings.pad_buttons`).
    pub fn set_bindings(&mut self, st: &Settings) {
        self.binds = ACTIONS.iter().map(|(id, _)| st.keys.get(*id).map_or(Vec::new(), |l| l.iter().filter_map(|n| key_code(n)).collect())).collect();
        self.pad_binds = ACTIONS.iter().map(|(id, _)| st.pad_buttons.get(*id).map_or(Vec::new(), |l| l.iter().filter_map(|n| button(n)).collect())).collect();
    }

    /// The bindable gamepad button pressed this frame, if any (for "press a button").
    pub fn pressed_button_name(&self) -> Option<&'static str> {
        let b = self.pad_pressed.first()?;
        PAD_BUTTONS.iter().find(|(_, _, x)| x == b).map(|(n, _, _)| *n)
    }

    fn pad_hit(&self, action: usize) -> bool {
        self.pad_binds[action].iter().any(|b| self.pad_pressed.contains(b))
    }

    fn down(&self, action: usize) -> bool {
        self.binds[action].iter().any(|k| is_key_down(*k))
    }

    fn pressed(&self, action: usize) -> bool {
        self.binds[action].iter().any(|k| is_key_pressed(*k))
    }

    /// Vibration, 0..1 for each motor (the strong one for knocks and rough
    /// ground, the weak one for the tyres); sent only when it changes.
    pub fn set_rumble(&mut self, strong: f32, weak: f32) {
        let Some((s, w)) = &self.rumble else { return };
        let (strong, weak) = (strong.clamp(0.0, 1.0), weak.clamp(0.0, 1.0));
        if (strong - self.rumble_now.0).abs() > 0.02 || (strong == 0.0 && self.rumble_now.0 != 0.0) {
            let _ = s.set_gain(strong);
            self.rumble_now.0 = strong;
        }
        if (weak - self.rumble_now.1).abs() > 0.02 || (weak == 0.0 && self.rumble_now.1 != 0.0) {
            let _ = w.set_gain(weak);
            self.rumble_now.1 = weak;
        }
    }

    pub fn has_rumble(&self) -> bool {
        self.rumble.is_some()
    }

    /// Reads the gamepad (or wheel); call once at the start of each frame.
    pub fn poll(&mut self, st: &Settings) {
        let (deadzone, sensitivity) = (st.deadzone, st.pad_sensitivity);
        self.pad_nav = Nav::default();
        self.pad_keys = RaceKeys::default();
        self.pad_pressed.clear();
        let Some(g) = self.gilrs.as_mut() else { return };
        if !self.rumble_tried {
            let ids: Vec<_> = g.gamepads().filter(|(_, gp)| gp.is_ff_supported()).map(|(id, _)| id).collect();
            if !ids.is_empty() {
                self.rumble_tried = true;
                if let (Some(s), Some(w)) = (effect(g, &ids, BaseEffectType::Strong { magnitude: 60_000 }), effect(g, &ids, BaseEffectType::Weak { magnitude: 60_000 })) {
                    self.rumble = Some((s, w));
                }
            }
        }
        while let Some(ev) = g.next_event() {
            if matches!(ev.event, EventType::Connected) {
                // a pad plugged in later may vibrate
                self.rumble_tried = self.rumble.is_some();
            }
            if let EventType::ButtonPressed(button, _) = ev.event {
                if PAD_BUTTONS.iter().any(|(_, _, b)| *b == button) && !self.pad_pressed.contains(&button) {
                    self.pad_pressed.push(button);
                }
                // menus: fixed buttons
                match button {
                    Button::DPadUp => self.pad_nav.up = true,
                    Button::DPadDown => self.pad_nav.down = true,
                    Button::DPadLeft => self.pad_nav.left = true,
                    Button::DPadRight => self.pad_nav.right = true,
                    Button::South | Button::Start => self.pad_nav.ok = true,
                    Button::East => self.pad_nav.back = true,
                    _ => {}
                }
            }
        }
        self.pad_keys = RaceKeys { pause: self.pad_hit(PAUSE), camera: self.pad_hit(CAMERA), respawn: self.pad_hit(RESPAWN), shift: self.pad_hit(SHIFT_UP) as i32 - self.pad_hit(SHIFT_DOWN) as i32 };
        let g = self.gilrs.as_mut().expect("checked above");
        self.pad_connected = false;
        if let Some((_, gp)) = g.gamepads().next() {
            self.pad_connected = true;
            for (k, (_, a)) in AXES.iter().enumerate() {
                self.axes[k] = gp.value(*a);
            }
            let x = gp.value(Axis::LeftStickX);
            let y = gp.value(Axis::LeftStickY);
            // how far the buttons of an action are pressed: LT/RT in part (not on a
            // wheel, whose pedals are axes), any other button fully
            let wheel = st.wheel;
            let amount = |binds: &[Button]| {
                binds.iter().fold(0f32, |m, b| {
                    let v = match b {
                        Button::LeftTrigger2 | Button::RightTrigger2 if wheel => 0.0,
                        Button::LeftTrigger2 | Button::RightTrigger2 => gp.button_data(*b).map_or(0.0, |d| d.value()),
                        _ if gp.is_pressed(*b) => 1.0,
                        _ => 0.0,
                    };
                    m.max(v)
                })
            };
            let (throttle, brake) = (amount(&self.pad_binds[THROTTLE]), amount(&self.pad_binds[BRAKE]));
            let buttons_steer = amount(&self.pad_binds[RIGHT]) - amount(&self.pad_binds[LEFT]);
            self.pad_handbrake = amount(&self.pad_binds[HANDBRAKE]) > 0.5;
            if wheel {
                // a wheel: raw axes, no curve; full lock at a share of the wheel's travel
                self.pad_steer = wheel_steer(self.axes[st.wheel_axis.min(5)], st.wheel_range);
                self.pad_throttle = pedal(self.axes[st.throttle_axis.min(5)], st.pedals_inverted).max(throttle);
                self.pad_brake = pedal(self.axes[st.brake_axis.min(5)], st.pedals_inverted).max(brake);
            } else {
                let past_deadzone = if x.abs() < deadzone { 0.0 } else { (x.abs() - deadzone) / (1.0 - deadzone) * x.signum() };
                self.pad_steer = stick_curve(past_deadzone, sensitivity);
                self.pad_throttle = throttle;
                self.pad_brake = brake;
            }
            if buttons_steer != 0.0 {
                self.pad_steer = buttons_steer;
            }
            // the stick also moves through menus, one step per push
            let sx = if x > 0.6 { 1 } else if x < -0.6 { -1 } else { 0 };
            let sy = if y > 0.6 { 1 } else if y < -0.6 { -1 } else { 0 };
            if sx != self.stick_was.0 {
                self.pad_nav.right |= sx == 1;
                self.pad_nav.left |= sx == -1;
            }
            if sy != self.stick_was.1 {
                self.pad_nav.up |= sy == 1;
                self.pad_nav.down |= sy == -1;
            }
            self.stick_was = (sx, sy);
        }
    }

    pub fn nav(&self) -> Nav {
        let p = |keys: &[KeyCode]| keys.iter().any(|k| is_key_pressed(*k));
        let n = self.pad_nav;
        Nav {
            up: n.up || p(&[KeyCode::Up, KeyCode::W, KeyCode::Z]),
            down: n.down || p(&[KeyCode::Down, KeyCode::S]),
            left: n.left || p(&[KeyCode::Left, KeyCode::A, KeyCode::Q]),
            right: n.right || p(&[KeyCode::Right, KeyCode::D]),
            ok: n.ok || p(&[KeyCode::Enter, KeyCode::KpEnter, KeyCode::Space]),
            back: n.back || p(&[KeyCode::Escape, KeyCode::Backspace]),
        }
    }

    pub fn race_keys(&self) -> RaceKeys {
        let k = self.pad_keys;
        RaceKeys {
            pause: k.pause || is_key_pressed(KeyCode::Escape) || self.pressed(PAUSE),
            camera: k.camera || self.pressed(CAMERA),
            respawn: k.respawn || self.pressed(RESPAWN),
            shift: if k.shift != 0 { k.shift } else { self.pressed(SHIFT_UP) as i32 - self.pressed(SHIFT_DOWN) as i32 },
        }
    }

    pub fn drive(&self) -> Input {
        let mut input = Input {
            throttle: if self.down(THROTTLE) { 1.0 } else { 0.0 },
            brake: if self.down(BRAKE) { 1.0 } else { 0.0 },
            steer: 0.0,
            handbrake: self.down(HANDBRAKE),
        };
        if self.down(LEFT) {
            input.steer -= 1.0;
        }
        if self.down(RIGHT) {
            input.steer += 1.0;
        }
        if self.pad_connected {
            input.throttle = input.throttle.max(self.pad_throttle);
            input.brake = input.brake.max(self.pad_brake);
            if input.steer == 0.0 {
                input.steer = self.pad_steer;
            }
            input.handbrake |= self.pad_handbrake;
        }
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_bindings_are_repaired() {
        let mut keys = default_keys();
        assert_eq!(keys["throttle"], ["Z", "W", "Up"]);
        // unknown names, duplicates, too many keys, a missing action, an unknown action
        keys.insert("brake".into(), vec!["Nope".into(), "Z".into(), "B".into(), "N".into(), "M".into(), "K".into()]);
        keys.remove("pause");
        keys.insert("fly".into(), vec!["F".into()]);
        sanitize_keys(&mut keys);
        assert_eq!(keys["brake"], ["B", "N", "M"], "Z belongs to throttle already");
        assert_eq!(keys["pause"], ["P"]);
        assert!(!keys.contains_key("fly"));
        assert_eq!(keys.len(), ACTIONS.len());
        assert_eq!(key_label("Space"), "Espace");
        // stick response: linear at 0.5, softer below, sharper above, ends fixed
        assert!((stick_curve(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert!(stick_curve(0.5, 0.0) < 0.3 && stick_curve(0.5, 1.0) > 0.7);
        assert!((stick_curve(-1.0, 0.0) + 1.0).abs() < 1e-6);
        // wheel and pedals: rest is 0, a pedal may read the other way round
        assert_eq!(pedal(-1.0, false), 0.0);
        assert_eq!(pedal(1.0, false), 1.0);
        assert_eq!(pedal(1.0, true), 0.0);
        assert!((pedal(0.0, true) - 0.5).abs() < 1e-6);
        assert!((wheel_steer(0.25, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(wheel_steer(-0.9, 0.5), -1.0);
        // gamepad buttons: same rules, two per action, steering free by default
        let mut pad = default_buttons();
        assert_eq!(pad["handbrake"], ["South", "RB"]);
        assert!(pad["left"].is_empty());
        pad.insert("camera".into(), vec!["RB".into(), "Nope".into(), "West".into(), "East".into()]);
        pad.remove("pause");
        sanitize_buttons(&mut pad);
        assert_eq!(pad["camera"], ["West", "East"], "RB belongs to the handbrake already");
        assert_eq!(pad["pause"], ["Start"]);
        assert_eq!(button_label("RT"), "RT / R2");
    }
}
