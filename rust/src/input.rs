//! Keyboard and gamepad: driving controls and menu navigation.
//! The driving keys can be remapped (Paramètres > Touches); by default QWERTY
//! (WASD) and AZERTY (ZQSD) both work. Échap (pause / back), Entrée and the
//! arrows in menus, and F11 stay fixed.
//! Port twin: ../csharp/Controls.cs.

use crate::physics::Input;
use gilrs::{Axis, Button, EventType, Gilrs};
use macroquad::prelude::*;
use std::collections::BTreeMap;

/// Remappable actions: (id in the save file, label).
pub const ACTIONS: [(&str, &str); 8] = [
    ("throttle", "Accélérer"),
    ("brake", "Freiner / reculer"),
    ("left", "Tourner à gauche"),
    ("right", "Tourner à droite"),
    ("handbrake", "Frein à main"),
    ("camera", "Changer de caméra"),
    ("respawn", "Replacer la voiture"),
    ("pause", "Pause"),
];
const THROTTLE: usize = 0;
const BRAKE: usize = 1;
const LEFT: usize = 2;
const RIGHT: usize = 3;
const HANDBRAKE: usize = 4;
const CAMERA: usize = 5;
const RESPAWN: usize = 6;
const PAUSE: usize = 7;
/// Keys per action.
pub const MAX_KEYS: usize = 3;
const DEFAULT_KEYS: [&[&str]; 8] = [&["Z", "W", "Up"], &["S", "Down"], &["Q", "A", "Left"], &["D", "Right"], &["Space"], &["C"], &["R"], &["P"]];

/// Keys that can be bound: (name in the save file, label, key). The names
/// are the same in the C# port; Échap and F11 are left out on purpose.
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

pub fn default_keys() -> BTreeMap<String, Vec<String>> {
    ACTIONS.iter().zip(DEFAULT_KEYS).map(|((id, _), keys)| (id.to_string(), keys.iter().map(|k| k.to_string()).collect())).collect()
}

/// Keeps known actions and key names only, at most `MAX_KEYS` each, no key
/// used twice; a missing action gets its default keys.
pub fn sanitize_keys(keys: &mut BTreeMap<String, Vec<String>>) {
    let mut used: Vec<String> = Vec::new();
    let mut clean = BTreeMap::new();
    for (k, (id, _)) in ACTIONS.iter().enumerate() {
        let list = match keys.get(*id) {
            Some(list) => list.clone(),
            None => DEFAULT_KEYS[k].iter().map(|s| s.to_string()).collect(),
        };
        let mut kept = Vec::new();
        for name in list {
            if kept.len() < MAX_KEYS && KEYS.iter().any(|(n, _, _)| *n == name) && !used.contains(&name) {
                used.push(name.clone());
                kept.push(name);
            }
        }
        clean.insert(id.to_string(), kept);
    }
    *keys = clean;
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
        };
        c.set_bindings(&default_keys());
        c
    }

    /// Uses the keys of the profile (`settings.keys`).
    pub fn set_bindings(&mut self, keys: &BTreeMap<String, Vec<String>>) {
        self.binds = ACTIONS.iter().map(|(id, _)| keys.get(*id).map_or(Vec::new(), |l| l.iter().filter_map(|n| key_code(n)).collect())).collect();
    }

    fn down(&self, action: usize) -> bool {
        self.binds[action].iter().any(|k| is_key_down(*k))
    }

    fn pressed(&self, action: usize) -> bool {
        self.binds[action].iter().any(|k| is_key_pressed(*k))
    }

    /// Reads the gamepad; call once at the start of each frame.
    pub fn poll(&mut self, deadzone: f32, sensitivity: f32) {
        self.pad_nav = Nav::default();
        self.pad_keys = RaceKeys::default();
        let Some(g) = self.gilrs.as_mut() else { return };
        while let Some(ev) = g.next_event() {
            if let EventType::ButtonPressed(button, _) = ev.event {
                match button {
                    Button::DPadUp => self.pad_nav.up = true,
                    Button::DPadDown => self.pad_nav.down = true,
                    Button::DPadLeft => self.pad_nav.left = true,
                    Button::DPadRight => self.pad_nav.right = true,
                    Button::South => self.pad_nav.ok = true,
                    Button::East => self.pad_nav.back = true,
                    Button::Start => {
                        self.pad_keys.pause = true;
                        self.pad_nav.ok = true;
                    }
                    Button::North => self.pad_keys.camera = true,
                    Button::Select => self.pad_keys.respawn = true,
                    _ => {}
                }
            }
        }
        self.pad_connected = false;
        if let Some((_, gp)) = g.gamepads().next() {
            self.pad_connected = true;
            let x = gp.value(Axis::LeftStickX);
            let y = gp.value(Axis::LeftStickY);
            let past_deadzone = if x.abs() < deadzone { 0.0 } else { (x.abs() - deadzone) / (1.0 - deadzone) * x.signum() };
            self.pad_steer = stick_curve(past_deadzone, sensitivity);
            self.pad_throttle = gp.button_data(Button::RightTrigger2).map_or(0.0, |d| d.value());
            self.pad_brake = gp.button_data(Button::LeftTrigger2).map_or(0.0, |d| d.value());
            self.pad_handbrake = gp.is_pressed(Button::South) || gp.is_pressed(Button::RightTrigger);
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
    }
}
